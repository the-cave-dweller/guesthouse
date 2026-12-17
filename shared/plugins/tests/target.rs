use guesthouse_plugins_core::{GuestSystem, Manifest};

fn watcher(id: &str, extra: &str) -> String {
    format!("api = 1\nid = \"{id}\"\nname = \"Example\"\nversion = \"1.0.0\"\nrun = \"external\"\n{extra}")
}

#[test]
fn old_packages_keep_their_identity_without_rewriting_the_manifest() {
    for (id, expected) in [
        ("app-fit", GuestSystem::Windows),
        ("window-session", GuestSystem::Windows),
        ("spatial-game-depth", GuestSystem::Windows),
        ("windows-lookalike", GuestSystem::Any),
    ] {
        let manifest = Manifest::parse(&watcher(id, "")).unwrap();
        assert_eq!(manifest.guest_system(), expected);
        assert!(manifest.target.is_none());
    }
}

#[test]
fn target_is_optional_checked_and_independent_of_the_package_name() {
    for system in ["windows", "macos", "linux", "android", "plain", "any"] {
        let manifest = Manifest::parse(&watcher("tool", &format!("target = \"{system}\""))).unwrap();
        assert_eq!(manifest.target, Some(manifest.guest_system()));
    }
    assert!(Manifest::parse(&watcher("tool", "target = \"mac\"")).is_err());
}

#[test]
fn virtual_media_requires_windows_even_without_a_guest_payload() {
    let plugin = watcher("media", "capabilities = [\"virtual-media\"]\n");
    let inferred = Manifest::parse(&plugin).unwrap();
    assert_eq!(inferred.guest_system(), GuestSystem::Windows);
    assert!(inferred.target.is_none());
    assert!(Manifest::parse(&format!("{plugin}target = \"windows\"")).is_ok());
    for other in ["any", "macos", "linux", "android", "plain"] {
        let text = format!("{plugin}target = \"{other}\"");
        assert!(Manifest::parse(&text).unwrap_err().0.contains("require Windows"));
    }
}

#[test]
fn a_guest_payload_cannot_claim_to_support_every_system() {
    let example = include_str!("../../../plugins/example/plugin.toml");
    assert_eq!(Manifest::parse(example).unwrap().guest_system(), GuestSystem::Windows);
    assert!(Manifest::parse(&format!("target = \"any\"\n{example}")).is_err());
}
