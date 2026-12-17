//! The Plugins card: the plugins on this PC and how each stands on the machine shown, read on a job's
//! thread while the card's tab shows, and adding, turning on and off, removing and opening a plugin's
//! log, by the calls `guesthouse-vm plugins` makes. Turning one on asks first, in the card, with what it
//! may do, unless the machine has agreed to it as it is. A running machine starts or ends it by itself.
//! A plugin that is on has a row for each of its settings, found again by its index among the card's
//! setting rows, which a running machine's plugin is told at once.

use super::{Asked, DevicesMsg};
use crate::actions::PathFor;
use crate::app::{App, Message};
use crate::shell;
use guesthouse_app_core::machine::Machine;
use guesthouse_app_core::plugins::{
    self, Enabling, OnMachine, PluginRun, disable, enable, install, listing_for, log_file, on_machine,
    read_state, set_setting,
};
use guesthouse_app_core::processes::running_machine;
use guesthouse_app_core::slots;
use guesthouse_plugins_core::archive::{self, Package};
use guesthouse_plugins_core::{Setting, SettingKind, SettingValue, sentences};
use guesthouse_ui::PathKind;
use guesthouse_ui::areas::placement::{CardId, shows_any, tab_of};
use std::path::PathBuf;

/// How many ticks what was read is kept before it is read again while the card shows, as how a
/// plugin runs changes by itself.
const READ_AGAIN_TICKS: u32 = 3;

/// One plugin as it stands on a machine, and how it runs while the machine does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginFact {
    pub on: OnMachine,
    pub run: Option<PluginRun>,
    pub license: Option<std::sync::Arc<str>>,
}

/// What was read, for one machine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PluginFacts {
    /// Values and labels travel together. Never map a click by enumerating the hardware again.
    pub nvidia_adapters: Vec<guesthouse_app_core::card_choice::CardChoice>,
    /// Host RAM, independent of the machine's saved size. Read off the UI thread.
    pub host_ram_mib: u64,
    pub machine: String,
    pub plugins: Vec<PluginFact>,
    /// Folders on the shelf that aren't plugins, each with why.
    pub problems: Vec<String>,
}

/// What the card keeps between messages.
#[derive(Debug, Default)]
pub struct PluginsState {
    pub facts: Option<PluginFacts>,
    requirements: Requirements,
    /// The open menu belongs to the selected machine, even across polling.
    menu: Option<(String, String)>,
    reading: bool,
    asked_for: Option<String>,
    ticks: u32,
    /// A change is under way, so the card's buttons wait.
    pub changing: bool,
    pub(super) package: Option<Box<Package>>,
    /// What is typed in a setting's field until it is taken, by the machine, the plugin and the key.
    pub typed: Option<Typed>,
}

/// Only the controls a plugin can constrain need this query. Keep the last
/// answer during polling, but never use another machine's answer.
#[derive(Debug, Default)]
struct Requirements {
    shown: Option<(String, plugins::RequiredSettings)>,
    reading: bool,
    invalidated: bool,
    ticks: u32,
}

impl PluginsState {
    pub fn lock_reason(&self, machine: &Machine, key: &str) -> Option<String> {
        let state = &self.requirements;
        if let Some((_, required)) = state.shown.as_ref().filter(|(id, _)| id == &machine.id) {
            let names = required.required_by(key)?;
            return Some(format!(
                "Required by {names}. Turn off the feature or plugin in Plugins to change this."
            ));
        }
        state.reading.then(|| "Checking plugin requirements…".to_owned())
    }

    pub fn is_open(&self, machine: &str, plugin: &str) -> bool {
        self.menu.as_ref().is_some_and(|(m, p)| m == machine && p == plugin)
    }
}

/// Keep at most one settings panel open. Include the machine in the key:
/// switching machines must not expose another machine's settings or USB list.
pub fn toggle_menu(app: &mut App, machine: &Machine, plugin: String) {
    let Some(item) = fact(app, machine, &plugin) else { return };
    let show_usb = item.on.entry.manifest.settings.iter().any(|s| usb_expanded(item, s));
    let state = &mut app.areas.devices.plugins;
    if state.is_open(&machine.id, &plugin) {
        state.menu = None;
    } else {
        state.menu = Some((machine.id.clone(), plugin));
        if show_usb && app.areas.devices.question.is_none() {
            super::usb::read(app);
        }
    }
}

/// Text typed in a plugin setting's field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typed {
    pub machine: String,
    pub plugin: String,
    pub key: String,
    pub text: String,
}

/// Stable indices include the settings of collapsed plugins.
pub fn setting_rows(facts: &PluginFacts) -> impl Iterator<Item = (&PluginFact, &Setting)> {
    facts
        .plugins
        .iter()
        .filter(|fact| fact.on.enabled)
        .flat_map(|fact| fact.on.entry.manifest.settings.iter().map(move |setting| (fact, setting)))
}

/// Reads them for a machine: the shelf, the machine's file, and the plugins' program's note while it runs.
pub fn read_facts(context: &guesthouse_app_core::context::Context, machine: &Machine) -> PluginFacts {
    let listing = listing_for(context, machine);
    let notes = running_machine(context, machine)
        .map(|(number, _)| Some(slots::number(number)))
        .filter(|slot| plugins::pid(context, *slot).is_some())
        .map(|slot| context.notes_folder(slot));
    let state = notes.map(|notes| read_state(&notes)).unwrap_or_default();
    let plugins = on_machine(context, machine, &listing)
        .into_iter()
        .map(|on| {
            let run = state.plugins.get(&on.entry.manifest.id).cloned();
            let license = license_text(&on.entry.folder);
            PluginFact { on, run, license }
        })
        .collect();
    let host_ram_mib = guesthouse_app_core::host::total_ram(context) >> 20;
    let nvidia_adapters = if listing.entries.iter().any(|entry| entry.manifest.nvidia_gpu_pv.is_some()) {
        plugins::nvidia_adapters(context, machine)
    } else {
        Vec::new()
    };
    PluginFacts {
        machine: machine.id.clone(),
        plugins,
        problems: listing.problems,
        host_ram_mib,
        nvidia_adapters,
    }
}

fn check_requirements(app: &mut App) {
    if !app.window.open || !shows_any(app.tab, &[CardId::Apps, CardId::Sharing]) {
        app.areas.devices.plugins.requirements.shown = None;
        return;
    }
    let Some(machine) = app.current().map(|entry| entry.machine.clone()) else { return };
    let state = &mut app.areas.devices.plugins.requirements;
    state.ticks += 1;
    let current = state.shown.as_ref().is_some_and(|(id, _)| id == &machine.id);
    if state.reading || (current && state.ticks < READ_AGAIN_TICKS) {
        return;
    }
    state.reading = true;
    state.invalidated = false;
    state.ticks = 0;
    app.jobs.spawn(format!("plugin requirements {}", machine.id), move |context| {
        let required = plugins::requirements(context, &machine);
        Message::Devices(DevicesMsg::Requirements(machine.id, required))
    });
}

pub fn took_requirements(app: &mut App, id: String, required: plugins::RequiredSettings) {
    let current = app.current().is_some_and(|entry| entry.machine.id == id);
    let state = &mut app.areas.devices.plugins.requirements;
    state.reading = false;
    if state.invalidated || !current {
        check_requirements(app);
    } else {
        state.shown = Some((id, required));
    }
}

/// Each second, on the card's tab: read again when the machine is another, or what was read is old.
pub fn tick(app: &mut App) {
    check_requirements(app);
    if tab_of(CardId::Plugins) != Some(app.tab) || !app.window.open {
        app.areas.devices.plugins.asked_for = None;
        return;
    }
    let Some(id) = app.current().map(|entry| entry.machine.id.clone()) else { return };
    let state = &mut app.areas.devices.plugins;
    state.ticks += 1;
    if state.asked_for.as_ref() != Some(&id) || state.ticks >= READ_AGAIN_TICKS {
        let expanded = state.facts.as_ref().filter(|facts| facts.machine == id).is_some_and(|facts| {
            setting_rows(facts).any(|(fact, setting)| {
                state.is_open(&id, &fact.on.entry.manifest.id) && usb_expanded(fact, setting)
            })
        });
        if expanded && app.areas.devices.question.is_none() {
            super::usb::read(app);
        }
        read(app);
    }
}

/// Reads them for the machine shown.
pub fn read(app: &mut App) {
    let Some(machine) = app.current().map(|entry| entry.machine.clone()) else { return };
    let state = &mut app.areas.devices.plugins;
    if state.reading {
        return;
    }
    state.asked_for = Some(machine.id.clone());
    state.ticks = 0;
    state.reading = true;
    app.jobs.spawn(format!("plugins {}", machine.id), move |context| {
        Message::Devices(DevicesMsg::Plugins(Box::new(read_facts(context, &machine))))
    });
}

pub fn took(app: &mut App, facts: PluginFacts) {
    app.areas.devices.plugins.reading = false;
    // A slow folder hash can finish after the user has switched machines.
    // Read the current system immediately instead of caching the previous one.
    if app.current().is_some_and(|entry| entry.machine.id != facts.machine) {
        if tab_of(CardId::Plugins) == Some(app.tab) {
            read(app);
        }
        return;
    }
    let state = &mut app.areas.devices.plugins;
    if state.menu.as_ref().is_some_and(|(machine, plugin)| {
        machine == &facts.machine && !facts.plugins.iter().any(|f| &f.on.entry.manifest.id == plugin)
    }) {
        state.menu = None;
    }
    state.facts = Some(facts);
}

/// A change finished: what it said, or why it didn't happen, and the card is read again.
pub fn changed(app: &mut App, done: Result<String, String>) {
    app.areas.devices.plugins.changing = false;
    if done.is_ok() {
        let state = &mut app.areas.devices.plugins.requirements;
        state.shown = None;
        state.invalidated = true;
        check_requirements(app);
    }
    match done {
        Ok(said) if !said.is_empty() => app.toast(said),
        Ok(_) => {}
        Err(problem) => app.problem(problem),
    }
    read(app);
}

fn fact<'a>(app: &'a App, machine: &Machine, id: &str) -> Option<&'a PluginFact> {
    let facts = app.areas.devices.plugins.facts.as_ref().filter(|facts| facts.machine == machine.id)?;
    facts.plugins.iter().find(|fact| fact.on.entry.manifest.id == id)
}

/// Read only bounded, regular files at the package root. Never follow a link or interpret markup.
fn license_text(folder: &std::path::Path) -> Option<std::sync::Arc<str>> {
    use rustix::fs::{Mode, OFlags, open};
    use std::io::Read;

    const LIMIT: u64 = 64 * 1024;
    let mut notices = Vec::new();
    let mut licensed = false;
    for name in ["LICENSE", "LICENSE.txt", "COPYING", "NOTICE", "NOTICE.txt"] {
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
        let Ok(fd) = open(folder.join(name), flags, Mode::empty()) else { continue };
        let file = std::fs::File::from(fd);
        if !file.metadata().is_ok_and(|m| m.is_file()) {
            continue;
        }
        let mut bytes = Vec::new();
        let text = match file.take(LIMIT + 1).read_to_end(&mut bytes) {
            Ok(n) if n > 0 && n as u64 <= LIMIT => {
                let lines = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
                guesthouse_basics::text::shown(&lines, true)
            }
            _ => format!("Open {name} in the package to read the original text."),
        };
        licensed |= !name.starts_with("NOTICE");
        notices.push(format!("{name}\n{text}"));
    }
    if notices.is_empty() {
        return None;
    }
    if !licensed {
        notices.insert(0, "No plugin license file included.".to_owned());
    }
    Some(notices.join("\n\n").into())
}

#[test]
fn plugin_licenses_are_bounded_plain_text_and_ignore_links() {
    let scratch = guesthouse_app_core::testing::Scratch::new();
    let other = scratch.write("other", "Do not display");
    std::os::unix::fs::symlink(other, scratch.path("LICENSE")).unwrap();
    assert!(license_text(scratch.root()).is_none());
    scratch.write("NOTICE.txt", "First\r\nSecond");
    let notice = license_text(scratch.root()).unwrap();
    assert_eq!(&*notice, "No plugin license file included.\n\nNOTICE.txt\nFirst\nSecond");
    scratch.write("COPYING", vec![b'x'; 65537]);
    let text = license_text(scratch.root()).unwrap();
    assert!(text.contains("Open COPYING") && text.contains("First\nSecond"));
    assert!(!text.contains("xxx"));
}

/// Show the terms from the same snapshot as the row. Leave any pending consent untouched.
pub fn show_license(app: &mut App, machine: &Machine, plugin: Option<&str>) {
    use crate::actions::dialogs::{Open, show};
    use guesthouse_ui::areas::dialogs::PluginLicenseVm;

    let (name, text) = if let Some(id) = plugin {
        let Some(fact) = fact(app, machine, id) else { return };
        let manifest = &fact.on.entry.manifest;
        (format!("{} {}", manifest.name, manifest.version), &fact.license)
    } else {
        let Some((id, Asked::InstallZip { name, license, .. })) = &app.areas.devices.question else {
            return;
        };
        if id != &machine.id {
            return;
        }
        (name.clone(), license)
    };
    if let Some(text) = text {
        show(app, Open::PluginLicense(PluginLicenseVm { name, text: text.clone() }));
    }
}

pub fn choose_zip(app: &mut App, machine: &Machine) {
    let kind = PathKind::Open { folders: false, multiple: false, accept: Some("Review".to_owned()) };
    app.choose_paths_as(
        kind,
        "Choose a Plugin ZIP",
        None,
        PathFor::Devices(super::PathFor::AddPluginZip(machine.id.clone())),
    );
}

pub fn open_zip(app: &mut App, id: String, path: PathBuf) {
    if app.areas.devices.plugins.changing || app.areas.devices.question.is_some() {
        return;
    }
    app.areas.devices.plugins.changing = true;
    app.jobs.spawn("review plugin ZIP".to_owned(), move |_| {
        let result = archive::open(&path)
            .and_then(|package| {
                package.manifest.fits_guesthouse(env!("CARGO_PKG_VERSION"))?;
                Ok(Box::new(package))
            })
            .map_err(|e| e.0);
        Message::Devices(DevicesMsg::PluginZip(id, result))
    });
}

pub fn review_zip(app: &mut App, id: String, result: Result<Box<Package>, String>) {
    app.areas.devices.plugins.changing = false;
    let package = match result {
        Err(problem) => {
            app.problem(problem);
            return;
        }
        Ok(p) => p,
    };
    let Some(machine) = app.current().map(|entry| &entry.machine) else { return };
    if machine.id != id || app.areas.devices.question.is_some() {
        return;
    }
    let manifest = &package.manifest;
    if let Err(problem) = guesthouse_app_core::plugins::check_plugin_target(manifest, machine) {
        app.problem(problem.0);
        return;
    }
    let mut lines = sentences(manifest);
    let update = fact(app, machine, &manifest.id).map(|fact| &fact.on.entry.manifest);
    let message = if let Some(previous) = update {
        format!(
            "Update {} {} → {} {} ({}). Compatible settings stay with this plugin ID.",
            previous.name, previous.version, manifest.name, manifest.version, manifest.id
        )
    } else {
        format!("Plugin ID: {}. Installing replaces any user copy with this ID on this PC.", manifest.id)
    };
    lines.insert(0, message);
    if manifest.guest.windows.is_some() {
        lines.push("Guesthouse will install the Windows component automatically at the next machine start. Check Windows for any additional prompts.".to_owned());
    }
    if !manifest.guest_ports.is_empty() || manifest.capabilities.iter().any(|c| c == "watch-screen") {
        lines.push("Guest ports and the screen mirror take effect at the next machine start.".to_owned());
    }
    let license = license_text(package.folder());
    let question = Asked::InstallZip {
        license,
        name: format!("{} {}", manifest.name, manifest.version),
        sentences: lines,
        sha256: package.sha256.clone(),
    };
    app.areas.devices.plugins.package = Some(package);
    app.areas.devices.question = Some((id, question));
}

pub fn install_zip(app: &mut App, machine: &Machine, agreed: &str) {
    let Some(package) = app.areas.devices.plugins.package.take() else { return };
    if package.sha256 != agreed {
        return;
    }
    let machine = machine.clone();
    run(app, "install plugin ZIP", move |context| {
        if guesthouse_plugins_core::folder_sha256(package.folder()).map_err(|e| e.0)? != package.sha256 {
            return Err("The package changed. Choose the ZIP again.".to_owned());
        }
        plugins::check_plugin_target(&package.manifest, &machine).map_err(|e| e.0)?;
        let entry = install(context, package.folder()).map_err(|e| e.0)?;
        let id = &entry.manifest.id;
        match enable(context, &machine, id, Some(&package.sha256)).map_err(|e| e.0)? {
            Enabling::Done => {
                let name = &entry.manifest.name;
                if entry.manifest.guest.windows.is_some() {
                    Ok(format!("{name} is on. Windows installation is pending the next machine start."))
                } else {
                    Ok(format!("{name} is on for {}.", machine.name))
                }
            }
            Enabling::Asks { .. } => {
                Err("The installed plugin changed. Review it before turning it on.".to_owned())
            }
        }
    });
}

/// Add a Plugin: the plugin's folder, the one with its `plugin.toml`.
pub fn choose_folder(app: &mut App) {
    let kind = PathKind::Open { folders: true, multiple: false, accept: Some("Add".to_owned()) };
    app.choose_paths_as(kind, "Add a Plugin", None, PathFor::Devices(super::PathFor::AddPlugin));
}

pub fn add(app: &mut App, folder: PathBuf) {
    run(app, "add plugin", move |context| {
        let entry = install(context, &folder).map_err(|failure| failure.0)?;
        let m = &entry.manifest;
        let system = m.guest_system().label();
        Ok(format!("{} {} added · {system}. Turn on per machine.", m.name, m.version))
    });
}

/// Turn On: at once when the machine agreed to the plugin as it is, else asked first, with what it asks
/// as it was read, and the SHA-256 of the folder that was so, which the yes is for.
pub fn turn_on(app: &mut App, machine: &Machine, id: &str) {
    let Some(fact) = fact(app, machine, id) else { return };
    if fact.on.waits.is_none() {
        return switch(app, machine, id, true, None);
    }
    let Some(sha256) = fact.on.folder_sha256.clone() else { return };
    let manifest = &fact.on.entry.manifest;
    let asked = Asked::PluginConsent {
        id: id.to_owned(),
        name: manifest.name.clone(),
        sentences: sentences(manifest),
        sha256,
    };
    app.areas.devices.question = Some((machine.id.clone(), asked));
}

/// Turns it on, once the user said yes to the folder with the SHA-256 `agreed` when that was asked, or
/// off. One whose folder changed while they were asked isn't turned on, and Turn On asks again.
pub fn switch(app: &mut App, machine: &Machine, id: &str, on: bool, agreed: Option<String>) {
    let (machine, id) = (machine.clone(), id.to_owned());
    run(app, "plugin on or off", move |context| {
        if !on {
            disable(context, &machine, &id).map_err(|failure| failure.0)?;
            return Ok(String::new());
        }
        match enable(context, &machine, &id, agreed.as_deref()).map_err(|failure| failure.0)? {
            Enabling::Done => Ok(String::new()),
            Enabling::Asks { .. } if agreed.is_some() => {
                Err(format!("{id} changed while you were asked, so it isn't on. Turn On asks again."))
            }
            Enabling::Asks { why, .. } => Err(why.sentence(&id)),
        }
    });
}

/// The setting row with index `n` on the machine's card, as its plugin's id and its row.
fn setting_at(app: &App, machine: &Machine, n: u16) -> Option<(String, Setting)> {
    let facts = app.areas.devices.plugins.facts.as_ref().filter(|facts| facts.machine == machine.id)?;
    let (fact, setting) = setting_rows(facts).nth(usize::from(n))?;
    if !app.areas.devices.plugins.is_open(&machine.id, &fact.on.entry.manifest.id) {
        return None;
    }
    Some((fact.on.entry.manifest.id.clone(), setting.clone()))
}

fn current_value<'a>(app: &'a App, machine: &Machine, plugin: &str, key: &str) -> Option<&'a SettingValue> {
    fact(app, machine, plugin)?.on.settings.get(key)
}

pub fn usb_expanded(fact: &PluginFact, setting: &Setting) -> bool {
    setting.kind == SettingKind::Usb
        && fact.on.enabled
        && fact.on.unfit.is_none()
        && fact.on.waits.is_none()
        && fact.on.settings.get(&setting.key) == Some(&SettingValue::Toggle(true))
}

/// A toggle row flipped.
pub fn toggle_setting(app: &mut App, machine: &Machine, n: u16) {
    let Some((plugin, setting)) = setting_at(app, machine, n)
        .filter(|(_, s)| matches!(s.kind, SettingKind::Toggle | SettingKind::Button | SettingKind::Usb))
    else {
        return;
    };
    let on = matches!(current_value(app, machine, &plugin, &setting.key), Some(SettingValue::Toggle(true)));
    set(app, machine, plugin, setting.key, if on { "off" } else { "on" }.to_owned());
}

/// A choice row's chip with index `chosen`.
pub fn choose_setting(app: &mut App, machine: &Machine, n: u16, chosen: usize) {
    let Some((plugin, setting)) = setting_at(app, machine, n) else { return };
    let choice = if setting.key == guesthouse_plugins_core::NVIDIA_ADAPTER
        && fact(app, machine, &plugin).is_some_and(|f| f.on.entry.manifest.nvidia_gpu_pv.is_some())
    {
        let Some(facts) = app.areas.devices.plugins.facts.as_ref() else { return };
        if chosen == 0 {
            guesthouse_plugins_core::SAVED_ADAPTER.to_owned()
        } else {
            let Some(card) = facts.nvidia_adapters.get(chosen - 1) else { return };
            card.address.clone()
        }
    } else {
        if setting.kind != SettingKind::Choice {
            return;
        }
        let Some(choice) = setting.choices.get(chosen).cloned() else { return };
        choice
    };
    set(app, machine, plugin, setting.key, choice);
}

/// Keeps what is typed in a number or text row's field.
pub fn typed(app: &mut App, n: u16, text: String) {
    let Some(machine) = app.current().map(|entry| entry.machine.clone()) else { return };
    let Some((plugin, setting)) = setting_at(app, &machine, n) else { return };
    let typed = Typed { machine: machine.id, plugin, key: setting.key, text };
    app.areas.devices.plugins.typed = Some(typed);
}

/// A number or text row's Set, or Enter in its field: what was typed there, which its row checks.
pub fn take_setting(app: &mut App, machine: &Machine, n: u16) {
    let Some((plugin, setting)) = setting_at(app, machine, n) else { return };
    let state = &mut app.areas.devices.plugins;
    let mine =
        |typed: &Typed| typed.machine == machine.id && typed.plugin == plugin && typed.key == setting.key;
    let Some(typed) = state.typed.take_if(|typed| mine(typed)) else { return };
    set(app, machine, plugin, setting.key, typed.text);
}

fn set(app: &mut App, machine: &Machine, plugin: String, key: String, text: String) {
    let machine = machine.clone();
    run(app, "plugin setting", move |context| {
        set_setting(context, &machine, &plugin, &key, &text)
            .map(|_| String::new())
            .map_err(|failure| failure.0)
    });
}

pub fn ask_restore(app: &mut App, machine: &Machine, id: &str) {
    let Some(fact) = fact(app, machine, id) else { return };
    let asked = Asked::RestorePluginSettings { id: id.to_owned(), name: fact.on.entry.manifest.name.clone() };
    app.areas.devices.question = Some((machine.id.clone(), asked));
}

pub fn restore(app: &mut App, machine: &Machine, id: String) {
    let typed = &mut app.areas.devices.plugins.typed;
    if typed.as_ref().is_some_and(|value| value.machine == machine.id && value.plugin == id) {
        *typed = None;
    }
    let machine = machine.clone();
    run(app, "restore plugin settings", move |context| {
        plugins::restore_settings(context, &machine, &id).map_err(|failure| failure.0)?;
        Ok(format!("Original settings restored for {}.", machine.name))
    });
}

pub fn ask_remove(app: &mut App, machine: &Machine, id: &str) {
    let Some(fact) = fact(app, machine, id) else { return };
    let asked = Asked::RemovePlugin { id: id.to_owned(), name: fact.on.entry.manifest.name.clone() };
    app.areas.devices.question = Some((machine.id.clone(), asked));
}

pub fn remove(app: &mut App, id: String) {
    run(app, "remove plugin", move |context| {
        let entry = plugins::remove(context, &id).map_err(|failure| failure.0)?;
        Ok(format!("{} was removed.", entry.manifest.name))
    });
}

/// Opens the plugin's log on this machine in the desktop's own viewer.
pub fn open_log(app: &mut App, machine: &Machine, id: &str) {
    let file = log_file(&app.context, &machine.id, id);
    if !file.is_file() {
        return app.toast("Its program has written nothing on this machine yet.");
    }
    if let Err(error) = shell::open_in_desktop(&file.to_string_lossy()) {
        app.problem(format!("{} could not be opened: {error}", file.display()));
    }
}

fn run(
    app: &mut App,
    what: &str,
    work: impl FnOnce(&guesthouse_app_core::context::Context) -> Result<String, String> + Send + 'static,
) {
    app.areas.devices.plugins.changing = true;
    app.jobs
        .spawn(what.to_owned(), move |context| Message::Devices(DevicesMsg::PluginChanged(work(context))));
}
