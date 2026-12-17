//! Where this host's plugins are: the ones that come with the app, and the user's own in a folder of the
//! app's config. Reading the folders and copying one in are `guesthouse_plugins_core`'s.

use super::payloads::take_out_now;
use crate::context::Context;
use crate::failure::{Failure, Result};
use crate::machine::load_all;
use guesthouse_plugins_core::{AppPlugins, Entry, Listing, MachinePlugins, Source};
use std::path::Path;

/// Every plugin there is.
pub fn listing(context: &Context) -> Listing {
    guesthouse_plugins_core::list(&context.paths.shipped_plugins(), &context.paths.your_plugins())
}

/// Select before computing hashes, settings and row indices. The UI and CLI
/// pair each entry with the state at the same index. Installation restrictions
/// still appear as an explanation on the correct system.
pub fn listing_for(context: &Context, machine: &crate::machine::Machine) -> Listing {
    let mut shelf = listing(context);
    shelf.entries.retain(|entry| super::machine::matches_system(&entry.manifest, machine));
    shelf
}

/// Adds the plugin in `from` to the user's plugins, in place of an earlier copy. A machine that agreed
/// to the earlier copy asks again before it runs this one, as its files are not the ones agreed to.
pub fn install(context: &Context, from: &Path) -> Result<Entry> {
    if from.is_file() {
        let package = guesthouse_plugins_core::archive::open(from)?;
        return Ok(guesthouse_plugins_core::install(package.folder(), &context.paths.your_plugins())?);
    }
    Ok(guesthouse_plugins_core::install(from, &context.paths.your_plugins())?)
}

/// Takes the plugin off every machine and deletes the user's copy. One that comes with the app stays,
/// and is turned off for each machine instead. A machine running it ends it once its file says so, and
/// takes its payload out of the guest at once; any other, at its next start.
pub fn remove(context: &Context, id: &str) -> Result<Entry> {
    let listing = listing(context);
    let Some(entry) = listing.find(id).cloned() else {
        return Err(Failure(format!("There is no plugin called {id}.")));
    };
    if entry.source == Source::App {
        return Err(Failure(format!(
            "{} comes with the app, so it stays. Turn it off for each machine instead.",
            entry.manifest.name
        )));
    }
    let (machines, _) = load_all(context);
    for machine in machines {
        let folder = machine.folder(context);
        let mut record = MachinePlugins::read(&folder);
        if record.plugins.contains_key(id) {
            record.take_off(&entry.manifest);
            record.write(&folder)?;
            take_out_now(context, &machine, id);
        }
    }
    // App settings and data live outside the package. Removing code revokes
    // consent but only a separate, explicit reset forgets preferences.
    guesthouse_plugins_core::remove(&context.paths.your_plugins(), id)?;
    Ok(entry)
}

/// Restore manifest defaults without changing grants, installation or other
/// machines' private choices. Companions can undo external settings at sign-in.
pub fn restore_settings(context: &Context, machine: &crate::machine::Machine, id: &str) -> Result<()> {
    let entries = listing_for(context, machine);
    let Some(entry) = entries.find(id) else {
        return Err(Failure(format!("There is no plugin called {id}.")));
    };
    let id = &entry.manifest.id;
    let folder = machine.folder(context);
    let mut record = MachinePlugins::read(&folder);
    record.saved_settings.remove(id);
    if let Some(current) = record.plugins.get_mut(id) {
        current.settings.clear();
    }
    record.write(&folder)?;
    let file = context.paths.plugin_settings();
    let mut app = AppPlugins::read(&file);
    if app.settings.remove(id).is_some() {
        app.write(&file)?;
    }
    let state = context.paths.plugin_data(id);
    if state.is_dir() {
        // Never recursively delete a companion's state. It may include
        // mounted folders, original Windows settings and recovery journals.
        guesthouse_basics::json_file::write_json(&state.join(format!("{}.reset.json", machine.id)), &true)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::Machine;
    use crate::testing::{Scratch, scratch_context};
    use std::fs;

    pub(crate) const EXTERNAL: &str = "api = 1\nid = \"watcher\"\nname = \"Watcher\"\nversion = \"1.0.0\"\n\
        run = \"external\"\ncapabilities = [\"events\"]\n";

    #[test]
    fn removing_takes_the_plugin_off_every_machine_and_leaves_the_apps_own() {
        let scratch = Scratch::new();
        let context = scratch_context(&scratch);
        let download = scratch.write("download/plugin.toml", EXTERNAL);
        let entry = install(&context, download.parent().unwrap()).unwrap();
        let machine = Machine::new("win", "Win", "/d/win", "/v");
        fs::create_dir_all(machine.folder(&context)).unwrap();
        machine.save(&context).unwrap();
        let mut record = MachinePlugins::default();
        use guesthouse_plugins_core::SettingValue;
        record.agree(&entry.manifest, "0");
        let answer = SettingValue::Toggle(true);
        record.plugins.get_mut("watcher").unwrap().settings.insert("sound".into(), answer.clone());
        let mut app = AppPlugins::default();
        app.settings.entry("watcher".into()).or_default().insert("shared".into(), answer.clone());
        app.write(&context.paths.plugin_settings()).unwrap();
        let state = context.paths.plugin_data("watcher");
        fs::create_dir_all(&state).unwrap();
        fs::write(state.join("personal"), b"keep").unwrap();
        record.write(&machine.folder(&context)).unwrap();
        assert_eq!(listing(&context).entries.len(), 1);
        remove(&context, "watcher").unwrap();
        assert!(MachinePlugins::read(&machine.folder(&context)).plugins.is_empty());
        assert!(listing(&context).entries.is_empty());
        assert_eq!(remove(&context, "watcher").unwrap_err().0, "There is no plugin called watcher.");
        assert_eq!(
            MachinePlugins::read(&machine.folder(&context)).saved_settings["watcher"]["sound"],
            answer
        );
        assert_eq!(AppPlugins::read(&context.paths.plugin_settings()).settings["watcher"]["shared"], answer);
        fs::write(&download, EXTERNAL.replace("Watcher", "Renamed")).unwrap();
        let renamed = install(&context, download.parent().unwrap()).unwrap();
        assert_eq!(renamed.manifest.name, "Renamed");
        restore_settings(&context, &machine, "watcher").unwrap();
        assert!(MachinePlugins::read(&machine.folder(&context)).saved_settings.is_empty());
        assert!(AppPlugins::read(&context.paths.plugin_settings()).settings.is_empty());
        assert!(state.join("win.reset.json").is_file());
        assert_eq!(fs::read(state.join("personal")).unwrap(), b"keep");
        remove(&context, "watcher").unwrap();
        fs::create_dir_all(context.paths.shipped_plugins().join("watcher")).unwrap();
        fs::write(context.paths.shipped_plugins().join("watcher/plugin.toml"), EXTERNAL).unwrap();
        let error = remove(&context, "watcher").unwrap_err();
        assert!(error.0.starts_with("Watcher comes with the app"), "{error}");
    }
}
