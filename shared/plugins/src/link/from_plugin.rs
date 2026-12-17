//! What a plugin's program sends Guesthouse: its hello, its status, and its requests. Each request
//! needs a capability the user granted, and Guesthouse refuses one it wasn't, in its answer.

use super::{
    LINK_VERSION, LinkProblem, STATUS_LONGEST, WORD_LONGEST, check_version, malformed, open, packet, read,
};
use crate::capability::Capability;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The most CPUs a `move-vcpus` list is written in, which is more than any list of a real PC's.
const CPU_LIST_LONGEST: usize = 256;
const CPU_WORDS: [&str; 3] = ["vcache", "other", "all"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Ok,
    Warn,
    Error,
}

/// Only these source-only devices can be connected through the media capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Mic,
    Camera,
}

/// What a plugin asks Guesthouse to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Send these lifecycle events, by their words, from now on.
    Subscribe {
        kinds: Vec<String>,
    },
    /// A connection to the machine's mirror socket, which comes with the answer. One plugin holds it at
    /// a time, and a second is refused with the name of the first.
    WatchScreen,
    /// One of the manifest's guest ports: a serial port comes with the answer, and a TCP port's answer
    /// says which port on this PC's loopback reaches it.
    GuestPort {
        name: String,
    },
    /// `vcache`, `other`, `all` or a list of this PC's CPUs, as `guesthouse-vm pin` takes them.
    MoveVcpus {
        to: String,
    },
    /// The guest memory reported by the host, in MiB.
    MemoryStatus,
    /// The host selects the threads and policy. False releases this connection's change.
    ScheduleVcpus {
        background: bool,
    },
    ScheduleIo {
        background: bool,
    },
    MemoryTarget {
        mib: u32,
    },
    MediaOpen {
        kind: MediaKind,
        name: String,
        serial: String,
    },
    MediaClose {
        kind: MediaKind,
    },
    UsbList,
    UsbAttach {
        device: String,
    },
    UsbDetach {
        device: String,
    },
    /// Open the machine's screen, filling `output` or the monitor it is on when `fullscreen` is set.
    ShowScreen {
        fullscreen: bool,
        output: Option<String>,
    },
}

impl Request {
    /// The link's name for it.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Subscribe { .. } => "subscribe",
            Self::WatchScreen => "watch-screen",
            Self::GuestPort { .. } => "guest-port",
            Self::MoveVcpus { .. } => "move-vcpus",
            Self::MemoryStatus => "memory-status",
            Self::ScheduleVcpus { .. } => "schedule-vcpus",
            Self::ScheduleIo { .. } => "schedule-io",
            Self::MemoryTarget { .. } => "memory-target",
            Self::MediaOpen { .. } => "media-open",
            Self::MediaClose { .. } => "media-close",
            Self::UsbList => "usb-list",
            Self::UsbAttach { .. } => "usb-attach",
            Self::UsbDetach { .. } => "usb-detach",
            Self::ShowScreen { .. } => "show-screen",
        }
    }

    /// What the user must have granted for Guesthouse to do it.
    pub fn capability(&self) -> Capability {
        match self {
            Self::Subscribe { .. } => Capability::Events,
            Self::WatchScreen => Capability::WatchScreen,
            Self::GuestPort { .. } => Capability::GuestPort,
            Self::MoveVcpus { .. } => Capability::MoveVcpus,
            Self::ScheduleVcpus { .. } => Capability::ScheduleVcpus,
            Self::ScheduleIo { .. } => Capability::ScheduleIo,
            Self::MemoryStatus | Self::MemoryTarget { .. } => Capability::AdjustMemory,
            Self::MediaOpen { .. } | Self::MediaClose { .. } => Capability::VirtualMedia,
            Self::UsbList | Self::UsbAttach { .. } | Self::UsbDetach { .. } => Capability::UsbDevices,
            Self::ShowScreen { .. } => Capability::ShowScreen,
        }
    }

    pub fn packet(&self, id: u64) -> Vec<u8> {
        let t = self.kind();
        let value = match self {
            Self::Subscribe { kinds } => json!({"t": t, "id": id, "kinds": kinds}),
            Self::MemoryTarget { mib } => json!({"t": t, "id": id, "mib": mib}),
            Self::ScheduleVcpus { background } | Self::ScheduleIo { background } => {
                json!({"t": t, "id": id, "background": background})
            }
            Self::WatchScreen | Self::UsbList | Self::MemoryStatus => json!({"t": t, "id": id}),
            Self::GuestPort { name } => json!({"t": t, "id": id, "name": name}),
            Self::MoveVcpus { to } => json!({"t": t, "id": id, "to": to}),
            Self::MediaOpen { kind, name, serial } => {
                json!({"t":t,"id":id,"kind":kind,"name":name,"serial":serial})
            }
            Self::MediaClose { kind } => json!({"t":t,"id":id,"kind":kind}),
            Self::UsbAttach { device } | Self::UsbDetach { device } => {
                json!({"t": t, "id": id, "device": device})
            }
            Self::ShowScreen { fullscreen, output: None } => {
                json!({"t": t, "id": id, "fullscreen": fullscreen})
            }
            Self::ShowScreen { fullscreen, output: Some(output) } => {
                json!({"t": t, "id": id, "fullscreen": fullscreen, "output": output})
            }
        };
        packet(&value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginMessage {
    /// First and once: the plugin's id, which must be the one its socket is for.
    Hello {
        plugin: String,
    },
    /// A line for the plugin's row, already cut to [`STATUS_LONGEST`] characters. It is the plugin's
    /// text, so a host shows it as plain text.
    Status {
        level: Level,
        text: String,
    },
    Request {
        id: u64,
        request: Request,
    },
    /// A request of a type this build doesn't know, which Guesthouse answers with a refusal.
    UnknownRequest {
        id: u64,
        kind: String,
    },
    /// A message of a type this build doesn't know, with no `id` to answer.
    Other(String),
}

#[derive(Deserialize)]
struct RawHello {
    v: u64,
    plugin: String,
}

#[derive(Deserialize)]
struct RawStatus {
    level: Level,
    text: String,
}

#[derive(Deserialize)]
struct RawSubscribe {
    kinds: Vec<String>,
}

#[derive(Deserialize)]
struct RawName {
    name: String,
}

#[derive(Deserialize)]
struct RawTo {
    to: String,
}

#[derive(Deserialize)]
struct RawScheduling {
    background: bool,
}

#[derive(Deserialize)]
struct RawMemory {
    mib: u32,
}

#[derive(Deserialize)]
struct RawMedia {
    kind: MediaKind,
    name: String,
    serial: String,
}

#[derive(Deserialize)]
struct RawMediaClose {
    kind: MediaKind,
}

#[derive(Deserialize)]
struct RawDevice {
    device: String,
}

#[derive(Deserialize)]
struct RawShowScreen {
    fullscreen: bool,
    #[serde(default)]
    output: Option<String>,
}

fn word(kind: &str, field: &str, text: String) -> Result<String, LinkProblem> {
    if text.is_empty() || text.len() > WORD_LONGEST || text.chars().any(guesthouse_basics::text::is_hidden) {
        return Err(malformed(kind, format!("{field} is 1 to {WORD_LONGEST} bytes of plain text")));
    }
    Ok(text)
}

fn cpus(kind: &str, to: String) -> Result<String, LinkProblem> {
    let list = !to.is_empty()
        && to.len() <= CPU_LIST_LONGEST
        && to.chars().all(|c| c.is_ascii_digit() || matches!(c, ',' | '-'));
    if !(list || CPU_WORDS.contains(&to.as_str())) {
        return Err(malformed(kind, "to is vcache, other, all or a list of CPUs such as 0-7,16-23"));
    }
    Ok(to)
}

/// Reads one packet from a plugin.
pub fn parse_plugin_packet(packet: &[u8]) -> Result<PluginMessage, LinkProblem> {
    let (kind, value) = open(packet)?;
    let id = value.get("id").and_then(Value::as_u64);
    let k = kind.as_str();
    let request = match k {
        "hello" => {
            let hello: RawHello = read(k, value)?;
            check_version(hello.v)?;
            return Ok(PluginMessage::Hello { plugin: word(k, "plugin", hello.plugin)? });
        }
        "status" => {
            let status: RawStatus = read(k, value)?;
            let text = status.text.chars().take(STATUS_LONGEST).collect();
            return Ok(PluginMessage::Status { level: status.level, text });
        }
        "subscribe" => {
            let kinds = read::<RawSubscribe>(k, value)?.kinds;
            let kinds = kinds.into_iter().map(|kind| word(k, "kinds", kind)).collect::<Result<_, _>>()?;
            Request::Subscribe { kinds }
        }
        "watch-screen" => Request::WatchScreen,
        "guest-port" => Request::GuestPort { name: word(k, "name", read::<RawName>(k, value)?.name)? },
        "move-vcpus" => Request::MoveVcpus { to: cpus(k, read::<RawTo>(k, value)?.to)? },
        "memory-status" => Request::MemoryStatus,
        "schedule-vcpus" => {
            Request::ScheduleVcpus { background: read::<RawScheduling>(k, value)?.background }
        }
        "schedule-io" => Request::ScheduleIo { background: read::<RawScheduling>(k, value)?.background },
        "memory-target" => Request::MemoryTarget { mib: read::<RawMemory>(k, value)?.mib },
        "media-open" => {
            let RawMedia { kind, name, serial } = read(k, value)?;
            if !(1..=48).contains(&serial.len()) || !serial.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Err(malformed(k, "serial is 1 to 48 ASCII letters or digits"));
            }
            if name.trim().is_empty()
                || name.chars().count() > 63
                || name.chars().any(guesthouse_basics::text::is_hidden)
            {
                return Err(malformed(k, "name is 1 to 63 characters of plain text"));
            }
            Request::MediaOpen { kind, name, serial }
        }
        "media-close" => Request::MediaClose { kind: read::<RawMediaClose>(k, value)?.kind },
        "usb-list" => Request::UsbList,
        "usb-attach" => {
            Request::UsbAttach { device: word(k, "device", read::<RawDevice>(k, value)?.device)? }
        }
        "usb-detach" => {
            Request::UsbDetach { device: word(k, "device", read::<RawDevice>(k, value)?.device)? }
        }
        "show-screen" => {
            let show: RawShowScreen = read(k, value)?;
            let output = show.output.map(|output| word(k, "output", output)).transpose()?;
            Request::ShowScreen { fullscreen: show.fullscreen, output }
        }
        _ => {
            return Ok(match id {
                Some(id) => PluginMessage::UnknownRequest { id, kind },
                None => PluginMessage::Other(kind),
            });
        }
    };
    let id = id.ok_or_else(|| malformed(k, "a request has an id, a whole number"))?;
    Ok(PluginMessage::Request { id, request })
}

/// The packets a plugin sends that aren't requests, for the SDK and for a test that wants one as sent.
pub fn plugin_hello_packet(plugin: &str) -> Vec<u8> {
    packet(&json!({"t": "hello", "v": LINK_VERSION, "plugin": plugin}))
}

pub fn status_packet(level: Level, text: &str) -> Vec<u8> {
    packet(&json!({"t": "status", "level": level, "text": text}))
}
