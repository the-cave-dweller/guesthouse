//! Each plugin has a per-machine switch next to its options button. Only one
//! menu is open at a time. Confirmations stay visible when the menu folds.
//! The host renders descriptions and licenses as plain text.

use crate::actions::devices::Asked;
use crate::actions::devices::plugins::{PluginFact, PluginsState};
use guesthouse_app_core::machine::Machine;
use guesthouse_plugins_core::{Run, Scope, Setting, SettingKind, SettingValue, Source};
use guesthouse_ui::areas::devices::{
    ButtonVm, CardVm, ChoiceVm, DevicesAction, DevicesChoice, DevicesField, DevicesRow, DevicesSwitch,
    FieldVm, NoteVm, PluginVm, QuestionVm, SwitchVm,
};

const NOTE: &str = "Only install plugins you trust. Their programs run with your Linux account’s access.";
const ADD_NOTE: &str = "Install once on Linux. Turn on separately for each machine.";

fn button(label: &str, action: DevicesAction, enabled: bool, destructive: bool) -> ButtonVm<DevicesAction> {
    ButtonVm { label: label.to_owned(), action, enabled, destructive }
}

fn row(fact: &PluginFact, open: bool, free: bool) -> PluginVm {
    let manifest = &fact.on.entry.manifest;
    let id = manifest.id.clone();
    let runs_here = fact.on.enabled && fact.on.waits.is_none() && fact.on.unfit.is_none();
    let subtitle = match &fact.run {
        Some(run) if runs_here => run.sentence(),
        _ => fact.on.sentence(),
    };
    let header = NoteVm {
        id: format!("plugin-{id}"),
        title: format!("{} {}", manifest.name, manifest.version),
        subtitle,
        info: format!(
            "{} {}",
            manifest.description.as_deref().unwrap_or_default(),
            if fact.license.is_some() {
                "License and notices below."
            } else {
                "No plugin license file included."
            }
        )
        .trim()
        .to_owned(),
        block: fact.license.clone(),
        buttons: vec![button(
            if open { "Hide Options" } else { "Show Options" },
            DevicesAction::PluginMenu(id.clone()),
            true,
            false,
        )],
    };
    // The user's choice survives a stopped companion and a changed package.
    // Always allow switching off, even if this version cannot run here.
    let on = fact.on.enabled;
    PluginVm {
        header,
        on,
        can_edit: free && (on || fact.on.unfit.is_none()),
        action: if on { DevicesAction::PluginOff(id) } else { DevicesAction::PluginOn(id) },
    }
}

fn actions(fact: &PluginFact, free: bool) -> Vec<ButtonVm<DevicesAction>> {
    let manifest = &fact.on.entry.manifest;
    let id = &manifest.id;
    let mut buttons = Vec::new();
    // The switch will turn the plugin off. Let the user review a changed
    // package without first disabling it or losing their saved choice.
    if fact.on.enabled && fact.on.waits.is_some() && fact.on.unfit.is_none() {
        buttons.push(button("Review Access", DevicesAction::PluginOn(id.clone()), free, false));
    }
    if manifest.run() != Run::Nothing {
        buttons.push(button("Log", DevicesAction::PluginLog(id.clone()), true, false));
    }
    buttons.push(button(restore_label(), DevicesAction::RestorePluginSettings(id.clone()), free, true));
    if fact.on.entry.source == Source::Yours {
        buttons.push(button("Remove", DevicesAction::RemovePlugin(id.clone()), free, true));
    }
    buttons
}

// Size the recommendation for the physical host, including Linux and the GPU.
// A missing inventory must never look like a machine with zero RAM.
fn memory_note(mib: u64) -> String {
    let detected = match mib {
        0 => "Host RAM unknown".to_owned(),
        _ => format!("Linux detects {:.1} GiB", mib as f64 / 1024.0),
    };
    format!(
        "Warning · We recommend at least 16 GiB of host RAM for light work. {detected}. Games may need more."
    )
}

#[test]
fn memory_recommendation_is_about_the_host() {
    assert!(memory_note(8192).contains("Linux detects 8.0 GiB"));
    assert!(memory_note(16384).contains("16 GiB of host RAM"));
    assert!(memory_note(0).contains("Host RAM unknown"));
}

/// The row of a plugin's setting, the card's `n`th, with its value on this machine, or what is typed in
/// its field.
fn setting_row(
    machine: &Machine,
    fact: &PluginFact,
    setting: &Setting,
    n: u16,
    state: &PluginsState,
    free: bool,
) -> DevicesRow {
    let title = setting.label.clone();
    let memory = setting.key == "dynamic_memory"
        && setting.kind == SettingKind::Toggle
        && fact.on.entry.manifest.capabilities().contains(&guesthouse_plugins_core::Capability::AdjustMemory);
    let subtitle = match setting.scope {
        Scope::Machine if memory => memory_note(state.facts.as_ref().map_or(0, |f| f.host_ram_mib)),
        Scope::Machine => "For this machine".to_owned(),
        Scope::App => "For every machine".to_owned(),
    };
    let value = fact.on.settings.get(&setting.key).unwrap_or(&setting.default);
    if fact.on.entry.manifest.nvidia_gpu_pv.is_some()
        && setting.key == guesthouse_plugins_core::NVIDIA_ADAPTER
        && let SettingValue::Text(address) = value
        && let Some(facts) = &state.facts
    {
        let saved = guesthouse_plugins_core::SAVED_ADAPTER;
        let cards = &facts.nvidia_adapters;
        let mut labels = vec![saved.to_owned()];
        labels.extend(cards.iter().map(|card| card.label.clone()));
        let chosen = cards.iter().position(|card| card.address == *address).map(|index| index + 1);
        let subtitle = if address != saved && chosen.is_none() {
            labels.push("Unavailable".into());
            "GPU unavailable. Choose a GPU or Machine setting before starting.".into()
        } else if cards.is_empty() {
            "Requires an installed Windows image with NVIDIA GPU-PV.".into()
        } else {
            "Applies after shutdown and startup. Your hardware settings stay saved.".into()
        };
        return DevicesRow::Choice(ChoiceVm {
            key: DevicesChoice::PluginSetting(n),
            title,
            subtitle,
            info: "Select Machine setting to restore the saved GPU on the next full start.".into(),
            chosen: chosen.unwrap_or_else(|| if address == saved { 0 } else { labels.len() - 1 }),
            labels,
            can_edit: free && (!cards.is_empty() || address != saved),
        });
    }
    match (setting.kind, value) {
        (SettingKind::Button, _) => {
            let ready = fact.run.as_ref().is_some_and(|run| run.connected)
                && fact.on.waits.is_none()
                && fact.on.unfit.is_none();
            DevicesRow::Note(NoteVm {
                id: format!("plugin-button-{}-{n}", fact.on.entry.manifest.id),
                title,
                subtitle: if ready { subtitle } else { "Available while the plugin is connected".to_owned() },
                info: String::new(),
                block: None,
                buttons: vec![button(
                    "Open",
                    DevicesAction::Toggle(DevicesSwitch::PluginSetting(n)),
                    free && ready,
                    false,
                )],
            })
        }
        (SettingKind::Toggle | SettingKind::Usb, value) => DevicesRow::Switch(SwitchVm {
            key: DevicesSwitch::PluginSetting(n),
            title,
            subtitle,
            info: if !memory {
                String::new()
            } else {
                "Shut down Windows and start it again to apply this change. Turning it off restores your manual RAM setting at the next start. Growth depends on the Windows driver.".into()
            },
            on: *value == SettingValue::Toggle(true),
            can_edit: free,
        }),
        (SettingKind::Choice, value) => DevicesRow::Choice(ChoiceVm {
            key: DevicesChoice::PluginSetting(n),
            title,
            subtitle,
            info: String::new(),
            labels: setting.choices.clone(),
            chosen: setting
                .choices
                .iter()
                .position(|choice| SettingValue::Text(choice.clone()) == *value)
                .unwrap_or(0),
            can_edit: free,
        }),
        (SettingKind::Number | SettingKind::Text, value) => {
            let field = DevicesField::PluginSetting(n);
            let typed = state.typed.as_ref().filter(|typed| {
                typed.machine == machine.id
                    && typed.plugin == fact.on.entry.manifest.id
                    && typed.key == setting.key
            });
            let saved = match value {
                SettingValue::Number(number) => number.to_string(),
                SettingValue::Text(text) => guesthouse_basics::text::shown(text, false),
                SettingValue::Toggle(_) => String::new(),
            };
            DevicesRow::Field(FieldVm {
                field,
                title,
                subtitle,
                info: String::new(),
                value: typed.map_or(saved, |typed| typed.text.clone()),
                placeholder: String::new(),
                button: button("Set", DevicesAction::Take(field), free, false),
                error: None,
            })
        }
    }
}

fn spanish() -> bool {
    ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|key| std::env::var(key).ok())
        .find(|value| !value.is_empty())
        .is_some_and(|locale| locale.split([':', '_', '.', '-']).next() == Some("es"))
}

fn restore_label() -> &'static str {
    if spanish() { "Restaurar configuración original" } else { "Restore Original Settings" }
}

fn question(machine: &Machine, asked: &Asked) -> Option<QuestionVm> {
    match asked {
        Asked::InstallZip { name, sentences, .. } => Some(QuestionVm {
            id: "plugin-zip-consent".to_owned(),
            title: format!("Install {name} for {}?", machine.name),
            body: sentences.join("\n"),
            block: None,
            confirm: Some(("Install and Turn On".to_owned(), false)),
        }),
        Asked::PluginConsent { name, sentences, .. } => Some(QuestionVm {
            id: "plugin-consent".to_owned(),
            title: format!("Turn On {name} for {}?", machine.name),
            body: sentences.join("\n"),
            block: None,
            confirm: Some(("Turn On".to_owned(), false)),
        }),
        Asked::RestorePluginSettings { name, .. } => Some(QuestionVm {
            id: "plugin-restore-settings".to_owned(),
            title: format!("{} · {name}", restore_label()),
            body: if spanish() {
                format!(
                    "Se restablecerán las preferencias de {name} en {} y los ajustes compartidos por todas las máquinas. Se conservan los archivos personales y los permisos. Los cambios dentro del invitado se aplicarán cuando se conecte el plugin.",
                    machine.name
                )
            } else {
                format!(
                    "Reset {name} for {} and reset its settings shared across machines. Personal files and permissions stay in place. Changes inside the guest apply when the plugin connects.",
                    machine.name
                )
            },
            block: None,
            confirm: Some((restore_label().to_owned(), true)),
        }),
        Asked::RemovePlugin { name, .. } => Some(QuestionVm {
            id: "plugin-remove".to_owned(),
            title: format!("Remove {name}?"),
            body: "This removes the plugin from every machine. Your preferences are kept for reinstallation."
                .to_owned(),
            block: None,
            confirm: Some(("Remove".to_owned(), true)),
        }),
        _ => None,
    }
}

/// The card, once what is on the shelf has been read for this machine.
pub fn card(
    machine: &Machine,
    state: &PluginsState,
    asked: Option<&Asked>,
    usb: Option<&CardVm<DevicesRow>>,
) -> Option<CardVm<DevicesRow>> {
    let system = guesthouse_app_core::plugins::guest_system(machine).label();
    // The host discovers plugins on demand. Keep the tab reachable on the
    // first visit, before the first read for this machine has finished.
    let Some(facts) = state.facts.as_ref().filter(|facts| facts.machine == machine.id) else {
        return Some(CardVm {
            title: "Plugins".to_owned(),
            note: format!("Looking for {system} plugins…"),
            rows: Vec::new(),
        });
    };
    let free = !state.changing && asked.is_none();
    let mut rows: Vec<DevicesRow> = Vec::new();
    rows.push(DevicesRow::Note(NoteVm {
        id: "plugin-add".to_owned(),
        title: format!("Add a Plugin · {system}"),
        subtitle: ADD_NOTE.to_owned(),
        info: "Choose a ZIP to review and turn on here. A folder adds a package to the shared library. Switch machines to see plugins for another system.".to_owned(),
        block: None,
        buttons: vec![
            button("Choose ZIP", DevicesAction::AddPluginZip, free, false),
            button("Choose Folder", DevicesAction::AddPlugin, free, false),
        ],
    }));
    if let Some(Asked::InstallZip { license, .. }) = asked {
        rows.push(DevicesRow::Note(NoteVm {
            id: "plugin-zip-license".to_owned(),
            title: "Plugin license".to_owned(),
            subtitle: if license.is_some() {
                "Open the info button to read the package terms."
            } else {
                "No plugin license file included."
            }
            .to_owned(),
            info: if license.is_some() {
                "License and notices from this ZIP.".to_owned()
            } else {
                String::new()
            },
            block: license.clone(),
            buttons: Vec::new(),
        }));
    }
    rows.extend(asked.and_then(|asked| question(machine, asked)).map(DevicesRow::Question));
    // One live host picker even when several plugins offer it. No USB names or
    // actions are sent over the plugin link.
    let mut picker = usb;
    let confirmation = usb.and_then(|card| {
        card.rows.iter().find_map(|r| match r {
            DevicesRow::Question(q) => Some(q.clone()),
            _ => None,
        })
    });
    let mut n: u16 = 0;
    // In the order of `setting_rows`, which finds a row again by its index.
    for fact in &facts.plugins {
        let id = &fact.on.entry.manifest.id;
        let open = state.is_open(&machine.id, id);
        rows.push(DevicesRow::Plugin(row(fact, open, free)));
        let buttons = if open { actions(fact, free) } else { Vec::new() };
        if !buttons.is_empty() {
            rows.push(DevicesRow::Note(NoteVm {
                id: format!("plugin-actions/{id}"),
                title: "Actions".to_owned(),
                subtitle: String::new(),
                info: String::new(),
                block: None,
                buttons,
            }));
        }
        for setting in fact.on.entry.manifest.settings.iter().filter(|_| fact.on.enabled) {
            // Hidden rows still occupy their original action and text-field IDs.
            let index = n;
            n += 1;
            if !open {
                continue;
            }
            rows.push(setting_row(machine, fact, setting, index, state, free));
            if crate::actions::devices::plugins::usb_expanded(fact, setting)
                && let Some(card) = picker.take()
            {
                rows.push(DevicesRow::Note(NoteVm {
                    id: "plugin-usb-controls".to_owned(),
                    title: card.title.clone(),
                    subtitle: card.note.clone(),
                    info:
                        "These controls belong to Guesthouse. The plugin cannot attach a device through them."
                            .to_owned(),
                    block: None,
                    buttons: vec![button("Refresh", DevicesAction::LookAtUsb, free, false)],
                }));
                for row in &card.rows {
                    if let DevicesRow::Note(note) = row {
                        let mut device = note.clone();
                        device.id.insert_str(0, "plugin-");
                        for button in &mut device.buttons {
                            button.enabled &= free;
                        }
                        rows.push(DevicesRow::Note(device));
                    }
                }
            }
        }
    }
    for (n, problem) in facts.problems.iter().enumerate() {
        let shown = guesthouse_basics::text::shown(problem, false);
        rows.push(DevicesRow::Note(NoteVm {
            id: format!("plugin-problem-{n}"),
            title: "Not a plugin".to_owned(),
            subtitle: shown,
            info: String::new(),
            block: None,
            buttons: Vec::new(),
        }));
    }
    rows.extend(confirmation.map(DevicesRow::Question));
    let summary = match facts.plugins.len() {
        0 => format!("No plugins for {system} yet."),
        1 => format!("1 plugin for {system}."),
        count => format!("{count} plugins for {system}."),
    };
    Some(CardVm { title: "Plugins".to_owned(), note: format!("{summary} {NOTE}"), rows })
}

#[cfg(test)]
mod tests {
    use super::*;
    use guesthouse_app_core::plugins::OnMachine;
    use guesthouse_plugins_core::{AskAgain, Entry, Manifest};

    fn plugin(enabled: bool, waits: Option<AskAgain>, unfit: Option<&str>) -> PluginFact {
        let text = "api = 1\nid = \"watcher\"\nname = \"Watcher\"\nversion = \"1.0.0\"\nrun = \"external\"\n";
        let manifest = Manifest::parse(text).unwrap();
        let entry = Entry { source: Source::App, folder: "/p/watcher".into(), manifest };
        let on = OnMachine {
            entry,
            enabled,
            waits,
            unfit: unfit.map(str::to_owned),
            folder_sha256: Some("0".repeat(64)),
            settings: Default::default(),
        };
        PluginFact { on, run: None, license: None }
    }

    #[test]
    fn the_switch_uses_the_saved_choice_even_when_the_plugin_cannot_run() {
        for on in [false, true] {
            for free in [false, true] {
                for unfit in [None, Some("Requires a newer version")] {
                    let fact = plugin(on, None, unfit);
                    let vm = row(&fact, false, free);
                    assert_eq!(vm.on, on);
                    assert_eq!(vm.can_edit, free && (on || unfit.is_none()));
                    let id = "watcher".to_owned();
                    let action = if on { DevicesAction::PluginOff(id) } else { DevicesAction::PluginOn(id) };
                    assert_eq!(vm.action, action);
                    assert!(vm.header.buttons[0].enabled, "options stay accessible");
                }
            }
        }
    }

    #[test]
    fn a_changed_plugin_can_be_reviewed_or_switched_off() {
        let changed = plugin(true, Some(AskAgain::Changed), None);
        let vm = row(&changed, true, true);
        assert!(vm.on && vm.can_edit);
        assert_eq!(vm.action, DevicesAction::PluginOff("watcher".into()));
        let review = &actions(&changed, true)[0];
        assert_eq!(review.label, "Review Access");
        assert_eq!(review.action, DevicesAction::PluginOn("watcher".into()));
        assert!(!actions(&changed, false)[0].enabled);
        assert_eq!(actions(&plugin(false, Some(AskAgain::NotAdded), None), true)[0].label, "Log");
    }
}
