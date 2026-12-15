//! Each plugin has a status row. Open its menu to see actions and settings.
//! Only one menu is open at a time. Confirmations stay on the card. A plugin
//! that is on but waits for a new yes, or that this Guesthouse can't run, has both, so it can always be
//! turned off. Under a plugin that is on comes a row for each of its settings: a switch, chips, or a
//! field with Set. What a plugin says of itself is its own text, shown as plain text.

use crate::actions::devices::Asked;
use crate::actions::devices::plugins::{PluginFact, PluginsState};
use guesthouse_app_core::machine::Machine;
use guesthouse_plugins_core::{Run, Scope, Setting, SettingKind, SettingValue, Source};
use guesthouse_ui::areas::devices::{
    ButtonVm, CardVm, ChoiceVm, DevicesAction, DevicesChoice, DevicesField, DevicesRow, DevicesSwitch,
    FieldVm, NoteVm, QuestionVm, SwitchVm,
};

const NOTE: &str = "Only install plugins you trust. Their programs run with your Linux account’s access.";
const ADD_NOTE: &str = "Choose a ZIP to install on this machine, or add an unpacked folder.";

fn button(label: &str, action: DevicesAction, enabled: bool, destructive: bool) -> ButtonVm<DevicesAction> {
    ButtonVm { label: label.to_owned(), action, enabled, destructive }
}

fn row(fact: &PluginFact, free: bool) -> NoteVm<DevicesAction> {
    let manifest = &fact.on.entry.manifest;
    let id = manifest.id.clone();
    let runs_here = fact.on.enabled && fact.on.waits.is_none() && fact.on.unfit.is_none();
    let subtitle = match &fact.run {
        Some(run) if runs_here => run.sentence(),
        _ => fact.on.sentence(),
    };
    let mut buttons = Vec::new();
    if !runs_here {
        buttons.push(button(
            "Turn On",
            DevicesAction::PluginOn(id.clone()),
            free && fact.on.unfit.is_none(),
            false,
        ));
    }
    if fact.on.enabled {
        buttons.push(button("Turn Off", DevicesAction::PluginOff(id.clone()), free, false));
    }
    if manifest.run() != Run::Nothing {
        buttons.push(button("Log", DevicesAction::PluginLog(id.clone()), true, false));
    }
    if fact.on.entry.source == Source::Yours {
        buttons.push(button("Remove", DevicesAction::RemovePlugin(id.clone()), free, true));
    }
    NoteVm {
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
        buttons,
    }
}

// The recommendation is for both desktops combined. A language or a size
// change must never alter the switch, the grant, or the machine's saved RAM.
fn memory_note(mib: u64, spanish: bool) -> String {
    let detected = match (mib, spanish) {
        (0, true) => "RAM del equipo desconocida".to_owned(),
        (0, false) => "Host RAM unknown".to_owned(),
        (_, true) => format!("Linux detecta {:.1} GiB", mib as f64 / 1024.0),
        (_, false) => format!("Linux detects {:.1} GiB", mib as f64 / 1024.0),
    };
    if spanish {
        format!(
            "Aviso · Para trabajo ligero se recomiendan al menos 16 GiB en el equipo. {detected}. Los juegos pueden necesitar más."
        )
    } else {
        format!(
            "Warning · At least 16 GiB of host RAM recommended for light work. {detected}. Games may need more."
        )
    }
}

fn spanish_ui() -> bool {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .is_some_and(|value| value.split(['_', '-', '.']).next() == Some("es"))
}

#[test]
fn memory_recommendation_is_about_the_host() {
    assert!(memory_note(8192, true).contains("8.0 GiB"));
    assert!(memory_note(16384, false).contains("16 GiB of host RAM"));
    assert!(!memory_note(0, false).contains("0.0 GiB"));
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
        Scope::Machine if memory => {
            memory_note(state.facts.as_ref().map_or(0, |f| f.host_ram_mib), spanish_ui())
        }
        Scope::Machine => "For this machine".to_owned(),
        Scope::App => "For every machine".to_owned(),
    };
    let value = fact.on.settings.get(&setting.key).unwrap_or(&setting.default);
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
            } else if spanish_ui() {
                "Se aplica al apagar e iniciar Windows. El tamaño manual queda guardado para cuando desactives la función. El crecimiento depende del controlador de Windows.".into()
            } else {
                "Takes effect after shutdown and startup. Your manual size is saved for when you turn it off. Growth depends on the Windows driver.".into()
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
        Asked::RemovePlugin { name, .. } => Some(QuestionVm {
            id: "plugin-remove".to_owned(),
            title: format!("Remove {name}?"),
            body: "It goes from every machine, and your copy of it is deleted.".to_owned(),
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
    // The host discovers plugins on demand. Keep the tab reachable on the
    // first visit, before the first read for this machine has finished.
    let Some(facts) = state.facts.as_ref().filter(|facts| facts.machine == machine.id) else {
        return Some(CardVm {
            title: "Plugins".to_owned(),
            note: "Looking for plugins…".to_owned(),
            rows: Vec::new(),
        });
    };
    let free = !state.changing && asked.is_none();
    let mut rows: Vec<DevicesRow> = Vec::new();
    rows.push(DevicesRow::Note(NoteVm {
        id: "plugin-add".to_owned(),
        title: "Add a Plugin".to_owned(),
        subtitle: ADD_NOTE.to_owned(),
        info: String::new(),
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
        let mut header = row(fact, free);
        let actions = std::mem::take(&mut header.buttons);
        header.buttons.push(button(
            if open { "Hide Options" } else { "Show Options" },
            DevicesAction::PluginMenu(id.clone()),
            true,
            false,
        ));
        rows.push(DevicesRow::Note(header));
        if open {
            rows.push(DevicesRow::Note(NoteVm {
                id: format!("plugin-actions/{id}"),
                title: "Actions".to_owned(),
                subtitle: String::new(),
                info: String::new(),
                block: None,
                buttons: actions,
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
    Some(CardVm { title: "Plugins".to_owned(), note: NOTE.to_owned(), rows })
}

#[cfg(test)]
mod tests {
    use super::*;
    use guesthouse_app_core::plugins::OnMachine;
    use guesthouse_plugins_core::{AskAgain, Entry, Manifest};

    fn buttons(enabled: bool, waits: Option<AskAgain>, unfit: Option<&str>) -> Vec<(String, bool)> {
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
        let row = row(&PluginFact { on, run: None, license: None }, true);
        row.buttons
            .into_iter()
            .filter(|button| button.label.starts_with("Turn"))
            .map(|button| (button.label, button.enabled))
            .collect()
    }

    #[test]
    fn a_plugin_that_is_on_can_always_be_turned_off() {
        let turn = |label: &str, enabled: bool| (label.to_owned(), enabled);
        assert_eq!(buttons(false, None, None), [turn("Turn On", true)]);
        assert_eq!(buttons(false, Some(AskAgain::NotAdded), None), [turn("Turn On", true)]);
        assert_eq!(buttons(true, None, None), [turn("Turn Off", true)]);
        assert_eq!(
            buttons(true, Some(AskAgain::Changed), None),
            [turn("Turn On", true), turn("Turn Off", true)],
            "one that waits for a new yes asks it, or goes off"
        );
        assert_eq!(
            buttons(true, None, Some("Watcher needs Guesthouse 9.0 or newer, and this is 0.20.1.")),
            [turn("Turn On", false), turn("Turn Off", true)],
            "one this Guesthouse can't run still goes off"
        );
    }
}
