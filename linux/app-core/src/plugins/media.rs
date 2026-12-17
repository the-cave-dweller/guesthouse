//! The monitor and the physical USB bus stay with the host. Each media grant
//! carries only one end of a private full-duplex stream per source kind.
use super::Host;
use crate::{context::Context, machine::Kind, monitor::Command};
use guesthouse_plugins_core::link::{Answer, MediaKind};
use serde_json::json;
use std::collections::BTreeMap;
use std::net::Shutdown;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::time::Duration;

pub(super) type Leases = BTreeMap<MediaKind, Lease>;
pub(super) struct Lease(UnixStream);

impl Drop for Lease {
    fn drop(&mut self) {
        // Revoke even a descriptor the plugin copied to a different process.
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

// Only two reserved ids. No path, bus, driver, QMP command or fd name from a plugin.
struct Device {
    id: &'static str,
    channel: &'static str,
    model: &'static str,
}

fn device(kind: MediaKind) -> Device {
    match kind {
        MediaKind::Mic => {
            Device { id: "gh-media-mic", channel: "gh-media-audio", model: "guesthouse-usb-mic" }
        }
        MediaKind::Camera => {
            Device { id: "gh-media-camera", channel: "gh-media-video", model: "guesthouse-usb-camera" }
        }
    }
}

pub(super) type Devices = BTreeMap<MediaKind, Duration>;

impl Device {
    // A crashed host can leave an unattached channel in this QEMU. Only delete
    // our own model and wait for asynchronous USB removal before channel reuse.
    fn clear(&self, context: &Context) -> bool {
        let Some(tree) =
            context.ask_monitor(None, &Command::new("qom-list", json!({"path":"/machine/peripheral"})))
        else {
            return false;
        };
        let Some(nodes) = tree["return"].as_array() else { return false };
        if let Some(node) = nodes.iter().find(|n| n["name"] == self.id) {
            if node["type"] != format!("child<{}>", self.model) {
                return false;
            }
            context.ask_monitor(None, &Command::new("device_del", json!({"id": self.id})));
        }
        let Some(channels) = context.ask_monitor(None, &Command::bare("query-chardev")) else { return false };
        let Some(channels) = channels["return"].as_array() else { return false };
        if !channels.iter().any(|c| c["label"] == self.channel) {
            return true;
        }
        context
            .ask_monitor(None, &Command::new("chardev-remove", json!({"id": self.channel})))
            .is_some_and(|v| v.get("return").is_some())
    }

    fn plug(&self, context: &Context, name: &str, serial: &str) -> Result<UnixStream, String> {
        let (local, remote) = UnixStream::pair().map_err(|e| e.to_string())?;
        let args = [
            Command::new("getfd", json!({"fdname": self.channel})),
            Command::new(
                "chardev-add",
                json!({"id":self.channel,"backend":{"type":"socket",
                "data":{"addr":{"type":"fd","data":{"str":self.channel}},"server":false}}}),
            ),
            Command::new(
                "device_add",
                json!({"driver":self.model,"id":self.id,"chardev":self.channel,
                "bus":"xhci.0","serial":serial,"product-name":name}),
            ),
        ];
        let results = context.ask_monitor_handing(None, remote.as_fd(), &args);
        if results.len() == args.len() && results.iter().all(|a| a.get("return").is_some()) {
            return Ok(local);
        }
        Err("Virtual USB unavailable. Use the matching Virtual USB ZIP, enable it, then restart the VM. Check for a free USB port and a media-enabled QEMU.".to_owned())
    }
}

impl Host<'_> {
    fn leased(&self, kind: MediaKind) -> bool {
        self.plugins.values().any(|p| p.link.as_ref().is_some_and(|l| l.media.contains_key(&kind)))
    }

    pub(super) fn reap_media(&mut self, now: Duration, ending: bool) {
        if self.media.is_empty() {
            return;
        }
        for kind in [MediaKind::Mic, MediaKind::Camera] {
            if self.leased(kind) || !self.media.get(&kind).is_some_and(|deadline| ending || now >= *deadline)
            {
                continue;
            }
            if device(kind).clear(self.context) {
                self.media.remove(&kind);
            } else {
                self.media.insert(kind, now + Duration::from_secs(2));
            }
        }
    }

    pub(super) fn close_media(&mut self, id: &str, kind: MediaKind) -> Result<(), String> {
        let Some(link) = self.plugins.get_mut(id).and_then(|p| p.link.as_mut()) else {
            return Err("The link closed.".into());
        };
        if link.media.remove(&kind).is_none() && self.leased(kind) {
            return Err("Another plugin owns this media device.".into());
        }
        self.reap_media(self.context.clock.now(), false);
        Ok(())
    }

    pub(super) fn open_media(&mut self, id: &str, asked: u64, kind: MediaKind, name: &str, serial: &str) {
        match self.connect_media(id, kind, name, serial) {
            Ok(socket) => self.send_with(
                id,
                &Answer { resources: 1, ..Answer::done(asked) }.packet(),
                &[socket.as_fd()],
            ),
            Err(message) => self.send(id, &Answer::refused(asked, message).packet()),
        }
    }

    fn connect_media(
        &mut self,
        id: &str,
        kind: MediaKind,
        name: &str,
        serial: &str,
    ) -> Result<UnixStream, String> {
        if self.machine.kind != Kind::Windows {
            return Err("Only Windows machines support virtual media.".into());
        }
        if self.leased(kind) {
            return Err("This virtual media device is already connected.".into());
        }
        let dev = device(kind);
        if !dev.clear(self.context) {
            return Err("Virtual USB is not ready. Try again when the machine is running.".into());
        }
        // Track before plug so a partial failure also reaps the channel.
        self.media.insert(kind, Duration::ZERO);
        let socket = dev.plug(self.context, name, serial)?;
        let Some(link) = self.plugins.get_mut(id).and_then(|p| p.link.as_mut()) else {
            return Err("The link closed.".into());
        };
        link.media.insert(kind, Lease(socket.try_clone().map_err(|e| e.to_string())?));
        Ok(socket)
    }
}
