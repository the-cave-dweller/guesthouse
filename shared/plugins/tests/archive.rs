//! ZIPs from a file manager may have no Unix permissions and one wrapping folder.
use guesthouse_plugins_core::{archive::open, folder_sha256, install};
use std::fs::File;
use std::io::Write;
use std::path::Path;
use zip::{ZipWriter, write::SimpleFileOptions};

const MANIFEST: &str =
    "api=1\nid='sample'\nname='Sample'\nversion='1.0.0'\nrun='bin/host'\ncapabilities=['events']\n";

fn zip(file: &Path, entries: &[(&str, &str)]) {
    let mut w = ZipWriter::new(File::create(file).unwrap());
    for (name, text) in entries {
        w.start_file(
            *name,
            SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated)
                .unix_permissions(0o644),
        )
        .unwrap();
        w.write_all(text.as_bytes()).unwrap();
    }
    w.finish().unwrap();
}

#[test]
fn ordinary_zip_and_wrapped_zip_install_identically() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("plugin.zip");
    let mut previous = None;
    for prefix in ["", "sample/"] {
        zip(
            &file,
            &[
                (&format!("{prefix}plugin.toml"), MANIFEST),
                (&format!("{prefix}bin/host"), "#!/bin/sh\nexit 0\n"),
            ],
        );
        let package = open(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        let item = install(package.folder(), &tmp.path().join("installed")).unwrap();
        assert_eq!(folder_sha256(&item.folder).unwrap(), package.sha256);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_ne!(item.folder.join("bin/host").metadata().unwrap().permissions().mode() & 0o100, 0);
        }
        if let Some(digest) = previous.replace(package.sha256.clone()) {
            assert_eq!(digest, package.sha256);
        }
        let folder = package.folder().to_owned();
        drop(package);
        assert!(!folder.exists());
    }
}

#[test]
fn zip_preview_checks_and_discloses_the_same_requirements_as_installation() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("plugin.zip");
    let pack = |rules| {
        zip(&file, &[("plugin.toml", MANIFEST), ("bin/host", "ok"), ("requirements.toml", rules)]);
    };
    pack("[[requirement]]\nkey = 'share'\nwhen = 'absent'");
    assert!(open(&file).is_err());
    pack("[[requirement]]\nkey = 'share'");
    let package = open(&file).unwrap();
    assert_eq!(package.manifest.requirements.len(), 1);
    let item = install(package.folder(), &tmp.path().join("installed")).unwrap();
    assert_eq!(item.manifest, package.manifest);
}

#[test]
fn unsafe_or_ambiguous_archives_are_rejected() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("plugin.zip");
    for path in ["../escape", "a/../b", "/absolute", "C:/bad", "bin\\host", "BIN/HOST", "two/plugin.toml"] {
        zip(&file, &[("plugin.toml", MANIFEST), ("bin/host", "ok"), (path, "bad")]);
        assert!(open(&file).is_err(), "accepted {path}");
    }
    zip(&file, &[("plugin.toml", MANIFEST)]);
    assert!(open(&file).is_err());
}

#[test]
fn payload_hash_is_checked_before_install() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("plugin.zip");
    let manifest = format!(
        "api=1\nid='sample'\nname='Sample'\nversion='1.0.0'\ncapabilities=['guest-install']\n[guest.windows]\nversion='1.0.0'\nsession='app.exe'\n[guest.windows.sha256]\n'app.exe'='{}'\n",
        "0".repeat(64)
    );
    guesthouse_plugins_core::Manifest::parse(&manifest).unwrap();
    zip(&file, &[("plugin.toml", &manifest), ("guest/windows/app.exe", "changed")]);
    assert!(open(&file).is_err());
}

#[test]
fn private_components_are_reviewed_and_updating_a_library_requires_consent() {
    use guesthouse_plugins_core::{MachinePlugins, sentences};
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("plugin.zip");
    let pack = |library| {
        zip(
            &file,
            &[
                ("plugin.toml", MANIFEST),
                ("bin/host", "host"),
                ("components/video/lib/filter.so", library),
                ("components/audio/bin/mix", "helper"),
            ],
        );
        open(&file).unwrap()
    };
    let package = pack("first");
    assert_eq!(package.manifest.components, ["audio", "video"]);
    assert!(sentences(&package.manifest).iter().any(|line| line.contains("audio and video")));
    let installed = tmp.path().join("installed");
    let item = install(package.folder(), &installed).unwrap();
    assert_eq!(item.manifest, package.manifest);
    let mut record = MachinePlugins::default();
    record.agree(&item.manifest, &package.sha256);
    assert!(record.asks_again(&item.manifest, &folder_sha256(&item.folder).unwrap()).is_none());
    let updated = pack("second");
    let item = install(updated.folder(), &installed).unwrap();
    assert_ne!(package.sha256, updated.sha256);
    assert!(record.asks_again(&item.manifest, &folder_sha256(&item.folder).unwrap()).is_some());
}
