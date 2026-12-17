//! Run the bundled settings editor as the signed-in user. No script, path or
//! arbitrary command is accepted from a launcher or the plugin socket.
use guesthouse_app_core::{
    context::Context,
    machine::{Kind, load},
    slots,
    tasks::status,
};

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let id = args.next().ok_or("missing machine")?;
    let operation = args.next().ok_or("missing operation")?;
    if args.next().is_some()
        || !matches!(operation.as_str(), "check" | "apply" | "restore")
        || id.is_empty()
        || id.len() > 96
        || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        || std::env::var("GUESTHOUSE_MACHINE").as_ref() != Ok(&id)
    {
        return Err("invalid request".into());
    }
    let context = Context::from_process().map_err(|e| e.0)?;
    let machine = load(&context, &id).map_err(|e| e.0)?;
    if machine.kind != Kind::Windows || machine.installing {
        return Err("requires an installed Windows GPU-PV guest".into());
    }
    let slot = status(&context, &machine).slot.ok_or("machine is off")?;
    // The agent only dispatches this literal script. File I/O and adapter
    // detection run in the interactive account, including on multi-user PCs.
    let body = include_str!("settings.ps1");
    let script = format!(
        r#"$ErrorActionPreference='Stop'
. (Join-Path $env:ProgramFiles 'Guesthouse\session.ps1')
$code=@'
{body}
Invoke-FrameSetting '{operation}'
'@
$r=Invoke-SessionCommand $code -Seconds 12
if ($r.Ran -and $r.Code -eq 0) {{ $r.Output }}"#
    );
    let reply = context.ask_guest(&machine, &script, 18, Some(slots::number(slot)));
    let line = reply.trim();
    if !line.starts_with("OK ") && !line.starts_with("WAIT ") {
        return Err("no settings reply".into());
    }
    println!("{line}");
    Ok(())
}
