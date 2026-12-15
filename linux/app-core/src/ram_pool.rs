//! Each GPU slot has a separate controller. Two controllers may see the same
//! MemAvailable sample before either guest has touched its new pages. Record
//! short-lived promises under one lock in this user's runtime directory.
//! These are accounting entries only. They never allocate or pin host pages.
use crate::context::Context;
use crate::host::{GIB, IO_SPACE_GIB, available_ram, desktop_headroom, total_ram};
use guesthouse_daemon::slot::{SLOTS, Slot};
use rustix::fs::OFlags;
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
struct Claim {
    until: u64,
    target: u32,
    pending: u32,
    // Acknowledged pages can still be holes in the shared RAM
    // file. Linux counts them as available until Windows writes to them.
    #[serde(default)]
    untouched: u32,
    #[serde(default)]
    accounted_until: u64,
    waiting_until: u64,
}

type Claims = [Claim; SLOTS as usize];

pub(crate) struct Pool {
    file: File,
    claims: Claims,
    index: usize,
    now: u64,
    spare: u32,
    pub waiting: u32,
}

impl Pool {
    pub fn open(context: &Context, slot: Slot) -> io::Result<Self> {
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
            .open(context.paths.runtime.join("memory-pool-v1"))?;
        if !file.metadata()?.is_file() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        // Never hold this lock across QMP or a guest query. A competing
        // request can simply try again on the next controller poll.
        let mut attempts = 0;
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(std::fs::TryLockError::WouldBlock) if attempts < 3 => {
                    attempts += 1;
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                Err(err) => return Err(err.into()),
            }
        }
        let mut bytes = Vec::new();
        (&mut file).take(4096).read_to_end(&mut bytes)?;
        let claims: Claims =
            if bytes.is_empty() { Default::default() } else { serde_json::from_slice(&bytes)? };
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let total = total_ram(context);
        let free = available_ram(context);
        let keep = desktop_headroom(total) + IO_SPACE_GIB * GIB;
        let mut spare = if free <= total { (free.saturating_sub(keep) >> 20) as u32 } else { 0 };
        let index = usize::from(slot.number());
        let mut waiting = 0;
        for (i, peer) in claims.iter().enumerate() {
            if i == index {
                continue;
            }
            // Discard stale claims after a crash or a backward clock jump.
            if (1..=90).contains(&peer.until.saturating_sub(now)) {
                spare = spare.saturating_sub(peer.pending);
            }
            if (1..=25).contains(&peer.accounted_until.saturating_sub(now)) {
                spare = spare.saturating_sub(peer.untouched);
            }
            if (1..=25).contains(&peer.waiting_until.saturating_sub(now)) {
                waiting += 1;
            }
        }
        Ok(Self { file, claims, index, now, spare, waiting })
    }

    // An idle VM doesn't need a reserved slice. Split only between guests
    // asking for space and leave the last partial block to Linux.
    pub fn room(&self) -> u32 {
        // If only one block fits, let the first claimant have it.
        // Otherwise all waiting controllers would round their share to zero.
        (self.spare / (1 + self.waiting)).max(self.spare.min(256)) / 256 * 256
    }

    fn save(mut self) -> io::Result<()> {
        let bytes = serde_json::to_vec(&self.claims)?;
        self.file.rewind()?;
        self.file.write_all(&bytes)?;
        self.file.set_len(bytes.len() as u64)
    }

    // Refresh even when there is no pending command. Otherwise two
    // identical MemAvailable samples could fund the same pages twice.
    pub fn account(mut self, untouched: u32) -> Self {
        let mine = &mut self.claims[self.index];
        // Regular telemetry must not extend the deadline of a failed
        // command. Only a new claim can renew the pending grant.
        mine.untouched = untouched;
        mine.accounted_until = self.now + 25;
        self.spare = self.spare.saturating_sub(untouched);
        self
    }

    pub fn report(mut self, actual: u32, waiting: bool) -> io::Result<()> {
        let mine = &mut self.claims[self.index];
        // Partial progress can only reduce the pending amount. A later
        // reduction must never resurrect an old grant.
        mine.pending = mine.pending.min(mine.target.saturating_sub(actual));
        mine.waiting_until = if waiting { self.now + 25 } else { 0 };
        self.save()
    }

    pub fn claim(mut self, actual: u32, target: u32) -> io::Result<()> {
        let pending = target.saturating_sub(actual);
        if pending > self.room() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let mine = &mut self.claims[self.index];
        mine.pending = pending;
        mine.target = target;
        // A cold start takes longer than an in-guest request. The first
        // confirmed report normally clears the entry before its deadline.
        mine.until = self.now + if actual == 0 { 90 } else { 25 };
        self.save()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slots;
    use crate::testing::{Scratch, scratch_context};

    #[test]
    fn a_sparse_extension_reduces_room_until_backed_or_returned() {
        let scratch = Scratch::new();
        let mut context = scratch_context(&scratch);
        std::fs::create_dir_all(&context.paths.runtime).unwrap();
        context.meminfo = scratch.write("host", "MemTotal: 20971520 kB\nMemAvailable: 9437184 kB\n");
        let open = |i| Pool::open(&context, slots::number(i)).unwrap();
        assert_eq!(open(0).room(), 4096);
        open(0).account(2048).claim(10240, 11264).unwrap();
        assert_eq!(open(1).room(), 1024);
        open(0).account(3072).report(11264, false).unwrap();
        assert_eq!(open(1).room(), 1024);
        assert!(open(0).account(3072).claim(11264, 13312).is_err());
        scratch.write("host", "MemTotal: 20971520 kB\nMemAvailable: 7340032 kB\n");
        open(0).account(1024).report(11264, false).unwrap();
        assert_eq!(open(1).room(), 1024);
        open(0).account(0).report(10240, false).unwrap();
        assert_eq!(open(1).room(), 2048);
    }

    #[test]
    fn refreshing_sparse_memory_does_not_renew_a_failed_grant() {
        let scratch = Scratch::new();
        let mut context = scratch_context(&scratch);
        std::fs::create_dir_all(&context.paths.runtime).unwrap();
        context.meminfo = scratch.write("host", "MemTotal: 16777216 kB\nMemAvailable: 6291456 kB\n");
        let open = |i| Pool::open(&context, slots::number(i)).unwrap();
        open(0).account(512).claim(6144, 7168).unwrap();
        assert_eq!(open(1).room(), 512);
        let mut expired = open(0);
        expired.claims[0].until = expired.now - 1;
        expired.account(512).report(6144, false).unwrap();
        assert_eq!(open(1).room(), 1536);
    }

    #[test]
    fn parallel_windows_share_only_live_surplus() {
        let scratch = Scratch::new();
        let mut context = scratch_context(&scratch);
        std::fs::create_dir_all(&context.paths.runtime).unwrap();
        context.meminfo = scratch.write("host", "MemTotal: 16777216 kB\nMemAvailable: 6291456 kB\n");
        let open = |i| Pool::open(&context, slots::number(i)).unwrap();
        let first = open(0);
        assert!(Pool::open(&context, slots::number(1)).is_err());
        assert_eq!(first.room(), 2048);
        first.report(6144, true).unwrap();
        let other = open(1);
        assert_eq!(other.waiting, 1);
        assert_eq!(other.room(), 1024);
        other.claim(4096, 5120).unwrap();
        assert!(open(0).claim(6144, 8192).is_err());
        open(0).claim(6144, 7168).unwrap();
        assert_eq!(open(2).room(), 0);
        open(1).report(4608, false).unwrap();
        assert_eq!(open(0).room(), 1536);
        open(1).report(5120, false).unwrap();
        open(0).report(7168, false).unwrap();
        assert_eq!(open(2).room(), 2048);
        // A VM that vanishes cannot reserve a share forever.
        let mut old = open(0);
        old.claims[0] = Claim {
            until: old.now - 1,
            target: 8192,
            pending: 2048,
            waiting_until: old.now - 1,
            untouched: 512,
            accounted_until: old.now - 1,
        };
        old.save().unwrap();
        assert_eq!(open(1).room(), 2048);
        scratch.write("host", "MemTotal: 16777216 kB\nMemAvailable: 3670016 kB\n");
        assert_eq!(open(0).room(), 0);
        assert!(open(1).claim(7168, 7424).is_err());
    }
}
