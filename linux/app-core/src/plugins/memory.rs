//! A plugin requests a logical target. Only the guest memory driver can return pages.
//! The configured RAM, GPU mappings, storage, and the machine's next start stay intact.
use super::Host;
use crate::host::{GIB, IO_SPACE_GIB, available_ram, desktop_headroom, total_ram};
use crate::machine::MIN_RAM_GIB;
use crate::monitor::Command;
use crate::process_stat::Seen;
use crate::ram_pool::Pool;
use guesthouse_plugins_core::link::MemoryStatus;
use serde_json::json;
use std::os::unix::fs::MetadataExt;
use std::time::Duration;

const MIB: u64 = 1 << 20;
const FAST: Duration = Duration::from_secs(5);
const INTERVAL: Duration = Duration::from_secs(15);
const LEASE: Duration = Duration::from_secs(25);
// Use language-independent counter names. Page faults include cheap cache
// hits. Page output is the more useful warning before taking RAM away.
const REPORT: &str = "Add-Type -AssemblyName Microsoft.VisualBasic; $m = New-Object Microsoft.VisualBasic.Devices.ComputerInfo; $m.TotalPhysicalMemory; $m.AvailablePhysicalMemory; $p = Get-CimInstance Win32_PerfFormattedData_PerfOS_Memory -Property PagesOutputPersec,PercentCommittedBytesInUse -ErrorAction SilentlyContinue; $p.PagesOutputPersec; $p.PercentCommittedBytesInUse";
const OFF: &str = "Enable dynamic memory and fully shut down and start this Windows machine.";
const UNAVAILABLE: &str = "Waiting for the Windows Dynamic Memory driver and its memory report.";
const PAUSED: &str = "RAM adjustments paused. Waiting for two matching Windows memory reports.";
const UNSAFE: &str = "The guest's visible memory could not be confirmed. Adjustments stopped for this boot.";

// Silence from a busy agent is different from a contradictory reading. In
// both cases release the loan first. Only silence permits a later resumption.
#[derive(Default, PartialEq, Eq, Debug)]
enum Verification {
    #[default]
    Current,
    Waiting {
        target: u32,
        first: Option<u64>,
    },
    Blocked,
}

#[derive(Default)]
pub(super) struct Control {
    qemu: Option<Seen>,
    owner: Option<String>,
    expires: Duration,
    next: Duration,
    total: Option<u64>,
    pending: Option<u32>,
    checked: u32,
    // A busy agent can miss a sample while the new driver block is coming
    // online. Pause all moves until a fresh, independent sample succeeds.
    missed_reports: u8,
    next_report: Duration,
    avoid_reclaim: Duration,
    maximum: u32,
    // In incremental mode the advertised address range can be much larger
    // than installed RAM. Revocation must never materialize the unused range.
    initial: u32,
    peak: u32,
    growth_limited: bool,
    // Give the driver and desktop time to finish signing in. A launch
    // spike must not turn into permanent extra Windows address space.
    growth_after: Duration,
    verification: Verification,
    restore: bool,
}

impl Control {
    // After adding memory, Windows can also lower the visible total when
    // returning part of its boot budget. Require the exact acknowledged
    // change, keeping the hardware reservation and the guest floor intact.
    fn unplugged(&self, actual: u32, total: u64) -> bool {
        self.initial < self.maximum
            && actual >= MIN_RAM_GIB * 1024
            && actual < self.peak
            && self.pending == Some(actual)
            && self.checked == self.peak
            && self.total.and_then(|last| last.checked_sub(total))
                == Some(u64::from(self.peak - actual) * MIB)
    }

    // Releasing the controller must also restore any pages lent out of
    // the startup budget. Never recreate an optional expansion by default.
    fn restore_target(&self) -> u32 {
        self.peak.max(self.initial)
    }

    fn lose_report(&mut self, missing: bool, now: Duration) -> &'static str {
        if missing {
            self.verification = Verification::Waiting { target: self.restore_target(), first: None };
            self.next_report = now + FAST;
            PAUSED
        } else {
            self.verification = Verification::Blocked;
            UNSAFE
        }
    }

    // QMP acknowledges a request before the driver finishes restoring RAM.
    // Read Windows only after the lease has ended and the target has settled.
    fn can_verify(&self, actual: u32, now: Duration) -> bool {
        matches!(self.verification, Verification::Waiting { target, .. } if target == actual)
            && self.owner.is_none()
            && !self.restore
            && self.pending.is_none()
            && now >= self.next_report
    }

    fn confirm_restore(
        &mut self,
        actual: u32,
        now: Duration,
        report: Option<(u64, u32, Option<bool>)>,
    ) -> Result<(), &'static str> {
        let Verification::Waiting { target, first } = self.verification else {
            return Err(UNSAFE);
        };
        if !self.can_verify(actual, now) {
            return Err(PAUSED);
        }
        self.next_report = now + FAST;
        let Some((total, _, busy)) = report else {
            self.verification = Verification::Waiting { target, first: None };
            return Err(PAUSED);
        };
        // Preserve the firmware reservation. The driver can restore whole
        // 256 MiB blocks after a shrink, never a fraction of a block.
        let installed = u64::from(target) * MIB;
        let consistent = total <= installed
            && installed - total < 256 * MIB
            && self.total.is_some_and(|old| {
                old == total
                    || (self.initial < self.maximum && total > old && (total - old).is_multiple_of(256 * MIB))
            });
        if !consistent || first.is_some_and(|seen| seen != total) {
            self.verification = Verification::Blocked;
            return Err(UNSAFE);
        }
        if busy != Some(false) || first.is_none() {
            self.verification =
                Verification::Waiting { target, first: (busy == Some(false)).then_some(total) };
            return Err(PAUSED);
        }
        self.verification = Verification::Current;
        self.total = Some(total);
        self.checked = actual;
        self.missed_reports = 0;
        self.next_report = now + INTERVAL;
        Ok(())
    }

    fn defer_sample(&mut self, received: bool) -> bool {
        if received {
            self.missed_reports = 0;
            return false;
        }
        self.missed_reports = self.missed_reports.saturating_add(1);
        // The first two failures veto moves. The third releases the lease.
        // A contradictory total is a real reading and fails immediately.
        self.missed_reports < 3
    }
}

#[test]
fn only_confirmed_hot_remove_can_change_visible_capacity() {
    let control = Control {
        initial: 8192,
        maximum: 16384,
        peak: 8704,
        checked: 8704,
        total: Some(9_035_583_488),
        pending: Some(8192),
        ..Default::default()
    };
    assert!(control.unplugged(8192, 8_498_712_576));
    assert!(!control.unplugged(8192, 8_498_712_576 - 4096));
    assert!(!control.unplugged(7936, 8_498_712_576 - 256 * MIB));
    assert!(!control.unplugged(8448, 8_498_712_576 + 256 * MIB));
    assert!(!control.unplugged(8704, 9_035_583_488));
    assert!(!Control { pending: None, ..control }.unplugged(8192, 8_498_712_576));
}

#[test]
fn returning_one_startup_block_keeps_the_original_restore_target() {
    let mut control = Control {
        initial: 8192,
        maximum: 16384,
        peak: 8192,
        checked: 8192,
        total: Some(8_498_712_576),
        pending: Some(7936),
        ..Default::default()
    };
    assert!(control.unplugged(7936, 8_230_277_120));
    assert!(!control.unplugged(7936, 8_230_277_120 - 4096));
    control.peak = 7936;
    assert_eq!(control.restore_target(), 8192);
    control.peak = 8192;
    control.pending = Some(3840);
    assert!(!control.unplugged(3840, 8_498_712_576 - (8192 - 3840) * MIB));
}

#[test]
fn missing_samples_delay_moves_but_never_authorize_one() {
    let mut control = Control::default();
    assert!(control.defer_sample(false));
    assert!(!control.defer_sample(true));
    assert!(control.defer_sample(false));
    assert!(control.defer_sample(false));
    assert!(!control.defer_sample(false));
    assert!(!control.defer_sample(false));
}

#[cfg(test)]
mod recovery {
    use super::*;

    const VISIBLE: u64 = (8192 - 87) * MIB;

    fn paused() -> Control {
        let mut c = Control {
            initial: 8192,
            maximum: 16384,
            peak: 7936,
            checked: 7936,
            total: Some(VISIBLE - 256 * MIB),
            missed_reports: 3,
            ..Default::default()
        };
        assert_eq!(c.lose_report(true, Duration::ZERO), PAUSED);
        c
    }

    #[test]
    fn release_must_finish_before_two_separate_reports_can_rearm() {
        let mut c = paused();
        let ok = Some((VISIBLE, 4096, Some(false)));
        c.restore = true;
        assert!(!c.can_verify(8192, FAST));
        c.restore = false;
        assert!(!c.can_verify(7936, FAST));
        assert_eq!(c.confirm_restore(8192, FAST, ok), Err(PAUSED));
        assert_eq!(c.confirm_restore(8192, FAST, ok), Err(PAUSED));
        assert_eq!(c.confirm_restore(8192, FAST * 2, ok), Ok(()));
        assert_eq!(c.total, Some(VISIBLE));
        assert_eq!(c.checked, 8192);
        assert_eq!(c.missed_reports, 0);
        assert_eq!(c.verification, Verification::Current);
    }

    #[test]
    fn missed_or_busy_reports_break_the_pair() {
        for bad in [None, Some((VISIBLE, 4096, None)), Some((VISIBLE, 4096, Some(true)))] {
            let mut c = paused();
            let ok = Some((VISIBLE, 4096, Some(false)));
            assert_eq!(c.confirm_restore(8192, FAST, ok), Err(PAUSED));
            assert_eq!(c.confirm_restore(8192, FAST * 2, bad), Err(PAUSED));
            assert_eq!(c.confirm_restore(8192, FAST * 3, ok), Err(PAUSED));
            assert_eq!(c.confirm_restore(8192, FAST * 4, ok), Ok(()));
        }
    }

    #[test]
    fn conflicting_totals_stay_blocked_even_if_the_agent_recovers() {
        for total in [VISIBLE - 4096, VISIBLE - 256 * MIB, VISIBLE + 256 * MIB] {
            let mut c = paused();
            assert_eq!(c.confirm_restore(8192, FAST, Some((total, 4096, Some(false)))), Err(UNSAFE));
            assert!(!c.can_verify(8192, FAST * 2));
            assert_eq!(c.verification, Verification::Blocked);
        }
        let mut c = Control::default();
        assert_eq!(c.lose_report(false, FAST), UNSAFE);
        assert!(!c.can_verify(8192, FAST * 2));
    }
}

// Keep Windows at or above its own minimum even on a 4–8 GiB guest.
// Only the optional extension above the saved size can be returned in full.
fn minimum_for(baseline: u32) -> u32 {
    (baseline / 4 * 3).max(MIN_RAM_GIB * 1024)
}

// Scale down only after Windows accepts a smaller working set. A large
// startup reserve should not keep an idle desktop above 8 GiB forever.
fn reserve_for(baseline: u32, actual: u32, adaptive: bool) -> u32 {
    let size = if adaptive { baseline.min(actual) } else { baseline };
    (size / 4).min(6144)
}

fn reserve(s: MemoryStatus) -> u32 {
    reserve_for(s.baseline, s.actual, s.initial < s.maximum || s.growth_limited)
}

// A small installation can have just a few hundred MiB of page file at
// sign-in. Pause earlier because one block is a larger share of its limit.
fn under_pressure(initial: u32, pages_out: u64, committed: u64) -> bool {
    pages_out >= 64 || committed >= if initial <= 8192 { 80 } else { 85 }
}

#[test]
fn small_boot_leaves_extra_commit_room() {
    assert!(under_pressure(8192, 0, 80));
    assert!(!under_pressure(8192, 0, 79));
    assert!(!under_pressure(16384, 0, 80));
    assert!(under_pressure(16384, 0, 85));
    assert!(under_pressure(8192, 64, 10));
}

fn fast_step(s: MemoryStatus) -> bool {
    s.actual > s.baseline || s.linux_available < s.linux_margin
}

fn allowed(s: MemoryStatus, target: u32) -> bool {
    if !(s.minimum..=s.maximum).contains(&target) || !target.is_multiple_of(256) {
        return false;
    }
    if target >= s.actual {
        // A foreground game can borrow headroom, never the desktop allowance.
        return target - s.actual <= s.growth_room.min(s.linux_available.saturating_sub(s.linux_margin));
    }
    if s.paging {
        return false;
    }
    let step = if s.baseline.min(s.actual) <= 8192 { 256 } else { 512 };
    let extra = s.actual.saturating_sub(s.baseline);
    let limit = if extra > 0 {
        extra.min((s.baseline / 8).clamp(256, 2048))
    } else if fast_step(s) {
        step * 2
    } else {
        step
    };
    let change = s.actual - target;
    let buffer = if change > step { reserve(s) / 2 } else { 0 };
    change <= limit && s.available >= reserve(s) + buffer + change
}

// Count the whole logical grant. After a shrink and refill, holes can
// also exist below the original boot size. Never count the PCI gap. Round
// the backed portion down so a partial MiB cannot fund an extra loan.
fn unbacked_mib(actual: u32, blocks: u64) -> u32 {
    let backed = u32::try_from(blocks / (MIB / 512)).unwrap_or(0);
    actual.saturating_sub(backed)
}

impl Host<'_> {
    fn memory_enabled(&self, id: &str) -> bool {
        self.plugins.get(id).is_some_and(|p| p.link.is_some() && p.run.dynamic_memory())
            && !self.machine.installing
            && self.machine.has_gpu()
            && self.machine.ram_gib >= MIN_RAM_GIB
            && self.seen.is_some_and(|(slot, _)| slot == self.context.slot.number())
    }

    // Read the actual boot size once per QEMU instance. The machine file can
    // still say 24 GiB when this run offers 48 GiB. Restoring to the saved
    // value in that case would take memory away just when Windows needs it.
    fn boot_maximum(&mut self) -> Result<u32, String> {
        if self.memory.maximum == 0 {
            let answer = self
                .context
                .ask_monitor(None, &Command::bare("query-memory-size-summary"))
                .ok_or(UNAVAILABLE)?;
            let size = answer["return"]["base-memory"].as_u64().ok_or(UNAVAILABLE)?;
            if size < (u64::from(MIN_RAM_GIB) << 30) || !size.is_multiple_of(1 << 30) {
                return Err(UNAVAILABLE.into());
            }
            let base = u32::try_from(size / MIB).map_err(|_| UNAVAILABLE)?;
            // QEMU includes the entire empty hot-add device in plugged-memory.
            // Accept only the device created for this machine's RAM file.
            let extra = answer["return"]["plugged-memory"].as_u64().unwrap_or(0);
            if extra != 0 {
                let devices = self
                    .context
                    .ask_monitor(None, &Command::bare("query-memory-devices"))
                    .ok_or(UNAVAILABLE)?;
                let dev = &devices["return"][0];
                if dev["type"] != "hv-balloon"
                    || dev["data"]["id"] != "loans"
                    || dev["data"]["max-size"].as_u64() != Some(extra)
                    || !extra.is_multiple_of(1 << 30)
                {
                    return Err(UNAVAILABLE.into());
                }
            }
            self.memory.growth_after = self.context.clock.now() + Duration::from_secs(60);
            self.memory.initial = base;
            self.memory.peak = base;
            self.memory.maximum =
                base.checked_add(u32::try_from(extra / MIB).map_err(|_| UNAVAILABLE)?).ok_or(UNAVAILABLE)?;
            self.memory.qemu = self.seen.map(|(_, seen)| seen);
        }
        Ok(self.memory.maximum)
    }

    // Read only the block count of the sealed RAM file handed to this
    // QEMU instance. Its length includes a PCI hole and unused capacity.
    // If procfs is restricted, conservatively count the entire extension.
    fn untouched(&self, actual: u32) -> u32 {
        use guesthouse_daemon::handover::Part;
        let extra = actual.saturating_sub(self.memory.initial);
        let Some((_, qemu)) = self.seen else { return extra };
        let part = Part::Ram;
        let path =
            self.context.processes.join(qemu.pid.to_string()).join("fd").join(part.descriptor().to_string());
        let expected = std::path::PathBuf::from(part.shown_as(self.context.slot));
        if std::fs::read_link(&path).ok() != Some(expected) {
            return extra;
        }
        let Ok(info) = path.metadata() else { return extra };
        if !info.is_file() || Seen::now(self.context, qemu.pid) != Some(qemu) {
            return extra;
        }
        unbacked_mib(actual, info.blocks())
    }

    fn read_memory(&mut self) -> Result<MemoryStatus, String> {
        let maximum = self.boot_maximum()?;
        let read = |name| self.context.ask_monitor(None, &Command::bare(name)).ok_or(UNAVAILABLE);
        let mib = |n: &serde_json::Value| u32::try_from(n.as_u64()? / MIB).ok();
        let actual = mib(&read("query-balloon")?["return"]["actual"]).ok_or(UNAVAILABLE)?;
        let report = read("query-hv-balloon-status-report")?;
        let available = mib(&report["return"]["available"]).ok_or(UNAVAILABLE)?;
        let committed = mib(&report["return"]["committed"]).filter(|&n| n > 0);
        // This is a logical driver budget, not a measurement of resident
        // Linux memory. Untouched pages of the shared file can still be sparse.
        let incremental = self.memory.initial < maximum;
        // Keep the reserve tied to QEMU's actual boot, including when the
        // saved manual size is edited while the machine is running.
        let baseline = self.memory.initial;
        // An incremental start can return spare startup pages too. The
        // Windows reserve and the per-move checks still apply every time.
        let minimum = if incremental { MIN_RAM_GIB * 1024 } else { minimum_for(baseline) };
        let total = total_ram(self.context);
        let available_host = available_ram(self.context);
        let linux_available = if available_host > total { 0 } else { (available_host / MIB) as u32 };
        let linux_margin = ((desktop_headroom(total) + IO_SPACE_GIB * GIB) / MIB) as u32;
        if !(minimum..=maximum).contains(&actual) || available > maximum {
            return Err(UNAVAILABLE.into());
        }
        self.memory.peak = self.memory.peak.max(actual);
        let growth_limited = self.memory.growth_limited;
        let maximum = if growth_limited { self.memory.restore_target() } else { maximum };
        let paging = self.context.clock.now() < self.memory.avoid_reclaim;
        let waiting = (paging
            || available
                < reserve_for(baseline, actual, incremental) + (baseline.min(actual) / 16).min(1024))
            && actual < maximum;
        let pool = Pool::open(self.context, self.context.slot)
            .map_err(|_| "Waiting for the shared RAM budget.")?
            .account(self.untouched(actual));
        let growth_room = pool.room();
        let waiting_guests = pool.waiting;
        pool.report(actual, waiting).map_err(|_| "Could not update the shared RAM budget.")?;
        Ok(MemoryStatus {
            growth_room,
            waiting_guests,
            committed,
            paging,
            maximum,
            baseline,
            initial: self.memory.initial,
            growth_limited,
            minimum,
            actual,
            available,
            linux_available,
            linux_margin,
        })
    }

    // Verify the number an application sees independently of the asynchronous
    // driver report. A cached report alone cannot authorize another reduction.
    fn guest_report(&self) -> Option<(u64, u32, Option<bool>)> {
        let response = self.context.ask_guest(&self.machine, REPORT, 3, None);
        let mut fields = response.split_whitespace();
        let total = fields.next()?.parse::<u64>().ok()?;
        let free = fields.next()?.parse::<u64>().ok()?;
        // Some installations disable the performance provider. Keep the
        // total check working, but don't shrink blindly on those systems.
        let busy = fields.next().and_then(|pages| {
            let rate = pages.parse::<u64>().ok()?;
            let committed = fields.next()?.parse::<u64>().ok()?;
            Some(under_pressure(self.memory.initial, rate, committed))
        });
        (free <= total && fields.next().is_none()).then_some((total, (free / MIB) as u32, busy))
    }

    fn validate_memory(&mut self, s: &mut MemoryStatus) -> Result<(), String> {
        let report = self.guest_report();
        // Once Linux holds any guest pages, a missing report must trigger
        // immediate recovery. Retry only when Windows still has the full loan.
        if self.memory.defer_sample(report.is_some())
            && s.actual == self.memory.peak
            && self.memory.initial < s.maximum
        {
            return Err(UNAVAILABLE.into());
        }
        if let Some((total, _, Some(_))) = report
            && self.memory.unplugged(s.actual, total)
        {
            // Do not materialize unplugged hardware again on revocation.
            self.memory.peak = s.actual;
            self.memory.total = Some(total);
        }
        let installed = u64::from(self.memory.peak) * MIB;
        if let Some((total, free, busy)) = report
            && total <= installed
            && total > installed.saturating_sub(256 * MIB)
            && self.memory.total.map_or(s.actual == self.memory.peak, |original| {
                total == original
                    || (self.memory.initial < s.maximum && total > original && s.actual == self.memory.peak)
            })
        {
            if busy != Some(false) {
                // A missing counter vetoes a reduction without inventing
                // demand. Confirmed pressure also asks for a short recovery.
                if busy == Some(true) {
                    self.memory.avoid_reclaim = self.context.clock.now() + Duration::from_secs(30);
                }
                s.paging = true;
            }
            self.memory.total = Some(total);
            self.memory.checked = s.actual;
            self.memory.next_report = self.context.clock.now() + INTERVAL;
            s.available = s.available.min(free);
            return Ok(());
        }
        // The agent can still be starting before the first adjustment.
        if self.memory.owner.is_none() {
            return Err(UNAVAILABLE.into());
        }
        let reason = self.memory.lose_report(report.is_none(), self.context.clock.now());
        self.release_memory();
        Err(reason.into())
    }

    fn set_target(&self, actual: u32, mib: u32) -> Result<(), String> {
        // Check again under the shared lock. A peer may have grown since
        // memory-status, especially while the guest agent was answering.
        if mib > actual {
            Pool::open(self.context, self.context.slot)
                .and_then(|pool| pool.account(self.untouched(actual)).claim(actual, mib))
                .map_err(|_| "Waiting for Linux or another Windows guest to return RAM.")?;
        }
        self.send_target(mib)
    }

    fn send_target(&self, mib: u32) -> Result<(), String> {
        let cmd = Command::new("balloon", json!({"value": u64::from(mib) * MIB}));
        if self.context.ask_monitor(None, &cmd).is_some_and(|r| r["return"].is_object()) {
            Ok(())
        } else {
            Err("The memory driver did not accept the request.".into())
        }
    }

    pub(super) fn memory_status(&mut self, id: &str) -> Result<MemoryStatus, String> {
        if !self.memory_enabled(id) {
            return Err(OFF.into());
        }
        if self.memory.verification == Verification::Blocked {
            return Err(UNSAFE.into());
        }
        let mut s = self.read_memory()?;
        if self.memory.verification != Verification::Current {
            let now = self.context.clock.now();
            if !self.memory.can_verify(s.actual, now) {
                return Err(PAUSED.into());
            }
            let report = self.guest_report();
            self.memory.confirm_restore(s.actual, self.context.clock.now(), report)?;
            // A fresh driver sample and the normal target checks are still
            // required. This request only completed the recovery handshake.
            return Err("Windows memory verified. Rechecking available RAM.".into());
        }
        if self.memory.owner.as_deref() == Some(id) {
            self.memory.expires = self.context.clock.now() + LEASE;
            let settled = self.memory.pending.is_none_or(|target| s.actual.abs_diff(target) <= 1);
            // A desktop can run out of commit even when the physical free
            // count is flat. Keep sampling while Linux holds guest pages.
            let due = (s.actual < self.memory.peak || self.memory.initial < s.maximum)
                && self.context.clock.now() >= self.memory.next_report;
            if (s.actual != self.memory.checked || due) && (settled || self.memory.initial == s.maximum) {
                self.validate_memory(&mut s)?;
            }
            // The driver can materialize every returned page immediately.
            // With pressure on both systems, let the controller restore
            // smaller chunks as Linux headroom becomes available.
            if s.available < reserve(s)
                && self.memory.initial == s.maximum
                && s.actual < s.maximum
                && allowed(s, s.maximum)
            {
                self.release_memory();
            } else if self.memory.pending.is_some_and(|target| s.actual.abs_diff(target) <= 1) {
                self.memory.pending = None;
            }
        }
        Ok(s)
    }

    pub(super) fn memory_target(&mut self, id: &str, target: u32) -> Result<(), String> {
        if !self.memory_enabled(id) {
            return Err(OFF.into());
        }
        if self.memory.owner.as_deref().is_some_and(|owner| owner != id) {
            return Err("Another plugin controls this machine's memory.".into());
        }
        let mut s = self.memory_status(id)?;
        if self.memory.initial == s.maximum && target == s.maximum && allowed(s, target) {
            self.set_target(s.actual, s.maximum)?;
            self.memory.owner = None;
            self.memory.pending = None;
            self.memory.restore = false;
            return Ok(());
        }
        let now = self.context.clock.now();
        if target > self.memory.peak && now < self.memory.growth_after {
            return Err("Waiting for the startup load to settle.".into());
        }
        if self.memory.restore
            || self.memory.pending.is_some()
            || !allowed(s, target)
            || (self.memory.initial < s.maximum && target.saturating_sub(s.actual) > 2048)
            || ((target < s.actual || self.memory.initial < s.maximum) && now < self.memory.next)
        {
            return Err("Wait for the current target and leave Windows enough free memory.".into());
        }
        if target < s.actual || (self.memory.initial < s.maximum && self.memory.total.is_none()) {
            self.validate_memory(&mut s)?;
            if target < s.actual && s.paging {
                return Err("Reclaim paused. Windows needs a quiet paging and commit report.".into());
            }
            if !allowed(s, target) {
                if self.memory.owner.is_some() {
                    self.release_memory();
                }
                return Err("Windows needs its available memory.".into());
            }
        }
        self.memory.qemu = self.seen.map(|(_, seen)| seen);
        self.memory.owner = Some(id.to_owned());
        self.memory.expires = now + LEASE;
        self.memory.next =
            now + if self.memory.initial < s.maximum || fast_step(s) { FAST } else { INTERVAL };
        self.memory.pending = Some(target);
        // A timeout can also mean that QEMU received the request but the reply was lost.
        self.memory.restore = true;
        self.set_target(s.actual, target)?;
        self.memory.restore = false;
        Ok(())
    }

    // Releases bypass the rate limit. Retain ownership until QEMU confirms
    // receipt so the next supervision tick can retry a lost response.
    fn release_memory(&mut self) {
        self.memory.restore = true;
        // Revocation must not grant every formerly borrowed page at once
        // if a Linux application or another guest has taken that space.
        let Ok(s) = self.read_memory() else { return };
        let wanted = self.memory.restore_target();
        let safe = s.actual.saturating_add(s.growth_room).min(wanted);
        if self.set_target(s.actual, safe).is_ok() {
            self.memory.pending = None;
            if safe == wanted {
                self.memory.owner = None;
                self.memory.restore = false;
            } else {
                // Cancel any outstanding command now. Retry a partial
                // return later, while this host process still supervises it.
                self.memory.next = self.context.clock.now() + FAST;
            }
        }
    }

    pub(super) fn check_memory(&mut self, now: Duration, ending: bool) {
        let Some(previous) = self.memory.qemu else { return };
        if self.look.as_ref().and_then(|l| l.qemu).is_some_and(|pid| pid != previous.pid)
            || self.seen.is_some_and(|(_, seen)| seen != previous)
        {
            self.memory = Control::default();
            return;
        }
        let Some(id) = self.memory.owner.as_deref() else { return };
        if self.seen != Some((self.context.slot.number(), previous)) {
            return;
        }
        // A successful QMP write is only an acknowledgement. If Windows
        // never adds the requested block, stop asking for new hardware this
        // boot. Ordinary loans within the confirmed size remain possible.
        let expired = self.memory.pending.is_some() && now >= self.memory.next + INTERVAL;
        if expired && self.memory.pending.is_some_and(|n| n > self.memory.peak) {
            self.memory.growth_limited = true;
        }
        if self.memory.restore && self.memory.pending.is_none() && !ending && now < self.memory.next {
            return;
        }
        // Only a live, consenting controller may retain a reduced target.
        // Never aim a stale lease at a different VM reusing the same slot.
        if ending || self.memory.restore || !self.memory_enabled(id) || now >= self.memory.expires || expired
        {
            self.release_memory();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refill_can_be_sparse_even_below_the_startup_size() {
        let blocks = MIB / 512;
        assert_eq!(unbacked_mib(8192, 6144 * blocks), 2048);
        assert_eq!(unbacked_mib(6144, 5120 * blocks + 1), 1024);
        assert_eq!(unbacked_mib(16384, 8192 * blocks), 8192);
        assert_eq!(unbacked_mib(4096, 5120 * blocks), 0);
    }
    #[test]
    fn limits_and_fast_return() {
        let s = MemoryStatus {
            maximum: 24576,
            baseline: 24576,
            initial: 24576,
            growth_limited: false,
            growth_room: u32::MAX,
            waiting_guests: 0,
            committed: None,
            paging: false,
            linux_available: 16384,
            linux_margin: 8192,
            minimum: 18432,
            actual: 22528,
            available: 6656,
        };
        assert!(allowed(s, 22016));
        assert!(!allowed(MemoryStatus { paging: true, ..s }, 22016));
        assert!(!allowed(MemoryStatus { growth_room: 256, ..s }, 24576));
        assert!(!allowed(s, 21760));
        assert!(!allowed(s, 24577));
        assert!(!allowed(s, 0));
        assert!(!allowed(MemoryStatus { actual: 18432, ..s }, 18176));
        assert!(!allowed(MemoryStatus { available: 6655, ..s }, 22016));
        assert!(allowed(MemoryStatus { available: 0, ..s }, 24576));
    }

    #[test]
    fn reclaim_depends_on_guest_size_and_both_systems() {
        assert_eq!(reserve_for(16384, 8192, true), 2048);
        assert_eq!(reserve_for(16384, 8192, false), 4096);
        assert_eq!(minimum_for(4096), 4096);
        assert_eq!(minimum_for(5120), 4096);
        assert_eq!(minimum_for(6144), 4608);
        let small = MemoryStatus {
            maximum: 6144,
            baseline: 6144,
            initial: 6144,
            growth_limited: false,
            growth_room: u32::MAX,
            waiting_guests: 0,
            committed: None,
            paging: false,
            minimum: 4608,
            actual: 6144,
            linux_available: 3072,
            linux_margin: 4096,
            available: 3072,
        };
        assert!(allowed(small, 5632));
        assert!(!allowed(small, 5376));
        assert!(!allowed(MemoryStatus { available: 1700, ..small }, 5888));
        assert!(!allowed(MemoryStatus { actual: 4608, ..small }, 6144));
        assert!(allowed(MemoryStatus { actual: 4608, linux_available: 4608, ..small }, 5120));
        let expanded = MemoryStatus {
            maximum: 49152,
            baseline: 24576,
            initial: 24576,
            growth_limited: false,
            growth_room: u32::MAX,
            waiting_guests: 0,
            committed: None,
            paging: false,
            minimum: 18432,
            actual: 49152,
            linux_available: 21504,
            linux_margin: 18432,
            available: 20000,
        };
        assert!(allowed(expanded, 47104));
        assert!(!allowed(expanded, 46848));
        assert!(!allowed(MemoryStatus { available: 10000, ..expanded }, 47104));
        assert!(!allowed(MemoryStatus { actual: 24576, ..expanded }, 22528));
        assert!(!allowed(MemoryStatus { actual: 24576, ..expanded }, 49152));
    }
}
