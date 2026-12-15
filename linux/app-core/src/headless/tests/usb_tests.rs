use super::*;
use crate::monitor::Command;
use crate::monitor::stand_in::RecordingMonitor;
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;

/// A device in the scratch sysfs, and its node under `/dev/bus/usb`, which this user can open or not.
fn plug(
    scratch: &Scratch,
    folder: &str,
    (bus, address): (u32, u32),
    ids: (&str, &str),
    title: &str,
    opens: bool,
) {
    let fields = [
        ("busnum", bus.to_string()),
        ("devnum", address.to_string()),
        ("idVendor", ids.0.to_owned()),
        ("idProduct", ids.1.to_owned()),
        ("product", title.to_owned()),
        ("bDeviceClass", "00".to_owned()),
    ];
    for (field, value) in fields {
        scratch.write(&format!("usb/{folder}/{field}"), format!("{value}\n"));
    }
    let node = scratch.write(&format!("nodes/{bus:03}/{address:03}"), "");
    let mode = if opens { 0o666 } else { 0o444 };
    fs::set_permissions(node, fs::Permissions::from_mode(mode)).unwrap();
}

/// A keyboard this PC uses, a gadget nobody uses, and one this user cannot open.
fn plugged(scratch: &Scratch) -> (Context, Arc<RecordingMonitor>) {
    let mut context = scratch_context(scratch);
    context.usb_devices = scratch.path("usb");
    context.usb_nodes = scratch.path("nodes");
    let monitor = Arc::new(RecordingMonitor::answering(Some(json!({"return": {}}))));
    context.monitor = monitor.clone();
    plug(scratch, "1-1", (1, 2), ("31e3", "1402"), "Keyboard", true);
    scratch.write("usb/1-1:1.0/bInterfaceClass", "03\n");
    scratch.write("usb/1-1:1.0/bInterfaceProtocol", "01\n");
    plug(scratch, "2-2", (2, 9), ("abcd", "0001"), "Gadget", true);
    plug(scratch, "2-3", (2, 10), ("abcd", "0002"), "Dongle", false);
    (context, monitor)
}

fn asked(monitor: &RecordingMonitor) -> Vec<String> {
    monitor.asked().iter().map(|command| command.name.clone()).collect()
}

fn failure(result: std::result::Result<(), Problem>) -> String {
    match result {
        Err(Problem::Failed(failure)) => failure.0,
        other => panic!("{other:?}"),
    }
}

#[test]
fn usb_words_are_checked() {
    for words in
        ["usb work", "usb work list --yes", "usb work attach", "usb work detach x --yes", "usb work eject x"]
    {
        assert!(usage_of(words).contains("usb needs a machine and list [--json]"), "{words}");
    }
    assert!(usage_of("usb work attach x --json").contains("usb needs a machine"));
}

#[test]
fn the_list_says_what_each_device_is_and_that_an_off_machine_has_none() {
    let scratch = Scratch::new();
    let (context, monitor) = plugged(&scratch);
    make(&context, "work", "Office PC", Kind::Windows);
    let (out, result) = said(&context, "usb work list");
    result.unwrap();
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "usb-1-2   31e3:1402  Keyboard  [this PC is using it: keyboard]");
    assert_eq!(lines[1], "usb-2-9   abcd:0001  Gadget");
    assert_eq!(lines[2], "usb-2-10  abcd:0002  Dongle  [this user cannot open it]");
    assert!(lines[3].contains("Office PC is not running"), "{out}");
    assert!(monitor.asked().is_empty(), "a machine that is off is not asked");
    let (out, result) = said(&context, "usb work list --json");
    result.unwrap();
    let found: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        found[0],
        json!({"id": "usb-1-2", "bus": 1, "address": 2, "vendor": "31e3", "product": "1402",
               "name": "Keyboard", "roles": ["keyboard"], "can_open": true, "attached": false,
               "plugged_in": true})
    );
    assert_eq!(found[2]["can_open"], false);
}

#[test]
fn a_device_goes_to_a_running_machine_as_the_app_gives_it() {
    let scratch = Scratch::new();
    let (context, monitor) = plugged(&scratch);
    let machine = make(&context, "work", "Office PC", Kind::Windows);
    assert!(failure(said(&context, "usb work attach usb-2-9").1).contains("Office PC is not running"));
    running(&context, &machine, 40);

    let refused = failure(said(&context, "usb work attach usb-2-10").1);
    assert!(refused.starts_with("This user cannot open Dongle. Run this once in a terminal"), "{refused}");
    assert!(refused.contains("70-guesthouse-abcd-0002.rules"), "{refused}");
    let refused = failure(said(&context, "usb work attach 31e3:1402").1);
    assert!(refused.contains("This PC is using it: keyboard.") && refused.ends_with("--yes to go on."));
    assert_eq!(asked(&monitor), ["qom-list", "qom-list"], "nothing is attached before it can work");
    assert!(failure(said(&context, "usb work attach abcd:ffff").1).contains("No USB device abcd:ffff"));

    let (out, result) = said(&context, "usb work attach 31e3:1402 --yes");
    result.unwrap();
    assert!(out.starts_with("Attached Keyboard to Office PC."), "{out}");
    let added = json!({"driver": "usb-host", "id": "usb-1-2", "bus": "xhci.0",
                       "hostdevice": "/dev/fdset/1002", "hostbus": 1, "hostaddr": 2});
    assert!(monitor.asked().contains(&Command::new("device_add", added)));

    let (out, _) = said(&context, "usb work detach usb-2-9");
    assert_eq!(out, "Gadget is not attached to Office PC.\n");
    monitor.set_answer(Some(json!({"return": [{"name": "usb-2-9", "type": "child<usb-host>"}]})));
    let (out, _) = said(&context, "usb work attach usb-2-9");
    assert_eq!(out, "Gadget is already attached to Office PC.\n");
    let (out, result) = said(&context, "usb work detach usb-2-9");
    result.unwrap();
    assert_eq!(out, "Detached Gadget. It is this PC's again.\n");
    assert_eq!(monitor.asked().last(), Some(&Command::new("device_del", json!({"id": "usb-2-9"}))));
    let (out, _) = said(&context, "usb work list");
    assert!(out.contains("Gadget  [attached]"), "{out}");
}

#[test]
fn two_devices_of_one_kind_are_told_apart_by_id() {
    let scratch = Scratch::new();
    let (context, _) = plugged(&scratch);
    plug(&scratch, "2-4", (2, 11), ("abcd", "0001"), "Gadget", true);
    let machine = make(&context, "work", "Office PC", Kind::Windows);
    running(&context, &machine, 40);
    let refused = failure(said(&context, "usb work attach ABCD:0001").1);
    assert_eq!(refused, "ABCD:0001 could be any of usb-2-9 (Gadget), usb-2-11 (Gadget). Use the id.");
}

#[test]
fn a_device_unplugged_while_attached_is_listed_and_detached_by_its_id() {
    let scratch = Scratch::new();
    let (context, monitor) = plugged(&scratch);
    let machine = make(&context, "work", "Office PC", Kind::Windows);
    running(&context, &machine, 40);
    let left = json!({"return": [{"name": "usb-2-9", "type": "child<usb-host>"},
                                 {"name": "usb-3-4", "type": "child<usb-host>"}]});
    monitor.set_answer(Some(left));
    let (out, result) = said(&context, "usb work list");
    result.unwrap();
    assert!(out.contains("Gadget  [attached]"), "{out}");
    let line = "usb-3-4   attached, but no longer plugged in. usb work detach usb-3-4 removes it.";
    assert!(out.lines().any(|said| said == line), "{out}");
    let (out, result) = said(&context, "usb work list --json");
    result.unwrap();
    let found: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        found[3],
        json!({"id": "usb-3-4", "bus": 3, "address": 4, "attached": true, "plugged_in": false})
    );

    let (out, result) = said(&context, "usb work detach usb-3-4");
    result.unwrap();
    assert_eq!(out, "Detached usb-3-4, which is no longer plugged in.\n");
    assert_eq!(monitor.asked().last(), Some(&Command::new("device_del", json!({"id": "usb-3-4"}))));
    assert!(failure(said(&context, "usb work detach usb-3-5").1).contains("No USB device usb-3-5"));
}
