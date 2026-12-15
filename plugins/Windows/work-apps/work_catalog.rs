//! A standalone reader for the startup app picker. No base program calls it.
use guesthouse_app_core::app_windows::{Request, connect_side, is_on};
use guesthouse_app_core::context::Context;
use guesthouse_app_core::machine::load;
use guesthouse_app_core::slots;
use guesthouse_app_core::tasks::status;
use serde_json::json;
use std::sync::Arc;

fn main() -> Result<(), String> {
    let id = std::env::args().nth(1).ok_or("missing machine")?;
    if id.is_empty()
        || id.len() > 96
        || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    {
        return Err("invalid machine".into());
    }
    let context = Arc::new(Context::from_process().map_err(|e| e.0)?);
    let machine = load(&context, &id).map_err(|e| e.0)?;
    if !is_on(&context, &machine) {
        return Err("App Windows is disabled".into());
    }
    let slot = status(&context, &machine).slot.ok_or("machine is off")?;
    let mut link = connect_side(&context, &machine, Some(slots::number(slot))).map_err(|e| e.0)?;
    let result = link.wait_ready().map_err(|e| e.0).and_then(|()| {
        link.client
            .ask(Request::Apps { icons: false }, context.app_windows.timing.apps_request)
            .map_err(|e| e.to_string())
    });
    link.end_if_started();
    let answer = result?;
    if !answer.ok {
        return Err("guest could not list programs".into());
    }
    let apps = answer.apps.ok_or("incomplete app inventory")?;
    let mut result = Vec::new();
    for app in apps {
        if app.minor
            || app.id.is_empty()
            || app.name.is_empty()
            || app.id.len() > 2048
            || app.name.len() > 512
            || app.id.chars().chain(app.name.chars()).any(char::is_control)
        {
            continue;
        }
        result.push(json!({"id": app.id,"name": app.name}));
    }
    println!("{}", serde_json::Value::Array(result));
    Ok(())
}
