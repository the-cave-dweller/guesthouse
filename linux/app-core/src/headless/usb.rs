//! `usb`: the USB devices plugged into this PC, and giving one to a running machine, by the calls the
//! app's USB Devices card makes. A device goes to QEMU open, as the app hands it, and comes back to this
//! PC when it is detached or the machine stops.

use super::args::UsbChange;
use crate::context::Context;
use crate::failure::{Failure, Result};
use crate::machine::Machine;
use crate::tasks::{State, status};
use crate::usb::{UsbDevice, attach_usb, attached_usb, detach_usb, usb_devices};
use std::collections::BTreeSet;
use std::io::Write;

pub(super) fn run(
    context: &Context,
    machine: &Machine,
    change: &UsbChange<'_>,
    out: &mut dyn Write,
) -> Result<()> {
    match *change {
        UsbChange::List { json } => list(context, machine, json, out),
        UsbChange::Attach { device, yes } => attach(context, machine, device, yes, out),
        UsbChange::Detach { device } => detach(context, machine, device, out),
    }
}

/// What a running machine has attached. One that is off has nothing, and isn't asked.
fn attached(context: &Context, machine: &Machine) -> Option<BTreeSet<String>> {
    (status(context, machine).state == State::Running).then(|| attached_usb(context, machine))
}

fn list(context: &Context, machine: &Machine, json: bool, out: &mut dyn Write) -> Result<()> {
    let devices = usb_devices(context);
    let inside = attached(context, machine);
    let has = |device: &UsbDevice| inside.as_ref().is_some_and(|ids| ids.contains(&device.qemu_id()));
    let unplugged = left_behind(&devices, inside.as_ref());
    if json {
        let mut items: Vec<serde_json::Value> = devices
            .iter()
            .map(|device| {
                serde_json::json!({
                    "id": device.qemu_id(),
                    "bus": device.bus,
                    "address": device.address,
                    "vendor": device.vendor,
                    "product": device.product,
                    "name": device.name,
                    "roles": device.roles,
                    "can_open": device.can_open(context),
                    "attached": has(device),
                    "plugged_in": true,
                })
            })
            .collect();
        items.extend(unplugged.iter().map(|device| {
            serde_json::json!({
                "id": device.qemu_id(),
                "bus": device.bus,
                "address": device.address,
                "attached": true,
                "plugged_in": false,
            })
        }));
        let text = guesthouse_basics::json_text::compact(&serde_json::Value::Array(items));
        return Ok(writeln!(out, "{text}")?);
    }
    let rows: Vec<[String; 3]> = devices
        .iter()
        .chain(&unplugged)
        .map(|device| {
            [device.qemu_id(), format!("{}:{}", device.vendor, device.product), device.name.clone()]
        })
        .collect();
    let width = |column: usize| rows.iter().map(|row| row[column].chars().count()).max().unwrap_or(0);
    // One space more than the widest of each, which sets the columns apart.
    let (ids, kinds) = (width(0) + 1, width(1) + 1);
    for (device, [id, kind, name]) in devices.iter().zip(&rows) {
        let mut notes = Vec::new();
        if has(device) {
            notes.push("attached".to_owned());
        }
        if !device.roles.is_empty() {
            notes.push(format!("this PC is using it: {}", device.roles.join(", ")));
        }
        if !device.can_open(context) {
            notes.push("this user cannot open it".to_owned());
        }
        let notes = if notes.is_empty() { String::new() } else { format!("  [{}]", notes.join("; ")) };
        writeln!(out, "{id:ids$} {kind:kinds$} {name}{notes}")?;
    }
    for device in &unplugged {
        let id = device.qemu_id();
        writeln!(
            out,
            "{id:ids$} attached, but no longer plugged in. usb {} detach {id} removes it.",
            machine.id
        )?;
    }
    if devices.is_empty() {
        writeln!(out, "Nothing is plugged in.")?;
    }
    if inside.is_none() {
        writeln!(
            out,
            "{} is not running. A device can only be attached to a running machine.",
            machine.name
        )?;
    }
    Ok(())
}

/// What QEMU still has attached that is no longer plugged in, as a device unplugged from this PC
/// while the machine had it leaves its `usb-host` behind. Only the id is known, as QEMU keeps it.
fn left_behind(devices: &[UsbDevice], inside: Option<&BTreeSet<String>>) -> Vec<UsbDevice> {
    let plugged: BTreeSet<String> = devices.iter().map(UsbDevice::qemu_id).collect();
    let ids = inside.into_iter().flatten().filter(|id| !plugged.contains(*id));
    ids.filter_map(|id| by_id(id)).collect()
}

/// A device by its QEMU id alone, `usb-BUS-ADDR`, with its id for its name, as `detach_usb` needs
/// only the id.
fn by_id(id: &str) -> Option<UsbDevice> {
    let (bus, address) = id.strip_prefix("usb-")?.split_once('-')?;
    let (bus, address) = (bus.parse().ok()?, address.parse().ok()?);
    let device = UsbDevice {
        bus,
        address,
        vendor: String::new(),
        product: String::new(),
        name: id.to_owned(),
        roles: Vec::new(),
    };
    (device.qemu_id() == id).then_some(device)
}

/// The device a person means: its id as `list` shows it, or its vendor and product ids when only one
/// device plugged in has them.
fn find_device(devices: &[UsbDevice], word: &str) -> Result<UsbDevice> {
    if let Some(found) = devices.iter().find(|device| device.qemu_id() == word) {
        return Ok(found.clone());
    }
    let lower = word.to_lowercase();
    let same: Vec<&UsbDevice> =
        devices.iter().filter(|device| format!("{}:{}", device.vendor, device.product) == lower).collect();
    match same[..] {
        [only] => Ok(only.clone()),
        [] => Err(Failure(format!("No USB device {word} is plugged in. usb list shows the ones that are."))),
        _ => {
            let each: Vec<String> =
                same.iter().map(|device| format!("{} ({})", device.qemu_id(), device.name)).collect();
            Err(Failure(format!("{word} could be any of {}. Use the id.", each.join(", "))))
        }
    }
}

/// The devices plugged in and the ones attached, for a machine that runs.
fn running_facts(context: &Context, machine: &Machine) -> Result<(Vec<UsbDevice>, BTreeSet<String>)> {
    let name = &machine.name;
    match status(context, machine).state {
        State::Running => Ok((usb_devices(context), attached_usb(context, machine))),
        State::Off => Err(Failure(format!(
            "{name} is not running. A device can only be attached to a running machine."
        ))),
        other => {
            Err(Failure(format!("{name} is {}, so wait for it to be running.", other.name().to_lowercase())))
        }
    }
}

/// A device this user can't open first needs a step as root, and one this PC is using goes only with
/// `--yes`, as the app asks before it attaches either.
fn attach(context: &Context, machine: &Machine, word: &str, yes: bool, out: &mut dyn Write) -> Result<()> {
    let (devices, inside) = running_facts(context, machine)?;
    let device = find_device(&devices, word)?;
    if inside.contains(&device.qemu_id()) {
        return Ok(writeln!(out, "{} is already attached to {}.", device.name, machine.name)?);
    }
    if !device.can_open(context) {
        return Err(Failure(format!("{}\n\n{}", device.cannot_open_text(), device.access_command())));
    }
    if !device.roles.is_empty() && !yes {
        let text =
            format!("Attach {}? {} Run it again with --yes to go on.", device.name, device.in_use_text());
        return Err(Failure(text));
    }
    attach_usb(context, machine, &device)?;
    Ok(writeln!(
        out,
        "Attached {} to {}. It is the machine's until it is detached or the machine stops.",
        device.name, machine.name
    )?)
}

/// An id the machine has attached is detached whether or not it is still plugged in, so what an
/// unplugged device left behind can go too.
fn detach(context: &Context, machine: &Machine, word: &str, out: &mut dyn Write) -> Result<()> {
    let (devices, inside) = running_facts(context, machine)?;
    let unplugged = inside.contains(word) && !devices.iter().any(|device| device.qemu_id() == word);
    if let Some(device) = by_id(word).filter(|_| unplugged) {
        detach_usb(context, machine, &device)?;
        return Ok(writeln!(out, "Detached {word}, which is no longer plugged in.")?);
    }
    let device = find_device(&devices, word)?;
    if !inside.contains(&device.qemu_id()) {
        return Ok(writeln!(out, "{} is not attached to {}.", device.name, machine.name)?);
    }
    detach_usb(context, machine, &device)?;
    Ok(writeln!(out, "Detached {}. It is this PC's again.", device.name)?)
}
