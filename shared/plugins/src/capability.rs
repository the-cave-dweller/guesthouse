//! What a plugin may ask Guesthouse for. Each is a thing Guesthouse does for the plugin, with checks of
//! its own, and none hands out what Guesthouse keeps to itself: the guest agent and its token, the
//! helpers' keys, QEMU's monitor, a machine's file or the daemon's environment. The list only grows,
//! and a word this build doesn't know is refused with its name, never dropped.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Capability {
    /// The machine's lifecycle, as it happens.
    Events,
    /// The guest's screen, as a mirror of the machine's frames.
    WatchScreen,
    /// The serial and TCP ports the manifest declares, between the plugin and its program in the guest.
    GuestPort,
    /// The manifest's Windows payload, installed, kept current and removed by Guesthouse.
    GuestInstall,
    /// The machine's virtual CPUs moved between this PC's cores, as `pin` moves them.
    MoveVcpus,
    /// The USB devices the manifest lists, given to the machine and taken back.
    UsbDevices,
    /// The machine's screen window opened, or made to fill a monitor.
    ShowScreen,
    /// Ask for bounded changes to a running guest's memory through the host.
    AdjustMemory,
    /// Bounded, reversible Linux scheduling of this VM's vCPU threads.
    ScheduleVcpus,
    /// Best-effort I/O scheduling for workers of this VM.
    ScheduleIo,
    /// One emulated microphone and one emulated camera. No access to physical USB.
    VirtualMedia,
}

impl Capability {
    pub const ALL: [Self; 11] = [
        Self::Events,
        Self::WatchScreen,
        Self::GuestPort,
        Self::GuestInstall,
        Self::MoveVcpus,
        Self::UsbDevices,
        Self::ShowScreen,
        Self::AdjustMemory,
        Self::ScheduleVcpus,
        Self::ScheduleIo,
        Self::VirtualMedia,
    ];

    /// The word a manifest and the link use for it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Events => "events",
            Self::WatchScreen => "watch-screen",
            Self::GuestPort => "guest-port",
            Self::GuestInstall => "guest-install",
            Self::MoveVcpus => "move-vcpus",
            Self::UsbDevices => "usb-devices",
            Self::VirtualMedia => "virtual-media",
            Self::ShowScreen => "show-screen",
            Self::AdjustMemory => "adjust-memory",
            Self::ScheduleVcpus => "schedule-vcpus",
            Self::ScheduleIo => "schedule-io",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|capability| capability.word() == word)
    }

    /// What the user lets the plugin do, as the end of a sentence that starts with the plugin's name.
    /// The manifest's own lists (its ports, devices and payload) are said apart, in `consent`.
    pub fn what_it_may_do(self) -> &'static str {
        match self {
            Self::Events => "sees when the machine starts, restarts and stops",
            Self::WatchScreen => "sees the guest's screen",
            Self::GuestPort => "can talk to its own program in the guest",
            Self::GuestInstall => "installs its own program in Windows",
            Self::MoveVcpus => "moves the machine's virtual CPUs between this PC's cores",
            Self::VirtualMedia => "can send microphone and camera streams to virtual USB devices in Windows",
            Self::UsbDevices => "gives the machine USB devices from its list, and takes them back",
            Self::ShowScreen => "opens the machine's screen, and can make it fill a monitor",
            Self::ScheduleVcpus => {
                "can switch this machine's virtual CPUs to Linux batch scheduling and restore them"
            }
            Self::ScheduleIo => "can lower this machine's disk worker priority on Linux and restore it",
            Self::AdjustMemory => {
                "can start Windows with less RAM, reclaim idle pages down to a 4 GiB floor and request more RAM within the ceiling you select"
            }
        }
    }

    /// Whether only the plugin's program on this PC can use it. A plugin with no program has only
    /// what Guesthouse does for it by itself, which is its payload in the guest.
    pub fn needs_a_program(self) -> bool {
        self != Self::GuestInstall
    }
}
