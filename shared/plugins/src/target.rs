//! The guest the plugin works with. The host that stores it is independent.
//! Resolve old packages without touching files covered by an approval digest.

use crate::{Capability, Failure, Manifest, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GuestSystem {
    Any,
    Windows,
    Macos,
    Linux,
    Android,
    Plain,
}

impl GuestSystem {
    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "All systems",
            Self::Windows => "Windows",
            Self::Macos => "macOS",
            Self::Linux => "Linux",
            Self::Android => "Android",
            Self::Plain => "Other guests",
        }
    }
}

impl Manifest {
    /// A guest payload or host extension imposes a requirement even if the
    /// author omits the target. A declaration must agree with that requirement.
    fn required_system(&self) -> Option<GuestSystem> {
        if self.guest.windows.is_some()
            || self.nvidia_gpu_pv.is_some()
            || self.capabilities.iter().any(|word| word == Capability::VirtualMedia.word())
        {
            Some(GuestSystem::Windows)
        } else if self.macos.is_some() {
            Some(GuestSystem::Macos)
        } else {
            None
        }
    }

    pub(crate) fn check_target(&self) -> Result<()> {
        if let (Some(declared), Some(required)) = (self.target, self.required_system())
            && declared != required
        {
            return Err(Failure(format!("This plugin's components require {}.", required.label())));
        }
        Ok(())
    }

    /// Old API 1 packages lost their catalogue directory when installed.
    /// Use exact published IDs as a last resort, never a translated title,
    /// a download path or a guess about what a portable companion does.
    pub fn guest_system(&self) -> GuestSystem {
        if let Some(system) = self.required_system().or(self.target) {
            return system;
        }
        match self.id.as_str() {
            "display-resolution" | "mac-cores" | "macos-plasma" => GuestSystem::Macos,
            "app-fit"
            | "dynamic-storage"
            | "nvidia-api"
            | "plasma-icons"
            | "plasma-style"
            | "rtx-frame-generation"
            | "session-status"
            | "shared-cpu"
            | "spatial-game-depth"
            | "virtual-usb"
            | "window-session"
            | "windows-menu"
            | "work-apps" => GuestSystem::Windows,
            _ => GuestSystem::Any,
        }
    }
}
