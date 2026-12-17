//! What the user is told before a plugin is added to a machine, a sentence each. It is honest about the
//! three things a capability list can't change: a program on this PC runs as the user, what Guesthouse
//! hands a plugin doesn't limit what the system lets that program do, and a service in the guest can
//! run as SYSTEM. Every word of the manifest in it was checked as plain text when it was read.

use crate::capability::Capability;
use crate::manifest::{Manifest, Run};

/// `a`, `a and b`, `a, b and c`.
pub fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Each sentence, in the order the user reads them.
pub fn sentences(manifest: &Manifest) -> Vec<String> {
    let mut said = Vec::new();
    match manifest.run() {
        Run::Program(program) => {
            said.push(format!(
                "Its program, {program}, runs on this PC as you, and can do anything you can."
            ));
        }
        Run::External => said.push(
            "It works with a program you run yourself, which runs as you and can do anything you can."
                .to_owned(),
        ),
        Run::Nothing => said.push("It has no program on this PC.".to_owned()),
    }
    if !manifest.components.is_empty() {
        let names = &manifest.components;
        let count = names.len();
        let listed = and_list(&names[..count.min(8)]);
        let more = if count > 8 { format!(" plus {} more", count - 8) } else { String::new() };
        let noun = if count == 1 { "component" } else { "components" };
        said.push(format!("The package includes {count} private {noun} ({listed}{more})."));
    }
    if manifest.run() != Run::Nothing {
        said.push(
            "What you allow here is what Guesthouse hands it. It doesn't limit what its program can do on \
             this PC."
                .to_owned(),
        );
    }
    if manifest.controls_macos_display() {
        said.push("At each full start, Guesthouse can use your chosen screen size for this Mac without changing its saved resolution.".into());
    }
    if manifest.nvidia_gpu_pv.is_some() {
        said.push("At the next full Windows start, Guesthouse can apply the NVIDIA GPU-PV settings you select for this machine. Native NVAPI can affect DLSS.".into());
    }
    if manifest.nvidia_gpu_pv == Some(2) && manifest.setting("report_board_ids").is_some() {
        said.push("If enabled, Windows applications can read the selected GPU's physical board vendor and model IDs.".into());
    }
    for rule in &manifest.requirements {
        let what = match rule.key {
            crate::HostRequirement::AppWindows => "App windows on",
            crate::HostRequirement::Share => "the shared folder connected",
            crate::HostRequirement::WritableShare => "the shared folder connected and writable",
        };
        let when = rule
            .when
            .as_deref()
            .and_then(|key| manifest.setting(key))
            .map(|row| format!(" with {} on", row.label))
            .unwrap_or_default();
        said.push(format!(
            "While enabled{when}, this plugin requires {what}. Guesthouse blocks conflicting changes."
        ));
    }
    for capability in manifest.capabilities() {
        let what = capability.what_it_may_do();
        match capability {
            Capability::GuestPort => {
                let ports: Vec<String> = manifest.guest_ports.iter().map(|port| port.described()).collect();
                said.push(format!("It {what}, over {}.", and_list(&ports)));
            }
            Capability::UsbDevices => {
                let devices: Vec<String> = manifest.usb_devices.iter().map(|usb| usb.described()).collect();
                said.push(format!("It {what}: {}.", and_list(&devices)));
            }
            Capability::GuestInstall => {
                said.push(format!("It {what}."));
                said.extend(payload_sentences(manifest));
            }
            _ => said.push(format!("It {what}.")),
        }
    }
    said
}

fn payload_sentences(manifest: &Manifest) -> Vec<String> {
    let Some(windows) = &manifest.guest.windows else { return Vec::new() };
    let mut said = Vec::new();
    // This is a review hint based on declared filenames, never a trust decision.
    let mut drivers = windows.sha256.keys().filter(|name| {
        name.rsplit_once('.')
            .is_some_and(|(_, ext)| ["sys", "inf", "cat"].iter().any(|kind| ext.eq_ignore_ascii_case(kind)))
    });
    if let Some(first) = drivers.next() {
        let others = drivers.count();
        let extra = match others {
            0 => String::new(),
            1 => " and one more file".to_owned(),
            n => format!(" and {n} more files"),
        };
        said.push(format!(
            "Possible Windows driver files include {first}{extra}. A driver can change the Windows kernel. \
             Check the publisher and signature before continuing. Guesthouse does not verify them."
        ));
    }
    if !windows.run_once.is_empty() {
        said.push(
            "Windows installers can make system-wide changes, including installing drivers. Removing the \
             plugin may leave those changes in place."
                .to_owned(),
        );
    }
    if let Some(service) = &windows.service {
        said.push(format!("{service} runs as a Windows service, as {}.", windows.account().shown()));
    }
    if let Some(session) = &windows.session {
        said.push(format!("{session} runs as whoever signs in to Windows."));
    }
    if !windows.firewall.is_empty() {
        said.push(format!("Windows' firewall lets this PC reach {}.", and_list(&windows.firewall)));
    }
    for once in &windows.run_once {
        said.push(format!("It runs {} once, as SYSTEM, when it installs.", once.described()));
        if once.may_restart {
            said.push(format!(
                "{} may ask for Windows to restart, which Guesthouse leaves to you.",
                once.program
            ));
        }
    }
    said
}
