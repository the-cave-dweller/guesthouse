use super::*;
use crate::headless::args::Command;
use crate::headless::events::{Facts, between, reader_gone, watch};
use serde_json::Value;

fn facts(state: State) -> Facts {
    Facts {
        id: "work".into(),
        name: "Office PC".into(),
        os: "windows",
        state,
        task: None,
        step: String::new(),
        error: String::new(),
        slot: Some(0),
        boots: 0,
    }
}

fn named(said: Vec<(&'static str, Facts)>) -> Vec<&'static str> {
    said.into_iter().map(|(event, _)| event).collect()
}

fn task(state: State, action: &str, step: &str) -> Facts {
    Facts { task: Some(action.into()), step: step.into(), ..facts(state) }
}

#[test]
fn events_status_and_show_take_json() {
    let parsed = |line: &str| format!("{:?}", args::parse(&words(line)).unwrap());
    let all = Command::Events { name: None, json: true };
    assert_eq!(parsed("events --json"), format!("{all:?}"));
    assert_eq!(parsed("events work"), format!("{:?}", Command::Events { name: Some("work"), json: false }));
    assert_eq!(parsed("status work --json"), format!("{:?}", Command::Status { name: "work", json: true }));
    assert_eq!(parsed("show work"), format!("{:?}", Command::Show { name: "work", json: false }));
    assert!(usage_of("events a b").contains("events takes a machine, or none for every machine."));
    assert!(usage_of("status work --yes").contains("status has no option --yes."));
}

#[test]
fn a_start_is_said_from_its_first_step_to_its_desktop() {
    let off = facts(State::Off);
    assert_eq!(named(between(None, &off)), ["now"]);
    let starting = task(State::Starting, "start", "Getting ready");
    assert_eq!(named(between(Some(&off), &starting)), ["starting"]);
    let waiting = task(State::Starting, "start", "Waiting for Windows");
    assert_eq!(named(between(Some(&starting), &waiting)), ["step"]);
    assert!(between(Some(&waiting), &waiting).is_empty(), "nothing changed, nothing is said");
    let ready = Facts { boots: 1, ..facts(State::Running) };
    assert_eq!(named(between(Some(&waiting), &ready)), ["ready"]);
    let stopping = task(State::Stopping, "stop", "Shutting down Windows");
    assert_eq!(named(between(Some(&ready), &stopping)), ["stopping"]);
    assert_eq!(named(between(Some(&stopping), &off)), ["stopped"]);
    assert_eq!(named(between(Some(&ready), &off)), ["stopped"], "one that went by itself");
    assert_eq!(named(between(Some(&off), &ready)), ["running"], "one started some other way");
}

#[test]
fn a_start_that_ends_off_with_an_error_failed() {
    let starting = task(State::Starting, "start", "Waiting for Windows");
    let broke = Facts { error: "It broke.".into(), ..facts(State::Off) };
    assert_eq!(named(between(Some(&starting), &broke)), ["failed"]);
    assert_eq!(named(between(Some(&starting), &facts(State::Off))), ["stopped"]);
    let installing = task(State::Installing, "install", "Copying Windows");
    assert_eq!(named(between(Some(&installing), &broke)), ["failed"]);
}

#[test]
fn a_task_that_leaves_the_state_as_it_was_is_said_with_its_own_name_at_both_ends() {
    let running = Facts { boots: 1, ..facts(State::Running) };
    let recipe = Facts { boots: 1, ..task(State::Running, "recipe", "Installing Steam") };
    assert_eq!(named(between(Some(&running), &recipe)), ["task-started"]);
    let done = Facts { error: "Steam did not install.".into(), ..running.clone() };
    let said = between(Some(&recipe), &done);
    assert_eq!(named(said.clone()), ["task-finished"]);
    assert_eq!(said[0].1.task.as_deref(), Some("recipe"), "the task that finished");
    assert_eq!(said[0].1.error, "Steam did not install.");
    let display = task(State::Running, "apply_display", "Setting the display");
    assert_eq!(named(between(Some(&recipe), &display)), ["task-finished", "task-started"]);
}

#[test]
fn a_restart_is_a_boot_after_the_first() {
    let starting = task(State::Starting, "start", "Waiting for Windows");
    let booted = Facts { boots: 1, ..starting.clone() };
    assert!(between(Some(&starting), &booted).is_empty(), "the first boot is the start's own");
    let running = Facts { boots: 1, ..facts(State::Running) };
    let again = Facts { boots: 2, ..running.clone() };
    assert_eq!(named(between(Some(&running), &again)), ["guest-restarted"]);
    let after = Facts { boots: 2, ..task(State::Running, "after_reboot", "Waiting for the desktop") };
    assert_eq!(named(between(Some(&running), &after)), ["task-started", "guest-restarted"]);
    let new_vm = Facts { boots: 0, ..starting };
    assert!(between(Some(&again), &new_vm).iter().all(|(event, _)| *event != "guest-restarted"));
}

fn lines(out: &[u8]) -> Vec<Value> {
    String::from_utf8_lossy(out).lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

fn events_of(seen: &[Value]) -> Vec<&str> {
    seen.iter().map(|line| line["event"].as_str().unwrap()).collect()
}

/// The machine is moved along between looks, as its task and its VM would move it.
#[test]
fn events_follow_the_task_file_and_the_vm() {
    let scratch = Scratch::new();
    let context = scratch_context(&scratch);
    let machine = make(&context, "work", "Office PC", Kind::Plain);
    make(&context, "lab", "Lab", Kind::Plain);
    let serial = context.run_folder(None).join("serial.log");
    let mut look = 0;
    let mut out = Vec::new();
    let result = watch(&context, Some("work"), true, &mut out, || {
        look += 1;
        match look {
            1 => {
                fake_process(&context, 79, &["guesthouse-task", "start", "work"], &[], "");
                let record = TaskRecord {
                    action: "start".into(),
                    machine: "work".into(),
                    pid: 79,
                    step: "Getting ready".into(),
                    ..Default::default()
                };
                write_task(&context, None, &record).unwrap();
            }
            2 => {
                running(&context, &machine, 40);
                fs::create_dir_all(serial.parent().unwrap()).unwrap();
                fs::write(&serial, "BdsDxe: starting\n").unwrap();
                let mut record = crate::tasks::read_task(&context, None);
                record.step = "Waiting for the guest".into();
                write_task(&context, None, &record).unwrap();
            }
            3 => {
                let mut record = crate::tasks::read_task(&context, None);
                record.pid = 0;
                write_task(&context, None, &record).unwrap();
            }
            4 => fs::write(&serial, "BdsDxe: starting\nBdsDxe: starting\n").unwrap(),
            5 => fs::remove_dir_all(context.processes.join("40")).unwrap(),
            _ => return false,
        }
        true
    });
    assert!(result.is_ok());
    let seen = lines(&out);
    assert_eq!(events_of(&seen), ["now", "starting", "step", "ready", "guest-restarted", "stopped"]);
    assert!(
        seen.iter().all(|line| line["id"] == "work" && line["name"] == "Office PC"),
        "only the one asked for"
    );
    assert_eq!(seen[0]["state"], "off");
    assert_eq!(seen[0]["task"], Value::Null);
    assert_eq!(
        (&seen[1]["state"], &seen[1]["task"], &seen[1]["step"]),
        (&"starting".into(), &"start".into(), &"Getting ready".into())
    );
    assert_eq!((&seen[2]["step"], &seen[2]["boots"]), (&"Waiting for the guest".into(), &1.into()));
    assert_eq!((&seen[3]["state"], &seen[3]["step"]), (&"running".into(), &"".into()));
    assert_eq!(seen[4]["boots"], 2);
    assert_eq!((&seen[5]["state"], &seen[5]["boots"]), (&"off".into(), &0.into()));
    assert!(
        seen.iter().all(|line| line["time"].as_u64().is_some_and(|time| time > 0) && line["os"] == "plain")
    );
}

#[test]
fn a_machine_that_is_removed_is_said_once_more_and_following_it_alone_ends() {
    let scratch = Scratch::new();
    let context = scratch_context(&scratch);
    let lab = make(&context, "lab", "Lab", Kind::Plain);
    let mut looks = 0;
    let mut out = Vec::new();
    let result = watch(&context, Some("lab"), false, &mut out, || {
        looks += 1;
        fs::remove_file(lab.folder(&context).join(crate::machine::MACHINE_FILE)).unwrap();
        looks < 5
    });
    assert!(result.is_ok());
    assert_eq!(looks, 1, "it ended at the look that found it gone");
    let text = String::from_utf8(out).unwrap();
    let said: Vec<&str> = text.lines().map(|line| line.split_once(' ').unwrap().1).collect();
    assert_eq!(said, ["Lab now", "Lab removed"]);
}

#[test]
fn a_machine_whose_file_cannot_be_read_for_a_moment_is_not_removed() {
    let scratch = Scratch::new();
    let context = scratch_context(&scratch);
    let lab = make(&context, "lab", "Lab", Kind::Plain);
    let file = lab.folder(&context).join(crate::machine::MACHINE_FILE);
    let mut looks = 0;
    let mut out = Vec::new();
    let result = watch(&context, Some("lab"), true, &mut out, || {
        looks += 1;
        match looks {
            1 => fs::write(&file, "{").unwrap(),
            2 => lab.save(&context).unwrap(),
            _ => return false,
        }
        true
    });
    assert!(result.is_ok());
    assert_eq!(events_of(&lines(&out)), ["now"], "the same machine, nothing changed");
}

#[test]
fn every_machine_is_followed_when_none_is_named() {
    let scratch = Scratch::new();
    let context = scratch_context(&scratch);
    make(&context, "work", "Office PC", Kind::Plain);
    let mut out = Vec::new();
    let mut looks = 0;
    let result = watch(&context, None, true, &mut out, || {
        looks += 1;
        if looks == 1 {
            make(&context, "lab", "Lab", Kind::Linux);
        }
        looks < 2
    });
    assert!(result.is_ok());
    let seen = lines(&out);
    let ids: Vec<(&str, &str)> =
        seen.iter().map(|line| (line["event"].as_str().unwrap(), line["id"].as_str().unwrap())).collect();
    assert_eq!(
        ids,
        [("now", "work"), ("now", "lab")],
        "a machine made meanwhile is followed from its first look"
    );
}

#[test]
fn a_pipe_or_socket_whose_reader_has_gone_is_seen_without_a_write() {
    use std::os::fd::AsFd;
    let (reader, writer) = std::io::pipe().unwrap();
    assert!(!reader_gone(writer.as_fd()), "the reader is still there");
    drop(reader);
    assert!(reader_gone(writer.as_fd()), "a pipe with no reader, as after `| head`");
    let (here, there) = std::os::unix::net::UnixStream::pair().unwrap();
    assert!(!reader_gone(here.as_fd()));
    drop(there);
    assert!(reader_gone(here.as_fd()), "a socket whose peer closed, as ssh's when its session ends");
}

#[test]
fn status_json_has_the_fields_of_an_event_and_the_notes() {
    let scratch = Scratch::new();
    let context = scratch_context(&scratch);
    make(&context, "work", "Office PC", Kind::Plain);
    let record = TaskRecord {
        action: "start".into(),
        machine: "work".into(),
        error: "It broke.".into(),
        ..Default::default()
    };
    write_task(&context, None, &record).unwrap();
    let (out, result) = said(&context, "status work --json");
    assert_eq!(result, Ok(()));
    let shown: Value = serde_json::from_str(out.trim_end()).unwrap();
    assert_eq!(shown["id"], "work");
    assert_eq!(shown["state"], "off");
    assert_eq!(shown["task"], Value::Null);
    assert_eq!(shown["error"], "It broke.");
    assert_eq!(shown["notes"], serde_json::json!(["It broke."]));
    assert!(shown.get("event").is_none() && shown.get("boots").is_some());
}

#[test]
fn show_json_has_the_settings_by_their_keys_and_words() {
    let scratch = Scratch::new();
    let context = scratch_context(&scratch);
    let machine = Machine { installing: true, ..make(&context, "work", "Office PC", Kind::Plain) };
    machine.save(&context).unwrap();
    let (text, _) = said(&context, "show work");
    let (out, result) = said(&context, "show work --json");
    assert_eq!(result, Ok(()));
    assert_eq!(out.lines().count(), 1, "{out}");
    let shown: Value = serde_json::from_str(out.trim_end()).unwrap();
    assert_eq!(shown["name"], "Office PC");
    assert_eq!(shown["allow-mcp"], "off");
    assert_eq!(shown["notes"], serde_json::json!(["Its install has not finished."]));
    for line in text.lines().filter(|line| !line.ends_with('.')) {
        let (key, value) = line.split_once(' ').unwrap();
        assert_eq!(shown[key], value.trim_start(), "{key}");
    }
}
