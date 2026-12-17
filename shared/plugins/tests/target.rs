use guesthouse_plugins_core::{GuestSystem, Manifest};

fn watcher(id: &str, extra: &str) -> String {
    format!("api = 1\nid = \"{id}\"\nname = \"Example\"\nversion = \"1.0.0\"\nrun = \"external\"\n{extra}")
}

#[test]
fn old_packages_keep_their_identity_without_rewriting_the_manifest() {
    for (id, expected) in [
        ("app-fit", GuestSystem::Windows),
        ("plasma-icons", GuestSystem::Windows),
        ("plasma-style", GuestSystem::Windows),
        ("display-resolution", GuestSystem::Macos),
        ("mac-cores", GuestSystem::Macos),
        ("macos-plasma", GuestSystem::Macos),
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

#[test]
fn mac_controls_require_a_supported_host_and_safe_settings() {
    let display = include_str!("../../../plugins/Apple/display-resolution/plugin.toml");
    let mac = Manifest::parse(display).unwrap();
    assert!(mac.controls_macos_display());
    assert!(guesthouse_plugins_core::sentences(&mac).iter().any(|s| s.contains("screen size")));
    for (source, replacement) in [
        ("macos = 1", "macos = 2"),
        ("target = \"macos\"", "target = \"windows\""),
        ("1920x1080", "1920x1080,id=bad"),
        ("3840x2160", "7680x4320"),
        ("scope = \"machine\"", "scope = \"app\""),
        ("default = \"Guesthouse setting\"", "default = \"Match monitor\""),
    ] {
        assert!(Manifest::parse(&display.replace(source, replacement)).is_err(), "{replacement}");
    }
    let legacy = display.replace("target = \"macos\"\nmacos = 1\n", "");
    assert!(Manifest::parse(&legacy).unwrap().controls_macos_display());
    let unrelated = legacy.replace("display-resolution", "unrelated");
    assert!(!Manifest::parse(&unrelated).unwrap().controls_macos_display());
    let media = watcher("mixed", "macos = 1\ncapabilities = [\"virtual-media\"]");
    assert!(Manifest::parse(&media).is_err());
}
