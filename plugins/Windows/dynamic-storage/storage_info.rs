//! Ask the running VM which image backs its system disk. Read the live
//! block graph instead of parsing an image while QEMU may be changing it.
use guesthouse_app_core::app_windows::{Launch, Request, connect_side, is_on};
use guesthouse_app_core::context::Context;
use guesthouse_app_core::machine::{Kind, load, valid_id};
use guesthouse_app_core::monitor::Command;
use guesthouse_app_core::slots;
use guesthouse_app_core::tasks::status;
use serde_json::{Value, json};
use std::sync::Arc;

fn summary(reply: &Value, path: &str) -> Option<Value> {
    let disk =
        reply["return"].as_array()?.iter().map(|b| &b["inserted"]).find(|b| b["node-name"] == "hd0")?;
    let image = &disk["image"];
    // A temporary overlay, a physical drive or a separate data file would
    // make the allocation of this one file misleading. Never follow chains.
    if disk["ro"] != false
        || disk["drv"] != "qcow2"
        || disk["backing_file_depth"] != 0
        || image["format"] != "qcow2"
        || image["filename"] != path
        || !image["backing-filename"].is_null()
        || !image["format-specific"]["data"]["data-file"].is_null()
    {
        return None;
    }
    let count = match &image["snapshots"] {
        Value::Null => 0,
        Value::Array(snapshots) => snapshots.len(),
        _ => return None,
    };
    let capacity = image["virtual-size"].as_u64().filter(|size| *size > 0)?;
    Some(json!({"path": path, "capacity": capacity, "snapshots": count}))
}

fn main() -> Result<(), String> {
    let id = std::env::var("GUESTHOUSE_MACHINE").map_err(|_| "missing machine")?;
    let action = std::env::args().nth(1).ok_or("missing action")?;
    if !valid_id(&id) || !matches!(action.as_str(), "report" | "optimize") {
        return Err("invalid request".into());
    }
    let context = Arc::new(Context::from_process().map_err(|e| e.0)?);
    let machine = load(&context, &id).map_err(|e| e.0)?;
    if machine.kind != Kind::Windows
        || machine.installing
        || machine.throwaway
        || machine.system_drive.is_some()
        || !machine.backing_files.is_empty()
    {
        return Err("requires an installed Windows machine with a standalone virtual disk".into());
    }
    let state = status(&context, &machine);
    if state.busy || state.qemu.is_none() {
        return Err("waiting for a stable session".into());
    }
    let slot = Some(slots::number(state.slot.ok_or("machine is off")?));
    let reply = context.ask_monitor(slot, &Command::bare("query-block")).ok_or("no disk report")?;
    let report = summary(&reply, &machine.disk).ok_or("unsupported system disk")?;
    if action == "report" {
        println!("{report}");
        return Ok(());
    }

    // Only a button press can open this dialog. Windows chooses the volume
    // and asks the user before any work. No agent script or elevation here.
    if !is_on(&context, &machine) {
        return Err("enable App Windows to open Optimize Drives".into());
    }
    let mut link = connect_side(&context, &machine, slot).map_err(|e| e.0)?;
    let result = (|| {
        link.wait_ready().map_err(|e| e.to_string())?;
        let request = Request::Launch(Launch::Path {
            path: r"C:\Windows\System32\dfrgui.exe".into(),
            args: String::new(),
        });
        let reply =
            link.client.ask(request, context.app_windows.timing.request).map_err(|e| e.to_string())?;
        if !reply.ok {
            return Err("could not open Optimize Drives".into());
        }
        Ok(())
    })();
    link.end_if_started();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_internal_snapshots_and_ignores_other_disks() {
        let mut reply = json!({"return":[{},{"inserted":{"node-name":"hd0","ro":false,"drv":"qcow2",
            "backing_file_depth":0, "image":{"filename":"os","format":"qcow2","virtual-size":8192,
            "snapshots":[{},{}]}}}]});
        assert_eq!(summary(&reply, "os"), Some(json!({"path":"os","capacity":8192,"snapshots":2})));
        assert!(summary(&reply, "other").is_none());
        let device = &mut reply["return"][1]["inserted"];
        device["backing_file_depth"] = json!(1);
        assert!(summary(&reply, "os").is_none());
        reply["return"][1]["inserted"]["backing_file_depth"] = json!(0);
        reply["return"][1]["inserted"]["image"]["format-specific"] = json!({"data":{"data-file":"other"}});
        assert!(summary(&reply, "os").is_none());
    }
}
