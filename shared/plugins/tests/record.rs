//! What a machine keeps of its plugins is written as the goldens have it, and a plugin that changed or
//! asks for more waits for the user again.

mod common;

use guesthouse_plugins_core::{
    APP_FILE, AppPlugins, AskAgain, Capability, MACHINE_FILE, MachinePlugins, Manifest, SettingValue,
    settings_now,
};
use std::fs;

fn manifest(name: &str) -> Manifest {
    Manifest::parse(&common::read(&format!("{name}.plugin.toml"))).unwrap()
}

#[test]
fn a_machines_file_is_written_and_read_as_the_golden_has_it() {
    let folder = common::folder("machine");
    let full = manifest("full");
    let payload = manifest("payload-only");
    let mut record = MachinePlugins::read(&folder);
    assert_eq!(record, MachinePlugins::default());
    record.agree(&full, &"1".repeat(64));
    record.agree(&payload, &"2".repeat(64));
    let values = &mut record.plugins.get_mut("pad-bridge").unwrap().settings;
    values.insert("pads".into(), SettingValue::Text("off".into()));
    values.insert("poll_hz".into(), SettingValue::Number(5));
    record.take_off(&payload);
    record.write(&folder).unwrap();
    common::holds(MACHINE_FILE, &fs::read_to_string(folder.join(MACHINE_FILE)).unwrap());
    assert_eq!(MachinePlugins::read(&folder), record);
    record.agree(&payload, &"2".repeat(64));
    assert!(record.remove_from_guest.is_empty());
    fs::write(folder.join(MACHINE_FILE), "not json").unwrap();
    assert_eq!(MachinePlugins::read(&folder), MachinePlugins::default());
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_apps_file_is_written_as_the_golden_has_it() {
    let folder = common::folder("app");
    let file = folder.join(APP_FILE);
    let mut app = AppPlugins::default();
    app.settings.entry("pad-bridge".into()).or_default().insert("rumble".into(), SettingValue::Toggle(false));
    app.write(&file).unwrap();
    common::holds(APP_FILE, &fs::read_to_string(&file).unwrap());
    assert_eq!(AppPlugins::read(&file), app);
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn settings_are_the_kept_value_its_row_takes_or_the_default() {
    let full = manifest("full");
    let mut machine = MachinePlugins::default();
    machine.agree(&full, "x");
    let values = &mut machine.plugins.get_mut("pad-bridge").unwrap().settings;
    values.insert("pads".into(), SettingValue::Text("off".into()));
    // Below the row's min, as an older version of the plugin may have let it be.
    values.insert("poll_hz".into(), SettingValue::Number(5));
    // A machine value for an app setting is not the one used.
    values.insert("rumble".into(), SettingValue::Toggle(false));
    values.insert("gone".into(), SettingValue::Number(1));
    let mut app = AppPlugins::default();
    app.settings
        .entry("pad-bridge".into())
        .or_default()
        .insert("greeting".into(), SettingValue::Text("hi".into()));
    let now = settings_now(&full, &app, &machine);
    let now: Vec<(&str, &SettingValue)> = now.iter().map(|(key, value)| (key.as_str(), value)).collect();
    assert_eq!(
        now,
        [
            ("greeting", &SettingValue::Text("hello".into())),
            ("pads", &SettingValue::Text("off".into())),
            ("poll_hz", &SettingValue::Number(250)),
            ("rumble", &SettingValue::Toggle(true)),
        ]
    );
}

#[test]
fn a_plugin_runs_only_as_the_user_agreed_to_it() {
    let echo = manifest("echo");
    let mut machine = MachinePlugins::default();
    assert_eq!(machine.asks_again(&echo, "a"), Some(AskAgain::NotAdded));
    machine.agree(&echo, "a");
    assert_eq!(machine.asks_again(&echo, "a"), None);
    assert_eq!(machine.asks_again(&echo, "b"), Some(AskAgain::Changed));
    let mut more = echo.clone();
    more.capabilities.extend(["watch-screen".to_owned(), "show-screen".to_owned()]);
    let asks = machine.asks_again(&more, "a").unwrap();
    assert_eq!(asks, AskAgain::AsksForMore(vec![Capability::WatchScreen, Capability::ShowScreen]));
    assert_eq!(
        asks.sentence("Echo"),
        "Echo now asks for watch-screen and show-screen as well, so it waits for you to say yes again."
    );
    assert_eq!(
        AskAgain::Changed.sentence("Echo"),
        "Echo has changed since you said yes to it, so it waits for you to say yes again."
    );
    assert_eq!(AskAgain::NotAdded.sentence("Echo"), "Echo hasn't been added to this machine.");
}

#[test]
fn a_capability_a_newer_build_granted_is_kept_and_grants_nothing_here() {
    let text = "{\"plugins\": {\"echo\": {\"enabled\": true, \"version\": \"0.1.0\", \"folder_sha256\": \"a\", \
                \"granted\": [\"events\", \"guest-port\", \"read-minds\"]}}}";
    let folder = common::folder("newer");
    fs::write(folder.join(MACHINE_FILE), text).unwrap();
    let machine = MachinePlugins::read(&folder);
    assert_eq!(machine.plugins["echo"].granted, ["events", "guest-port", "read-minds"]);
    assert_eq!(machine.asks_again(&manifest("echo"), "a"), None);
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn host_updates_keep_the_grant_but_package_changes_require_review() {
    let folder = common::folder("scheduling");
    let make = |caps: &str| {
        Manifest::parse(&format!(
        "api = 1\nid = \"worker\"\nname = \"Worker\"\nversion = \"1.0.0\"\nrun = \"bin/run\"\ncapabilities = [{caps}]\n"
    )).unwrap()
    };
    let cpu = make("\"schedule-vcpus\"");
    let both = make("\"schedule-vcpus\",\"schedule-io\"");
    let mut record = MachinePlugins::default();
    record.agree(&cpu, "same-package");
    record.write(&folder).unwrap();
    let mut after_update = MachinePlugins::read(&folder);
    assert_eq!(after_update.asks_again(&cpu, "same-package"), None);
    assert_eq!(after_update.asks_again(&cpu, "new-package"), Some(AskAgain::Changed));
    assert_eq!(
        after_update.asks_again(&both, "new-package"),
        Some(AskAgain::AsksForMore(vec![Capability::ScheduleIo]))
    );
    after_update.take_off(&cpu);
    assert_eq!(after_update.asks_again(&cpu, "same-package"), Some(AskAgain::NotAdded));
    fs::remove_dir_all(folder).unwrap();
}

// A self-roundtrip with today's writer and reader cannot detect a digest
// format change. Start instead with an already installed v1 plugin and the
// record written by the old host. No installer or new grant runs here.
#[test]
fn a_host_upgrade_recognises_the_same_v1_folder_and_saved_settings() {
    use guesthouse_plugins_core::{folder_sha256, read_plugin};
    let folder = common::folder("installed-v1");
    let plugin = folder.join("echo");
    fs::create_dir_all(plugin.join("bin")).unwrap();
    fs::write(plugin.join("plugin.toml"), common::read("echo.plugin.toml").replace("\r\n", "\n")).unwrap();
    fs::write(plugin.join("bin/echo"), "legacy host program\n").unwrap();
    fs::write(
        folder.join(MACHINE_FILE),
        r#"{
        "plugins": {"echo": {
            "enabled": true, "version": "0.1.0",
            "folder_sha256": "f31e0a9d61a89161dca93958153f015789bd13cbbf2a33028d12f7d1fb446e3f",
            "granted": ["events", "guest-port"], "settings": {"greeting": "welcome back"}
        }}
    }"#,
    )
    .unwrap();
    let old = MachinePlugins::read(&folder);
    let manifest = read_plugin(&plugin).unwrap();
    let digest = folder_sha256(&plugin).unwrap();
    assert!(old.plugins["echo"].enabled);
    assert_eq!(old.asks_again(&manifest, &digest), None);
    assert_eq!(
        settings_now(&manifest, &AppPlugins::default(), &old)["greeting"],
        SettingValue::Text("welcome back".into())
    );
    assert_eq!(old.plugins["echo"].granted, ["events", "guest-port"]);
    fs::write(plugin.join("bin/echo"), "different program\n").unwrap();
    assert_eq!(old.asks_again(&manifest, &folder_sha256(&plugin).unwrap()), Some(AskAgain::Changed));
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn uninstall_keeps_values_by_id_but_never_reuses_a_grant() {
    let folder = common::folder("rename");
    let mut full = manifest("full");
    let mut machine = MachinePlugins::default();
    machine.agree(&full, "old");
    let key = "pads".to_owned();
    let off = SettingValue::Text("off".into());
    machine.plugins.get_mut(&full.id).unwrap().settings.insert(key.clone(), off.clone());
    machine.take_off(&full);
    machine.write(&folder).unwrap();
    let mut restored = MachinePlugins::read(&folder);
    full.name = "New display name".into();
    assert_eq!(restored.asks_again(&full, "old"), Some(AskAgain::NotAdded));
    assert_eq!(settings_now(&full, &AppPlugins::default(), &restored)[&key], off);
    restored.agree(&full, "new");
    assert_eq!(restored.plugins[&full.id].settings[&key], off);
    assert!(restored.saved_settings.is_empty());
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn switching_to_a_host_only_update_keeps_pending_guest_cleanup() {
    let guest = manifest("payload-only");
    let mut host = manifest("echo");
    host.id.clone_from(&guest.id);
    let mut machine = MachinePlugins::default();
    machine.agree(&guest, "a");
    machine.agree(&host, "b");
    assert_eq!(machine.remove_from_guest, [guest.id.as_str()]);
    machine.take_off(&host);
    assert_eq!(machine.remove_from_guest, [guest.id.as_str()]);
    machine.agree(&guest, "c");
    assert!(machine.remove_from_guest.is_empty());
    machine.take_off(&host);
    assert_eq!(machine.remove_from_guest, [guest.id.as_str()]);
}
