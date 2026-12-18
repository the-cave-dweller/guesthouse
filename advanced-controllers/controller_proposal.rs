// SPDX-License-Identifier: GPL-2.0-or-later
//! Check the plugin proposal against the Guesthouse API 1 manifest reader.
//! A synthetic digest is sufficient for parsing. No payload is installed.
use guesthouse_plugins_core::{Manifest, SettingValue};

#[test]
fn controller_settings_and_transport_use_api_one() {
    let template = include_str!("plugin.toml.in");
    let sample = template.replace("SERVICE_SHA256", &"0".repeat(64));
    let manifest = Manifest::parse(&sample).unwrap();
    assert_eq!(manifest.capabilities().len(), 3);
    assert_eq!(manifest.setting("routing").unwrap().default, SettingValue::Text("When focused".into()));
    assert_eq!(manifest.setting("feedback").unwrap().default, SettingValue::Toggle(false));
    assert_eq!(
        manifest.guest_port("controller").unwrap().serial_name(&manifest.id),
        "com.ruxn.guesthouse.plugin.advanced-controllers.controller"
    );
}
