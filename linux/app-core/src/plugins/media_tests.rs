use super::*;

#[test]
fn media_is_separately_granted_and_revoked_on_disconnect() {
    use crate::monitor::stand_in::RecordingMonitor;
    use guesthouse_plugins_core::link::MediaKind;
    use serde_json::json;
    let scratch = Scratch::new();
    let mut context = context(&scratch);
    let monitor = Arc::new(RecordingMonitor::answering(Some(json!({"return":[]}))));
    context.monitor = monitor.clone();
    let machine = running_machine(&context);
    agreed(&context, &machine, EXTERNAL, None, &scratch);
    let manifest = EXTERNAL.replace("watcher", "source").replace("\"events\"", "\"virtual-media\"");
    agreed(&context, &machine, &manifest, None, &scratch);
    let mut host = Host::new(&context, machine);
    let other = connect(&context, "watcher");
    let plugin = connect(&context, "source");
    for (id, link) in [("watcher", &other), ("source", &plugin)] {
        link.send(&plugin_hello_packet(id), &[]).unwrap();
        assert!(matches!(heard(&mut host, link), GuesthouseMessage::Hello(_)));
    }
    let open =
        Request::MediaOpen { kind: MediaKind::Camera, name: "Cámara".into(), serial: "abc123".into() }
            .packet(1);
    other.send(&open, &[]).unwrap();
    assert!(!answered(&mut host, &other).0.ok);
    plugin.send(&Request::UsbList.packet(2), &[]).unwrap();
    assert!(!answered(&mut host, &plugin).0.ok);
    assert!(monitor.asked().is_empty());
    plugin.send(&open, &[]).unwrap();
    let (reply, fds) = answered(&mut host, &plugin);
    assert!(reply.ok && reply.resources == 1 && fds.len() == 1);
    let commands = monitor.asked();
    let add = commands.iter().find(|c| c.name == "device_add").unwrap();
    assert_eq!(add.arguments["driver"], "guesthouse-usb-camera");
    assert_eq!(add.arguments["product-name"], "Cámara");
    assert_eq!(add.arguments["serial"], "abc123");
    plugin.send(&open, &[]).unwrap();
    assert!(!answered(&mut host, &plugin).0.ok);
    assert_eq!(commands, monitor.asked());
    drop(plugin);
    host.turn(Duration::from_millis(5));
    assert_eq!(monitor.asked().last().unwrap().name, "query-chardev");
    assert!(monitor.asked().len() > commands.len());
    assert!(monitor.asked().iter().all(|c| !c.arguments.to_string().contains("usb-host")));
}

#[test]
#[ignore = "requires the packaged media-enabled QEMU with qtest, no guest or hardware"]
fn virtual_media_qemu_roundtrip() {
    use guesthouse_plugins_core::link::MediaKind;
    use std::io::Read;
    use std::os::unix::net::UnixStream;
    use std::process::{Child, Command};
    struct Quit(Child);
    impl Drop for Quit {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let scratch = Scratch::new();
    let mut context = context(&scratch);
    context.monitor = Arc::new(crate::monitor::QmpMonitor);
    let machine = running_machine(&context);
    let path = context.run_folder(None).join(crate::monitor::MAIN_SOCKET);
    let _child = Quit(
        Command::new(std::env::var_os("GUESTHOUSE_QTEST_QEMU").unwrap())
            .arg("-L")
            .arg(std::env::var_os("GUESTHOUSE_QTEST_BIOS").unwrap())
            .args([
                "-nodefaults",
                "-nic",
                "none",
                "-audio",
                "none",
                "-display",
                "none",
                "-accel",
                "qtest",
                "-machine",
                "pc,pit=off",
                "-device",
                "qemu-xhci,id=xhci,p2=7,p3=7",
                "-qmp",
            ])
            .arg(format!("unix:{},server=on,wait=off", path.display()))
            .spawn()
            .unwrap(),
    );
    for _ in 0..100 {
        if path.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let manifest = EXTERNAL.replace("\"events\"", "\"virtual-media\"");
    agreed(&context, &machine, &manifest, None, &scratch);
    let mut host = Host::new(&context, machine);
    let plugin = connect(&context, "watcher");
    plugin.send(&plugin_hello_packet("watcher"), &[]).unwrap();
    assert!(matches!(heard(&mut host, &plugin), GuesthouseMessage::Hello(_)));
    // Building in the models, booting, granting permission and opening the
    // control link are all passive. Only media-open may create USB devices.
    let assert_idle = || {
        let peripherals = context
            .ask_monitor(
                None,
                &crate::monitor::Command::new("qom-list", serde_json::json!({"path":"/machine/peripheral"})),
            )
            .unwrap();
        let channels = context.ask_monitor(None, &crate::monitor::Command::bare("query-chardev")).unwrap();
        for list in [peripherals, channels] {
            for device in list["return"].as_array().unwrap() {
                for field in ["label", "name", "type"] {
                    let value = device[field].as_str().unwrap_or_default();
                    assert!(!value.starts_with("gh-media-") && !value.contains("guesthouse-usb-"), "{value}");
                }
            }
        }
    };
    assert_idle();
    let open = |host: &mut Host<'_>, kind, id| {
        let name = match kind {
            MediaKind::Mic => "Micrófono",
            MediaKind::Camera => "Vídeo",
        };
        plugin
            .send(&Request::MediaOpen { kind, name: name.into(), serial: format!("GH{id}") }.packet(id), &[])
            .unwrap();
        let (reply, mut fds) = answered(host, &plugin);
        assert!(reply.ok, "{reply:?}");
        let mut socket = UnixStream::from(fds.pop().unwrap());
        socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut byte = [0];
        socket.read_exact(&mut byte).unwrap();
        assert_eq!(byte, [b'0']);
        socket
    };
    // Both inputs must work together. Removing either one must leave the
    // other channel available until its owner disconnects.
    let mut camera = open(&mut host, MediaKind::Camera, 3);
    let mut mic = open(&mut host, MediaKind::Mic, 4);
    for (id, kind, socket) in [(5, MediaKind::Camera, &mut camera), (6, MediaKind::Mic, &mut mic)] {
        plugin.send(&Request::MediaClose { kind }.packet(id), &[]).unwrap();
        assert!(answered(&mut host, &plugin).0.ok);
        assert_eq!(socket.read(&mut [0]).unwrap(), 0);
        if kind == MediaKind::Camera {
            let channels =
                context.ask_monitor(None, &crate::monitor::Command::bare("query-chardev")).unwrap();
            let live = channels["return"].as_array().unwrap();
            assert!(live.iter().any(|c| c["label"] == "gh-media-audio"));
            assert!(!live.iter().any(|c| c["label"] == "gh-media-video"));
        }
    }
    // A crashed plugin can leave duplicated descriptors with its helpers.
    // Losing the control link must revoke both even if those copies survive.
    assert_idle();
    let mut mic_copy = open(&mut host, MediaKind::Mic, 7).try_clone().unwrap();
    let mut camera_copy = open(&mut host, MediaKind::Camera, 8).try_clone().unwrap();
    drop(plugin);
    host.turn(Duration::from_millis(10));
    assert_eq!(mic_copy.read(&mut [0]).unwrap(), 0);
    assert_eq!(camera_copy.read(&mut [0]).unwrap(), 0);
    assert_idle();
    host.end();
}
