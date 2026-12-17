//! The example plugin in `plugins/example`, which a plugin's writer starts from, is one this build reads,
//! and its programs speak the link and name their port as Guesthouse does, though they use nothing of
//! this crate. A change here that would leave the example behind fails until the example follows.

use guesthouse_plugins_core::link::{EventKind, LINK_VERSION, MOST_PACKET_BYTES};
use guesthouse_plugins_core::{
    Capability, GuestSystem, Manifest, PortKind, Run, guest_name, read_plugin, sentences,
};
use std::fs;
use std::path::{Path, PathBuf};

fn example(file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/example").join(file)
}

fn read(file: &str) -> String {
    let path = example(file);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn manifest() -> Manifest {
    read_plugin(&example("")).unwrap()
}

#[test]
fn the_example_is_a_plugin_this_build_reads() {
    let manifest = manifest();
    assert_eq!(manifest.run(), Run::Program("bin/example"));
    assert_eq!(
        manifest.capabilities(),
        [Capability::Events, Capability::GuestPort, Capability::GuestInstall]
    );
    assert_eq!(manifest.guest_port("echo").unwrap().kind, PortKind::Serial);
    let windows = manifest.guest.windows.as_ref().unwrap();
    assert_eq!(windows.service.as_deref(), Some("bin/example-echo.exe"));
    assert_eq!(
        windows.sha256.keys().collect::<Vec<_>>(),
        ["bin/example-echo.exe"],
        "as pack.sh fills them in"
    );
    let said = sentences(&manifest);
    assert!(said.iter().any(|sentence| sentence.contains("over echo (a serial port)")), "{said:?}");
}

#[test]
fn the_examples_programs_speak_as_guesthouse_does() {
    let manifest = manifest();
    let program = read("bin/example");
    let held = [
        format!("PLUGIN = \"{}\"\n", manifest.id),
        format!("LINK_VERSION = {LINK_VERSION}\n"),
        format!("MOST_PACKET_BYTES = {} * 1024\n", MOST_PACKET_BYTES / 1024),
        "PORT = \"echo\"\n".to_owned(),
    ];
    for line in held {
        assert!(program.contains(&line), "bin/example has no {line:?}");
    }
    for kind in EventKind::ALL {
        assert!(program.contains(&format!("\"{}\",\n", kind.word())), "bin/example doesn't ask for {kind:?}");
    }
    let port = manifest.guest_port("echo").unwrap().serial_name(&manifest.id);
    let echo = read("echo-service/src/echo.rs");
    assert!(echo.contains(&format!("r\"\\\\.\\Global\\{port}\"")), "echo.rs doesn't open {port}");
    let service = read("echo-service/src/service.rs");
    assert!(service.contains(&format!("\"{}\"", guest_name(&manifest.id))));
}

// Parse the sources rather than requiring a particular architecture's
// packaged binaries. Every catalog entry must still load after a host update.
#[test]
fn the_catalog_keeps_its_version_one_contract() {
    check_catalog("Windows", GuestSystem::Windows);
    check_catalog("Apple", GuestSystem::Macos);
}

fn check_catalog(folder: &str, system: GuestSystem) {
    let catalog = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins").join(folder);
    let mut checked = 0;
    for entry in fs::read_dir(catalog).unwrap() {
        let dir = entry.unwrap().path();
        let path = dir.join("plugin.toml");
        if !path.is_file() {
            continue;
        }
        let manifest = Manifest::parse(&fs::read_to_string(&path).unwrap())
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(dir.file_name().unwrap().to_str(), Some(manifest.id.as_str()));
        assert_eq!(manifest.api, 1, "{}", manifest.id);
        assert_eq!(manifest.target, Some(system), "{}", manifest.id);
        assert_eq!(manifest.guest_system(), system, "{}", manifest.id);
        checked += 1;
    }
    assert!(checked > 0);
}
