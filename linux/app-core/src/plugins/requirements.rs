//! Temporary constraints from enabled, approved packages. Never set a machine
//! preference here. A user may still repair an already incompatible setup.

use super::machine::agreed_matching;
use crate::app_windows;
use crate::context::Context;
use crate::failure::{Failure, Result};
use crate::machine::{Kind, Machine};
use guesthouse_plugins_core::{HostRequirement, SettingValue, and_list};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequiredSettings(BTreeMap<&'static str, BTreeSet<String>>);

impl RequiredSettings {
    /// Names shown on the affected controls, including all overlapping requirements.
    pub fn required_by(&self, key: &str) -> Option<String> {
        self.0.get(key).map(|names| and_list(&names.iter().cloned().collect::<Vec<_>>()))
    }

    pub(crate) fn check_change(&self, key: &str) -> Result<()> {
        if let Some(names) = self.required_by(key) {
            return Err(Failure(format!(
                "Cannot change {key}. Required by {names}. Turn off the dependent feature or plugin first."
            )));
        }
        Ok(())
    }
}

/// Read on a worker when opening settings, and again at the point of change.
/// Packages without requirements do not need a folder hash for this query.
pub fn requirements(context: &Context, machine: &Machine) -> RequiredSettings {
    let mut found = RequiredSettings::default();
    for plugin in agreed_matching(context, machine, |manifest| !manifest.requirements.is_empty()) {
        let manifest = plugin.entry.manifest;
        for rule in &manifest.requirements {
            if let Some(key) = &rule.when
                && plugin.settings.get(key) != Some(&SettingValue::Toggle(true))
            {
                continue;
            }
            let keys: &[&'static str] = match rule.key {
                HostRequirement::AppWindows if machine.kind != Kind::Windows => continue,
                HostRequirement::AppWindows => &[app_windows::SETTING],
                HostRequirement::Share => &["share"],
                HostRequirement::WritableShare => &["share", "share-read-only"],
            };
            for key in keys {
                found.0.entry(key).or_default().insert(manifest.name.clone());
            }
        }
    }
    found
}

/// Compare with disk, including when a stale settings dialog saves the whole machine.
pub(crate) fn check_share_change(context: &Context, before: &Machine, after: &Machine) -> Result<()> {
    let replace = !before.share.is_empty() && after.share != before.share;
    let restrict = !before.share_read_only && after.share_read_only;
    if replace || restrict {
        let active = requirements(context, before);
        if replace {
            active.check_change("share")?;
        }
        if restrict {
            active.check_change("share-read-only")?;
        }
    }
    Ok(())
}
