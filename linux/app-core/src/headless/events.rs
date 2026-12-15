//! `guesthouse-vm events [MACHINE]`: what the machines do, a line each time it changes, for a program
//! that wants to act when a machine starts, comes up, restarts or stops, without asking again and
//! again itself. `status MACHINE --json` is one look of the same kind.
//!
//! Nothing here is new to Guesthouse: each look is the one `status` takes, from each slot's task file
//! and the processes that are running, and the guest's restarts are its boots in this run of the VM,
//! as the app counts them. So it follows machines started and stopped by the app, by another
//! `guesthouse-vm` or by a task, with the app closed or open, and it changes nothing.
//!
//! With `--json` each line is one JSON object, and its fields keep their names: a new field can come,
//! and none goes or changes its meaning. `docs/headless.md` lists them.

use super::kind_word;
use crate::actions::boots;
use crate::context::Context;
use crate::failure::Result;
use crate::log::clock_text;
use crate::machine::{MACHINE_FILE, Machine, load_all};
use crate::process_stat::Seen;
use crate::slots;
use crate::tasks::{State, Status, status_looking};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How often the machines are looked at. A look reads every slot and every process, and nothing a
/// machine does is over in less.
const BETWEEN_LOOKS: Duration = Duration::from_secs(1);

/// What one look found of a machine, in the words of an event's line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct Facts {
    pub id: String,
    pub name: String,
    pub os: &'static str,
    pub state: State,
    /// The action of the task that is running for it, such as `start` or `after_reboot`.
    pub task: Option<String>,
    /// What that task is doing now.
    pub step: String,
    /// What went wrong last, or a note the machine runs on with.
    pub error: String,
    pub slot: Option<u8>,
    /// How many times the guest has booted in this run of the VM, where its firmware says so, or 0.
    pub boots: usize,
}

impl Facts {
    pub(super) fn of(context: &Context, machine: &Machine, found: &Status) -> Self {
        let up = found.state != State::Off;
        let boots = found.slot.filter(|_| up).map_or(0, |slot| boots(context, Some(slots::number(slot))));
        Self {
            id: machine.id.clone(),
            name: machine.name.clone(),
            os: kind_word(machine.kind),
            state: found.state,
            task: found.busy.then(|| found.action.clone()),
            step: if found.busy { found.step.clone() } else { String::new() },
            error: found.error.clone(),
            slot: found.slot,
            boots,
        }
    }
}

/// An event's line: what happened, when, and the machine as it is after it.
#[derive(Serialize)]
struct Line<'a> {
    event: &'static str,
    /// Seconds since 1970.
    time: u64,
    #[serde(flatten)]
    facts: &'a Facts,
}

/// `status MACHINE --json`: the same fields as an event's, and the notes `status` prints.
#[derive(Serialize)]
struct Look<'a> {
    #[serde(flatten)]
    facts: &'a Facts,
    notes: &'a [String],
}

pub(super) fn write_status(facts: &Facts, notes: &[String], out: &mut dyn Write) -> Result<()> {
    Ok(json_line(out, &Look { facts, notes })?)
}

/// One value as one line of JSON, sent on at once.
fn json_line(out: &mut dyn Write, value: &impl Serialize) -> io::Result<()> {
    writeln!(out, "{}", serde_json::to_string(value).map_err(io::Error::other)?)?;
    out.flush()
}

/// What happened between two looks at a machine, oldest first, each with the facts its line has.
/// The first look is `now`. A state of its own is said by its name, and a task that comes or goes
/// with the state the same is `task-started` or `task-finished`, the second with the task that ended.
pub(super) fn between(before: Option<&Facts>, now: &Facts) -> Vec<(&'static str, Facts)> {
    let Some(before) = before else { return vec![("now", now.clone())] };
    let mut said = Vec::new();
    if now.state != before.state {
        let event = match (before.state, now.state) {
            (_, State::Starting) => "starting",
            (_, State::Installing) => "installing",
            (_, State::Stopping | State::StoppingStalled) => "stopping",
            (State::Starting | State::Installing, State::Running) => "ready",
            (_, State::Running) => "running",
            (State::Starting | State::Installing, _) if !now.error.is_empty() => "failed",
            _ => "stopped",
        };
        said.push((event, now.clone()));
    } else if now.task != before.task {
        if before.task.is_some() {
            said.push(("task-finished", Facts { task: before.task.clone(), ..now.clone() }));
        }
        if now.task.is_some() {
            said.push(("task-started", now.clone()));
        }
    } else if now.step != before.step && now.task.is_some() {
        said.push(("step", now.clone()));
    }
    if before.boots > 0 && now.boots > before.boots {
        said.push(("guest-restarted", now.clone()));
    }
    said
}

/// A line for a person: the clock, the machine, what happened, and the step or what went wrong.
fn text_line(event: &str, facts: &Facts) -> String {
    let ended = matches!(event, "failed" | "stopped" | "task-finished");
    let detail = if ended && !facts.error.is_empty() { &facts.error } else { &facts.step };
    let detail = if detail.is_empty() { String::new() } else { format!(": {detail}") };
    format!("{} {} {event}{detail}", clock_text(), facts.name)
}

/// Follows `only`, or every machine, until whoever reads standard output has gone, which each look
/// asks, so it ends while nothing changes too, or a write fails. A machine that is removed is said
/// once more, as `removed`, and following that one alone ends. One whose file could not be read at a
/// look, as while it is being written, is not taken for removed.
pub(super) fn run(context: &Context, only: Option<&Machine>, json: bool, out: &mut dyn Write) -> Result<()> {
    let stdout = io::stdout();
    let going = watch(context, only.map(|machine| machine.id.as_str()), json, out, || {
        context.clock.sleep(BETWEEN_LOOKS);
        !reader_gone(stdout.as_fd())
    });
    match going {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        other => Ok(other?),
    }
}

/// Whether whoever reads `fd` has gone. A pipe whose reader has closed, or a socket whose peer has,
/// such as ssh's, says so to `poll` without anything written. A terminal or a file never does.
pub(super) fn reader_gone(fd: BorrowedFd) -> bool {
    let mut asked = [PollFd::new(&fd, PollFlags::empty())];
    let ready = poll(&mut asked, Some(&Timespec { tv_sec: 0, tv_nsec: 0 })).unwrap_or(0);
    ready > 0 && asked[0].revents().intersects(PollFlags::ERR | PollFlags::HUP)
}

/// A machine as the last look left it: what was said of it, and its QEMU while it runs.
struct Followed {
    machine: Machine,
    facts: Facts,
    qemu: Option<(u8, Seen)>,
}

/// The looks themselves. `next` waits between them, and says whether to look again.
pub(super) fn watch(
    context: &Context,
    only: Option<&str>,
    json: bool,
    out: &mut dyn Write,
    mut next: impl FnMut() -> bool,
) -> io::Result<()> {
    let mut seen: BTreeMap<String, Followed> = BTreeMap::new();
    loop {
        let time = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
        let mut say = |event: &'static str, facts: &Facts| {
            if json {
                json_line(out, &Line { event, time, facts })
            } else {
                writeln!(out, "{}", text_line(event, facts)).and_then(|()| out.flush())
            }
        };
        let (machines, _) = load_all(context);
        let mut kept = BTreeMap::new();
        for machine in machines.into_iter().filter(|machine| only.is_none_or(|id| machine.id == id)) {
            let before = seen.remove(&machine.id);
            let found = status_looking(context, &machine, before.as_ref().and_then(|last| last.qemu), false);
            let facts = Facts::of(context, &machine, &found);
            for (event, facts) in between(before.as_ref().map(|last| &last.facts), &facts) {
                say(event, &facts)?;
            }
            let qemu = found.slot.zip(found.qemu).filter(|_| found.state == State::Running);
            kept.insert(machine.id.clone(), Followed { machine, facts, qemu });
        }
        let (gone, unread): (Vec<_>, Vec<_>) =
            seen.into_values().partition(|last| !last.machine.folder(context).join(MACHINE_FILE).exists());
        for last in &gone {
            say("removed", &last.facts)?;
        }
        if only.is_some() && !gone.is_empty() {
            return Ok(());
        }
        kept.extend(unread.into_iter().map(|last| (last.machine.id.clone(), last)));
        seen = kept;
        if !next() {
            return Ok(());
        }
    }
}
