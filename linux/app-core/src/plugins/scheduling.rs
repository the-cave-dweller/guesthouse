//! Opt-in scheduling leases for a single running QEMU. Consent belongs to
//! the machine. A scheduling change belongs only to one live connection.
use super::Host;
use crate::processes::qemu_pid;
use std::{fs, io, os::fd::AsRawFd, path::Path};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    Cpu,
    Io,
}

const BEST_EFFORT: i32 = 2 << 13;

impl Kind {
    fn matches(self, name: &str) -> bool {
        match self {
            Self::Cpu => name
                .strip_prefix("CPU ")
                .and_then(|s| s.split_once('/'))
                .is_some_and(|(i, ty)| i.parse::<u32>().is_ok() && matches!(ty, "KVM" | "TCG")),
            // Leave QEMU's monitor, display, networking and main loop alone.
            Self::Io => name == "worker" || (name.starts_with("IO ") && !name.starts_with("IO mon_")),
        }
    }

    fn background(self, old: i32) -> Option<i32> {
        match self {
            Self::Cpu if old == libc::SCHED_OTHER => Some(libc::SCHED_BATCH),
            Self::Io if old == 0 || (BEST_EFFORT..BEST_EFFORT + 7).contains(&old) => Some(BEST_EFFORT + 7),
            _ => None,
        }
    }

    fn read(self, tid: i32) -> io::Result<i32> {
        // SAFETY: these queries take scalar ids only. IOPRIO_WHO_PROCESS = 1.
        let value = unsafe {
            match self {
                Self::Cpu => libc::sched_getscheduler(tid),
                Self::Io => libc::syscall(libc::SYS_ioprio_get, 1, tid) as i32,
            }
        };
        if value < 0 { Err(io::Error::last_os_error()) } else { Ok(value) }
    }

    fn write(self, tid: i32, value: i32) -> io::Result<()> {
        // SAFETY: the policy parameter is live for the call. The only values
        // accepted here are normal/batch and unprivileged I/O priorities.
        let rc = unsafe {
            match self {
                Self::Cpu => libc::sched_setscheduler(tid, value, &libc::sched_param { sched_priority: 0 }),
                Self::Io => libc::syscall(libc::SYS_ioprio_set, 1, tid, value) as i32,
            }
        };
        if rc == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
    }
}

struct Change {
    kind: Kind,
    task: fs::File,
    tid: i32,
    old: i32,
    applied: i32,
}

impl Change {
    fn apply(kind: Kind, task: fs::File, tid: i32) -> io::Result<Option<Self>> {
        let old = kind.read(tid)?;
        let Some(applied) = kind.background(old) else { return Ok(None) };
        if !live(&task) {
            return Ok(None);
        }
        kind.write(tid, applied)?;
        Ok(Some(Self { kind, task, tid, old, applied }))
    }

    fn restore(&self) -> io::Result<()> {
        // Never undo a subsequent decision by the user or another scheduler.
        if live(&self.task) && self.kind.read(self.tid)? == self.applied && live(&self.task) {
            self.kind.write(self.tid, self.old)?;
        }
        Ok(())
    }
}

// An open /proc/PID/task/TID directory dies with that specific thread,
// even if its numeric id has since been recycled.
fn live(task: &fs::File) -> bool {
    Path::new(&format!("/proc/self/fd/{}/stat", task.as_raw_fd())).exists()
}

#[derive(Default)]
pub(super) struct Leases(Vec<Change>);

impl Leases {
    fn release(&mut self, kind: Kind) -> Result<(), String> {
        self.0.retain(|change| change.kind != kind || change.restore().is_err());
        if self.0.iter().any(|change| change.kind == kind) {
            return Err("Linux could not restore a scheduling policy. Retry release.".into());
        }
        Ok(())
    }

    fn acquire(&mut self, pid: u32, kind: Kind) -> Result<(), String> {
        self.0.retain(|c| live(&c.task));
        let mut added = Self::default();
        let dir = fs::read_dir(format!("/proc/{pid}/task")).map_err(|e| e.to_string())?;
        for entry in dir {
            let entry = entry.map_err(|e| e.to_string())?;
            let Some(tid) = entry.file_name().to_str().and_then(|s| s.parse::<i32>().ok()).filter(|i| *i > 0)
            else {
                continue;
            };
            if tid as u32 == pid || self.0.iter().any(|c| c.kind == kind && c.tid == tid) {
                continue;
            }
            let Ok(task) = fs::File::open(entry.path()) else { continue };
            let Ok(comm) = fs::read_to_string(entry.path().join("comm")) else { continue };
            if !kind.matches(comm.trim_end()) {
                continue;
            }
            if added.0.len() + self.0.len() >= 512 {
                return Err("Too many virtual machine workers for a scheduling change.".into());
            }
            match Change::apply(kind, task, tid) {
                Ok(Some(change)) => added.0.push(change),
                Ok(None) => {}
                Err(e) if e.raw_os_error() == Some(libc::ESRCH) => {}
                Err(e) => return Err(format!("Linux refused the scheduling change: {e}")),
            }
        }
        self.0.append(&mut added.0);
        if self.0.iter().any(|c| c.kind == kind) {
            Ok(())
        } else {
            Err("No eligible workers of this machine were found.".into())
        }
    }
}

impl Drop for Leases {
    fn drop(&mut self) {
        for change in &self.0 {
            if let Err(e) = change.restore() {
                eprintln!("Could not restore the machine's scheduling policy: {e}");
            }
        }
    }
}

impl Host<'_> {
    // A new VM can take the same slot between two status updates. Only
    // schedule the process that was running this machine at our last look.
    pub(super) fn scheduling_target(&self) -> Option<u32> {
        let (slot, seen) = self.seen?;
        (slot == self.context.slot.number()
            && qemu_pid(self.context, None) == Some(seen.pid)
            && seen.is_alive(self.context))
        .then_some(seen.pid)
    }

    pub(super) fn schedule(&mut self, id: &str, kind: Kind, background: bool) -> Result<(), String> {
        if background
            && self.plugins.iter().any(|(other, served)| {
                other != id
                    && served
                        .link
                        .as_ref()
                        .is_some_and(|l| l.scheduling.0.iter().any(|c| c.kind == kind && live(&c.task)))
            })
        {
            return Err("Another plugin already controls this scheduling policy.".into());
        }
        let target = background.then(|| self.scheduling_target()).flatten();
        let link =
            self.plugins.get_mut(id).and_then(|s| s.link.as_mut()).ok_or("The plugin disconnected.")?;
        if !background {
            return link.scheduling.release(kind);
        }
        if self.context.processes != Path::new("/proc") {
            return Err("Linux process information unavailable.".into());
        }
        let pid = target.ok_or("This machine is no longer running in the same slot.")?;
        link.scheduling.acquire(pid, kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_normal_vcpus_and_named_workers_are_eligible() {
        assert!(Kind::Cpu.matches("CPU 12/KVM"));
        assert!(Kind::Cpu.matches("CPU 0/TCG"));
        assert!(!Kind::Cpu.matches("worker"));
        assert!(!Kind::Cpu.matches("CPU x/KVM"));
        assert!(Kind::Io.matches("worker"));
        assert!(Kind::Io.matches("IO disk0"));
        assert!(!Kind::Io.matches("IO mon_iothread"));
        assert!(!Kind::Io.matches("CPU 0/KVM"));
        for policy in [libc::SCHED_IDLE, libc::SCHED_FIFO, libc::SCHED_RR, libc::SCHED_BATCH] {
            assert_eq!(Kind::Cpu.background(policy), None);
        }
        assert_eq!(Kind::Io.background(1 << 13), None);
        assert_eq!(Kind::Io.background(3 << 13), None);
    }

    #[test]
    fn kernel_changes_apply_and_restore_on_live_disposable_workers() {
        // This test never touches a VM, the runner's own policy or another process.
        for (kind, name) in [(Kind::Cpu, "CPU 0/KVM"), (Kind::Io, "worker")] {
            let (send, recv) = std::sync::mpsc::channel();
            let (stop, wait) = std::sync::mpsc::channel();
            let worker = std::thread::Builder::new()
                .name(name.into())
                .spawn(move || {
                    send.send(
                        std::fs::read_link("/proc/thread-self")
                            .unwrap()
                            .file_name()
                            .unwrap()
                            .to_str()
                            .unwrap()
                            .parse::<i32>()
                            .unwrap(),
                    )
                    .unwrap();
                    let _ = wait.recv();
                })
                .unwrap();
            let tid = recv.recv().unwrap();
            let start = kind.read(tid).unwrap();
            let mut lease = Leases::default();
            let task = fs::File::open(format!("/proc/self/task/{tid}")).unwrap();
            if let Some(want) = kind.background(start) {
                lease.0.push(Change::apply(kind, task, tid).unwrap().unwrap());
                assert_eq!(kind.read(tid).unwrap(), want);
                if kind == Kind::Cpu {
                    lease.release(kind).unwrap();
                }
                drop(lease);
                assert_eq!(kind.read(tid).unwrap(), start);
            }
            stop.send(()).unwrap();
            worker.join().unwrap();
        }
    }
}
