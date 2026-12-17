//! Send fixed user-session operations through Guesthouse's authenticated link.
use guesthouse_app_core::context::Context;
use guesthouse_app_core::machine::load;
use guesthouse_app_core::slots;
use guesthouse_app_core::tasks::status;
use guesthouse_app_core::text::base64_encode;
use std::io::Read;

const WORKER: &str = include_str!("icons.ps1");
const BRIDGE: &str = include_str!("bridge.ps1");

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let id = args.next().ok_or("Missing machine")?;
    if id != std::env::var("GUESTHOUSE_MACHINE").unwrap_or_default()
        || id.is_empty()
        || id.len() > 96
        || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    {
        return Err("Invalid machine".into());
    }
    let op = args.next().ok_or("Missing mode")?;
    if !matches!(op.as_str(), "start" | "renew" | "restore") {
        return Err("Invalid mode".into());
    }
    let mut input = Vec::new();
    if op == "start" {
        std::io::stdin().take(2_000_001).read_to_end(&mut input).map_err(|e| e.to_string())?;
        if input.is_empty() || input.len() > 2_000_000 || WORKER.encode_utf16().count() > 11_500 {
            return Err("Invalid icon package".into());
        }
    }
    // The session broker accepts a single line up to 4 MiB. Its input
    // field and the agent request use separate Base64 encodings.
    let code = if op == "start" { base64_encode(WORKER.as_bytes()) } else { String::new() };
    let icons = base64_encode(&input);
    let script = format!("$op = '{op}'\n$worker = '{code}'\n$icons = '{icons}'\n{BRIDGE}");
    let context = Context::from_process().map_err(|e| e.0)?;
    let machine = load(&context, &id).map_err(|e| e.0)?;
    let slot = status(&context, &machine).slot.ok_or("Machine is off")?;
    let result = context.ask_guest(&machine, &script, 12, Some(slots::number(slot)));
    match result.trim() {
        "active" | "restored" | "absent" | "unchanged" => {
            println!("{}", result.trim());
            Ok(())
        }
        _ => Err("Unable to verify the Explorer icon session".into()),
    }
}
