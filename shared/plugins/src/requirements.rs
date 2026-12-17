//! Optional host prerequisites live beside plugin.toml so older API 1 hosts
//! still read the package. The existing folder digest covers both files.

use crate::{Failure, GuestSystem, Manifest, Result, SettingKind};
use serde::Deserialize;
use std::{collections::BTreeSet, fs, io::ErrorKind, path::Path};

const FILE: &str = "requirements.toml";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HostRequirement {
    AppWindows,
    Share,
    WritableShare,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirement {
    pub key: HostRequirement,
    pub when: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    requirement: Vec<Requirement>,
}

impl Manifest {
    pub(crate) fn read_package_metadata(&mut self, folder: &Path) -> Result<()> {
        self.read_requirements(folder)?;
        // A package can carry private helpers, data and libraries. Do not traverse
        // links or load any of these files in the host while reviewing the ZIP.
        let root = folder.join("components");
        match fs::symlink_metadata(&root) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.into()),
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(Failure::new("Expected a components folder.")),
        }
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !entry.file_type()?.is_dir() || crate::shape::id_problem(&name).is_some() {
                return Err(Failure::new("Use one folder per component, named like a plugin ID."));
            }
            if self.components.len() >= crate::FOLDER_FILES_MOST {
                return Err(Failure::new("Too many private components."));
            }
            self.components.push(name);
        }
        self.components.sort();
        Ok(())
    }

    fn read_requirements(&mut self, folder: &Path) -> Result<()> {
        let path = folder.join(FILE);
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.into()),
            Ok(meta) if meta.is_file() && meta.len() <= 8192 => {}
            Ok(_) => return Err(Failure::new("Expected a regular requirements.toml of at most 8 KiB.")),
        }
        let text = fs::read_to_string(path)?;
        let file: File = toml::from_str(&text).map_err(|_| {
            Failure::new("Invalid requirements.toml. Each [[requirement]] needs a supported key.")
        })?;
        if !(1..=24).contains(&file.requirement.len()) {
            return Err(Failure::new("Expected one to 24 entries in requirements.toml."));
        }
        let mut seen = BTreeSet::new();
        for rule in &file.requirement {
            if !seen.insert((rule.key, &rule.when)) {
                return Err(Failure::new("Duplicate requirement in requirements.toml."));
            }
            if let Some(key) = &rule.when
                && self.setting(key).is_none_or(|setting| setting.kind != SettingKind::Toggle)
            {
                return Err(Failure::new("Each when in requirements.toml must name a toggle setting."));
            }
            if rule.key == HostRequirement::AppWindows
                && !matches!(self.guest_system(), GuestSystem::Windows | GuestSystem::Any)
            {
                return Err(Failure::new("App windows requires a Windows machine."));
            }
        }
        self.requirements = file.requirement;
        Ok(())
    }
}
