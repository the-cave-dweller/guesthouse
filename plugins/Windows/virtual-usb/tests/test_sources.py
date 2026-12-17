"""Synthetic PipeWire graph and kernel devices. Never inspect host hardware."""
import copy
from dataclasses import replace
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bin"))
import sources


def attrs(path, **items):
    path.mkdir(parents=True, exist_ok=True)
    for key, value in items.items():
        (path / key).write_text(str(value) + "\n")
    return path


def link(path, target):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.symlink_to(target)


def obj(index, kind, props=None, **info):
    return {"id": index, "type": "PipeWire:Interface:" + kind, "info": dict(info, props=props or {})}


class Selection(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.sys = self.root / "sys"
        self.proc = self.root / "proc"
        for p in (patch.multiple(sources, _SYS=self.sys, _PROC=self.proc, _BIN=self.root),
                  patch.dict(os.environ, {}, clear=True)):
            p.start()
            self.addCleanup(p.stop)
        fake = patch.object(sources.subprocess, "run")
        self.dump = fake.start()
        self.addCleanup(fake.stop)
        self.dump.side_effect = lambda *a, **kw: subprocess.CompletedProcess(
            a, 0, stdout=json.dumps(self.graph).encode())
        self.usb = self.sys / "bus/usb/devices"
        self.ctrl = self.pci("0000:00:14.0", "xhci_hcd")
        attrs(self.ctrl, **{"class": "0x0c0330"})
        self.pair = self.add_usb("1-5", "1234:ab01", product="Desk Hub", bNumInterfaces=0)
        self.dev = self.add_usb("1-5.2", "1234:5678", product="Desk AV", serial="PRIVATE123", bNumInterfaces=2)
        self.cam = self.interface(0, "0e", "uvcvideo")
        self.snd = self.interface(1, "01", "snd-usb-audio")
        self.video = attrs(self.cam / "video4linux/video7", index=0)
        link(self.sys / "class/video4linux/video7", self.video)
        self.audio(self.snd)
        self.graph = [obj(0, "Core", name="pipewire-0", cookie=111)]
        for client in (1, 2):
            self.graph.append(obj(client, "Client", {"pipewire.sec.pid": 42, "pipewire.sec.uid": os.getuid()}))
        link(self.proc / "42/exe", attrs(self.root / "wireplumber"))
        for api, media, path in [("alsa", "Audio", self.sound), ("v4l2", "Video", self.video)]:
            device = len(self.graph)
            d = {"media.class": media + "/Device", "device.api": api, "client.id": 1,
                 "object.serial": 100 + device, "device.enum.api": "udev", "device.bus": "usb",
                 "device.vendor.id": "0x1234", "device.product.id": "0x5678",
                 "device.serial": "PRIVATE123", "device.sysfs.path": "/" + str(path.relative_to(self.sys))}
            n = {"media.class": media + "/Source", "device.api": api, "client.id": 2,
                 "object.serial": 101 + device, "device.id": device}
            if api == "alsa":
                d.update({"api.alsa.card": 2, "alsa.driver_name": "snd_usb_audio"})
                n.update({"api.alsa.pcm.card": 2, "alsa.card": 2, "alsa.device": 0, "card.profile.device": 0,
                          "node.name": "alsa_input.usb-PRIVATE123", "api.alsa.pcm.stream": "capture",
                          "factory.name": "api.alsa.pcm.source", "alsa.driver_name": "snd_usb_audio"})
                self.mic, self.card = n, d
            else:
                d.update({"api.v4l2.path": "/dev/video7", "api.v4l2.cap.driver": "uvcvideo",
                          "device.capabilities": ":capture:"})
                n.update(d, **{"media.class": "Video/Source", "client.id": 2, "node.name": "v4l2_input.1",
                               "object.serial": 101 + device, "media.role": "Camera", "factory.name": "api.v4l2.source"})
                self.camera, self.uvc = n, d
            route = {"name": "analog-input-mic", "direction": "Input", "device": 0, "available": "unknown"}
            self.graph.append(obj(device, "Device", d, params={"Route": [route]}))
            fmt = {"mediaType": media.lower(), "mediaSubtype": "raw"}
            self.graph.append(obj(device + 1, "Node", n, state="suspended", params={"EnumFormat": [fmt]}))

    def pci(self, name, driver):
        path = attrs(self.sys / "devices/pci0000:00" / name)
        link(self.sys / "bus/pci/devices" / name, path)
        link(path / "driver", attrs(self.sys / "bus/pci/drivers" / driver))
        return path

    def add_usb(self, name, pair, **extra):
        parent = (self.usb / name.rsplit(".", 1)[0]).resolve() if "." in name else self.ctrl / ("usb" + name[0])
        node = attrs(parent / name, idVendor=pair[:4], idProduct=pair[5:], **extra)
        link(self.usb / name, node)
        return node

    def interface(self, i, code, driver):
        path = attrs(self.dev / f"{self.dev.name}:1.{i}", bInterfaceClass=code)
        link(path / "driver", attrs(self.sys / "bus/usb/drivers" / driver))
        return path

    def audio(self, parent):
        self.sound = attrs(parent / "sound/card2")
        for node in (self.sound, attrs(self.sound / "pcmC2D0c")):
            link(self.sys / "class/sound" / node.name, node)

    def kinds(self):
        return [s.kind for s in sources.discover()]

    def test_exact_serial_private_stable_identity(self):
        camera, mic = sources.discover()
        self.assertEqual((camera.kind, camera.target), ("camera", "106"))
        self.assertEqual((mic.kind, mic.target), ("mic", "104"))
        self.assertNotEqual(camera.key, mic.key)
        for source in (camera, mic):
            self.assertRegex(source.key, "^[a-f0-9]{32}$")
            self.assertNotIn("PRIVATE123", repr(source))
            self.assertNotIn("video7", repr(source))
            self.assertEqual(source, sources.revalidate(source))
        self.mic["object.serial"] = 666
        self.assertIsNone(sources.revalidate(mic))
        self.assertEqual(mic.key, sources.discover()[1].key)
        self.assertEqual(self.dump.call_args.args, (["pw-dump"],))
        self.assertLessEqual(self.dump.call_args.kwargs["timeout"], 2)

    def test_reject_restarted_session_change_of_device_and_forged_source(self):
        camera = sources.discover()[0]
        self.graph[0]["info"]["cookie"] = 222
        self.assertIsNone(sources.revalidate(camera))
        self.graph[0]["info"]["cookie"] = 111
        self.assertIsNone(sources.revalidate(replace(camera, _binding="")))
        attrs(self.dev, serial="NEWDEVICE")
        self.assertIsNone(sources.revalidate(camera))
        self.assertNotEqual(camera.key, sources.discover()[0].key)

    def test_disconnected_endpoint_and_sysfs_mismatch(self):
        camera, mic = sources.discover()
        (self.sys / "class/sound/pcmC2D0c").unlink()
        self.assertIsNone(sources.revalidate(mic))
        self.uvc["device.sysfs.path"] = self.card["device.sysfs.path"]
        self.assertIsNone(sources.revalidate(camera))
        self.assertEqual(self.kinds(), [])

    def test_tracking_device_hidden_even_when_graph_calls_it_a_webcam(self):
        attrs(self.dev, idVendor="04E8", idProduct="20D7")
        for node in (self.camera, self.uvc, self.card):
            node.update({"device.vendor.id": "0x04e8", "device.product.id": "0x20d7"})
        self.assertEqual(self.kinds(), [])

    def test_independent_siblings_allowed_but_protected_hub_blocks_descendants(self):
        self.add_usb("1-3", "04e8:20d7")
        self.assertEqual(self.kinds(), ["camera", "mic"])
        self.add_usb("1-5.3", "2222:3333")
        sibling = self.add_usb("1-5.3.4", "354b:0116")
        self.assertEqual(self.kinds(), ["camera", "mic"])
        attrs(sibling, idVendor="2222", idProduct="3333")
        self.assertEqual(self.kinds(), ["camera", "mic"])
        attrs(self.pair, product="Odyssey G90XF")
        self.assertEqual(self.kinds(), [])

    def test_dual_bus_protected_hub_excludes_its_verified_peer_only(self):
        protected = self.add_usb("2-3", "1234:5678", product="Spatial Hub", bDeviceClass="09")
        self.assertEqual(self.kinds(), ["camera", "mic"])
        port = attrs(self.ctrl / "usb2/port3")
        peer = attrs(self.ctrl / "usb1/port5")
        link(protected / "port", port)
        link(port / "peer", peer)
        self.assertEqual(self.kinds(), ["camera", "mic"])
        link(peer / "device", self.pair)
        self.assertEqual(self.kinds(), [])

    def test_all_tracking_models_and_manufacturer_exclude_descendants(self):
        sibling = self.pair
        for pair in ("04e8:20d7", "354b:0116", "354b:0118",
                     "04f2:b70c", "04f2:b779", "04f2:b7f4"):
            with self.subTest(pair=pair):
                attrs(sibling, idVendor=pair[:4], idProduct=pair[5:])
                self.assertEqual(self.kinds(), [])
        attrs(sibling, idVendor="2222", manufacturer="Spatial Hub")
        self.assertEqual(self.kinds(), [])
        attrs(sibling, manufacturer="Other")
        self.camera["node.description"] = "Eye Tracking Camera"
        self.assertEqual(self.kinds(), ["mic"])

    def test_shared_raw_capture_is_allowed_but_never_reconfigured(self):
        info = self.graph[6]["info"]
        info["state"] = "running"
        info["params"]["Format"] = [{"mediaType": "video", "mediaSubtype": "raw"}]
        self.graph += [obj(7, "Node", {"media.class": "Stream/Input/Video"}),
                       obj(8, "Link", {"link.output.node": 6, "link.input.node": 7})]
        self.assertEqual(self.kinds(), ["camera", "mic"])
        for props in (self.camera, self.uvc, self.graph[7]["info"]["props"]):
            with patch.dict(props, {"node.exclusive": "true"}):
                self.assertEqual(self.kinds(), ["mic"])
        self.graph[8]["info"] = {"output-node-id": 6, "input-node-id": 7}
        self.assertEqual(self.kinds(), ["camera", "mic"])
        info["params"]["Format"][0]["mediaSubtype"] = "mjpg"
        self.assertEqual(self.kinds(), ["mic"])

    def test_never_switch_bluetooth_profiles_or_take_an_exclusive_microphone(self):
        for props, change in ((self.card, {"device.bus": "bluetooth"}),
                              (self.mic, {"device.api": "bluez5"}),
                              (self.mic, {"node.exclusive": True}),
                              (self.card, {"device.exclusive": 1})):
            with patch.dict(props, change):
                self.assertEqual(self.kinds(), ["camera"])

    def test_scaler_and_incomplete_usb_inventory_fail_closed(self):
        sibling = self.add_usb("1-5.4", "1234:5678")
        (sibling / "idProduct").unlink()
        self.assertEqual(self.kinds(), [])
        attrs(sibling, idProduct="5678")
        link(self.sys / "class/scsi_generic/sg0/device", attrs(sibling / "host0/target", vendor="GCREADER"))
        self.assertEqual(self.kinds(), ["camera", "mic"])
        link(self.sys / "class/scsi_generic/sg1/device", attrs(self.dev / "host0/target", vendor="GCREADER"))
        self.assertEqual(self.kinds(), [])

    def test_unlabelled_gamepad_with_usb_audio_and_known_controller(self):
        attrs(self.dev, bNumInterfaces=3)
        self.assertEqual(self.kinds(), [])
        self.interface(2, "03", "usbhid")
        self.assertEqual(self.kinds(), [])
        attrs(self.dev / f"{self.dev.name}:1.2", bInterfaceClass="ff")
        self.assertEqual(self.kinds(), [])
        attrs(self.dev / f"{self.dev.name}:1.2", bInterfaceClass="01")
        attrs(self.dev, product="DualSense Wireless Controller")
        self.assertEqual(self.kinds(), [])

    def add_control(self, driver="hid-generic"):
        attrs(self.dev, bNumInterfaces=3)
        interface = self.interface(2, "03", "usbhid")
        attrs(interface, bInterfaceProtocol="00", bInterfaceSubClass="00")
        hid = attrs(interface / "0003:1234:5678.1234")
        link(hid / "driver", attrs(self.sys / "bus/hid/drivers" / driver))
        return hid

    def terminals(self, *types):
        device = bytes((18, 1)) + bytes(15) + bytes((1,))
        audio = bytes((9, 4, 0, 0, 0, 1, 1, 0, 0))
        terminal = b"".join(bytes((12, 0x24, 2, i)) + t.to_bytes(2, "little") + bytes(6)
                            for i, t in enumerate(types, 1))
        (self.dev / "descriptors").write_bytes(device + audio + terminal)

    def test_camera_button_or_volume_accepted_gamepad_and_keyboard_rejected(self):
        hid = self.add_control()
        caps = attrs(hid / "input/input123/capabilities", ev="13", abs=0, rel=0,
                     key="100000 0 4000000000000 0")  # camera and volume down
        self.assertEqual(self.kinds(), ["camera", "mic"])
        for flag in ({"key": "400000000"}, {"abs": "1"}, {"rel": "1"},
                     {"ev": "1b"}, {"key": "1000000000000 0 0 0 0"}):
            before = {k: sources._read(caps / k) for k in flag}
            attrs(caps, **flag)
            self.assertEqual(self.kinds(), [])
            attrs(caps, **before)
        attrs(hid.parent, bInterfaceProtocol="01")
        self.assertEqual(self.kinds(), [])

    def test_independent_headset_cannot_hide_joystick_or_mixed_terminals(self):
        hid = self.add_control("dedicated-audio-driver")
        route = self.graph[3]["info"]["params"]["Route"][0]
        route["name"] = "analog-input"
        self.add_usb("1-5.7", "04e8:20d7")
        self.assertEqual(self.kinds(), [])
        self.terminals(0x0201, 0x0201, 0x0101)
        self.assertEqual(self.kinds(), ["camera", "mic"])
        self.terminals(0x0201, 0x0603)
        self.assertEqual(self.kinds(), [])
        self.terminals(0x0201)
        attrs(hid / "input/input0/capabilities", ev="b", abs="3f", rel=0, key="1 0 0 0 0")
        self.assertEqual(self.kinds(), [])

    def test_generic_or_absent_usb_route_needs_only_verified_microphone_terminals(self):
        route = self.graph[3]["info"]["params"].pop("Route")[0]
        self.assertEqual(self.kinds(), ["camera"])
        self.terminals(0x0201, 0x0101)
        self.assertEqual(self.kinds(), ["camera", "mic"])
        self.terminals(0x0101)
        self.assertEqual(self.kinds(), ["camera"])
        (self.dev / "descriptors").write_bytes(bytes((18, 1)) + bytes(15) + bytes((1, 0)))
        self.assertEqual(self.kinds(), ["camera"])
        route["name"] = "analog-input-headset-mic"
        self.graph[3]["info"]["params"]["Route"] = [route]
        self.assertEqual(self.kinds(), ["camera", "mic"])

    def test_pci_usb_controller_identified_by_class_not_driver_name(self):
        (self.ctrl / "driver").unlink()
        link(self.ctrl / "driver", attrs(self.sys / "bus/pci/drivers/another-xhci-variant"))
        self.assertEqual(self.kinds(), ["camera", "mic"])
        attrs(self.ctrl, **{"class": "0x030000"})
        self.assertEqual(self.kinds(), [])

    def test_no_monitor_virtual_stream_or_mismatched_alsa(self):
        for key, value in (("media.class", "Audio/Sink"), ("node.name", "alsa_input.usb.monitor"),
                           ("node.virtual", "true"), ("stream.capture.sink", True),
                           ("factory.name", "api.alsa.pcm.sink"), ("api.alsa.pcm.stream", "playback"),
                           ("alsa.driver_name", "snd_aloop"), ("alsa.card", 9), ("alsa.device", 1)):
            with self.subTest(key=key), patch.dict(self.mic, {key: value}):
                self.assertEqual(self.kinds(), ["camera"])
        route = self.graph[3]["info"]["params"]["Route"][0]
        for change in ({"name": "analog-input-linein"}, {"available": "no"}, {"device": 2}):
            with self.subTest(change=change), patch.dict(route, change):
                self.assertEqual(self.kinds(), ["camera"])

    def test_raw_and_mjpeg_camera_with_matching_kernel_driver(self):
        for key, value in (("api.v4l2.path", "/dev/video8"), ("api.v4l2.path", "/dev/../video7"),
                           ("api.v4l2.cap.driver", "v4l2loopback"), ("media.role", "Screen"),
                           ("device.vendor.id", "0x9999"), ("object.serial", "@DEFAULT_SOURCE@")):
            with self.subTest(key=key), patch.dict(self.camera, {key: value}):
                self.assertEqual(self.kinds(), ["mic"])
        self.graph[6]["info"]["params"]["EnumFormat"][0]["mediaSubtype"] = "mjpg"
        with patch.object(sources, "_jpeg_available", return_value=False):
            self.assertEqual(self.kinds(), ["mic"])
        self.addCleanup(sources._jpeg_available.cache_clear)
        self.assertEqual(sources.discover()[0].encoding, "mjpg")
        self.graph[6]["info"]["params"]["EnumFormat"][0]["mediaSubtype"] = "h264"
        self.assertEqual(self.kinds(), ["mic"])

    def test_unbranded_uvc_and_microphone_are_identified_by_capability(self):
        attrs(self.dev, idVendor="cdef", idProduct="1902", product="", manufacturer="")
        for node in (self.camera, self.uvc, self.card):
            node.update({"device.vendor.id": "0xcdef", "device.product.id": "0x1902"})
        camera, mic = sources.discover()
        self.assertEqual((camera.name, mic.name), ("USB camera", "USB microphone"))

    def test_laptop_camera_on_a_physical_pci_video_controller(self):
        link_path = self.sys / "class/video4linux/video7"
        link_path.unlink()
        pci = attrs(self.pci("0000:00:04.1", "image-capture"), vendor="0x1234",
                    device="0x1919", **{"class": "0x048000"})
        video = attrs(pci / "video4linux/video7", index=0)
        link(link_path, video)
        for node in (self.camera, self.uvc):
            node.update({"device.bus": "pci", "device.vendor.id": "0x1234",
                         "device.product.id": "0x1919", "api.v4l2.cap.driver": "image-capture",
                         "device.sysfs.path": "/" + str(video.relative_to(self.sys))})
        self.assertEqual(sources.discover()[0].name, "Built-in camera")
        attrs(pci, **{"class": "0x0c0300"})
        self.assertEqual(self.kinds(), ["mic"])

    def test_libcamera_requires_traceable_device_numbers_and_excludes_monitor(self):
        number = os.makedev(81, 7)
        attrs(self.video, dev="81:7")
        link(self.sys / "dev/char/81:7", self.video)
        self.uvc.clear()
        self.uvc.update({"device.api": "libcamera", "object.serial": 105, "client.id": 1,
                         "media.class": "Video/Device", "api.libcamera.path": "camera-platform.7",
                         "device.devids": f"[ {number}, ]"})
        self.camera.clear()
        self.camera.update({"media.class": "Video/Source", "client.id": 2, "device.id": 5,
                            "node.name": "libcamera_input.sensor", "factory.name": "api.libcamera.source",
                            "object.serial": 106})
        self.assertEqual(self.kinds(), ["camera", "mic"])
        for value in ("[]", [number, 0], [number, number + 1], [2**63], ["invalid"]):
            with self.subTest(value=value), patch.dict(self.uvc, {"device.devids": value}):
                self.assertEqual(self.kinds(), ["mic"])
        self.add_usb("1-5.6", "04e8:20d7")
        self.assertEqual(self.kinds(), ["camera", "mic"])
        attrs(self.dev, idVendor="04e8", idProduct="20d7")
        self.assertEqual(self.kinds(), [])

    def test_headset_requires_current_direct_capture_profile_and_safe_adapter(self):
        adapter = self.add_usb("1-6", "1122:1234")
        interface = attrs(adapter / "1-6:1.0", bInterfaceClass="e0")
        link(interface / "driver", attrs(self.sys / "bus/usb/drivers/btusb"))
        link(self.sys / "class/bluetooth/hci0", attrs(interface / "bluetooth/hci0"))
        address = "C0:FF:EE:22:33:44"
        self.card.clear()
        self.card.update({"device.api": "bluez5", "device.bus": "bluetooth", "object.serial": 33,
                          "client.id": 1, "media.class": "Audio/Device", "device.form-factor": "headset",
                          "api.bluez5.address": address, "api.bluez5.class": "0x240404",
                          "api.bluez5.path": "/org/bluez/hci0/dev_C0_FF_EE_22_33_44",
                          "api.bluez5.connection": "connected"})
        profile = {"name": "headset-head-unit-msbc"}
        self.graph[3]["info"]["params"] = {"Profile": [profile]}
        self.mic.clear()
        self.mic.update({"media.class": "Audio/Source", "client.id": 2, "device.id": 3,
                         "factory.name": "api.bluez5.sco.source", "api.bluez5.address": address,
                         "node.name": "bluez_input.C0_FF_EE_22_33_44.0", "object.serial": 34,
                         "api.bluez5.profile": "headset-head-unit"})
        source = sources.discover()[1]
        self.assertEqual(source.name, "Bluetooth microphone")
        self.assertNotIn(address, repr(source))
        for item, change in ((self.mic, {"api.bluez5.internal": True}),
                             (self.mic, {"factory.name": "loopback"}),
                             (self.mic, {"api.bluez5.profile": "a2dp-source"}),
                             (profile, {"name": "a2dp-sink"}),
                             (self.card, {"api.bluez5.class": "0x250508"}),
                             (self.card, {"api.bluez5.connection": "disconnected"}),
                             (self.card, {"api.bluez5.path": "/org/bluez/hci1/not_a_device"})):
            with self.subTest(change=change), patch.dict(item, change):
                self.assertIsNone(sources.revalidate(source))
        attrs(adapter, idVendor="04E8", idProduct="20D7")
        self.assertEqual(self.kinds(), ["camera"])

    def test_platform_microphone_requires_firmware_enumeration(self):
        for file in (self.sys / "class/sound").iterdir():
            file.unlink()
        soc = attrs(self.sys / "devices/platform/dmic")
        link(self.sys / "bus/platform/devices/dmic", soc)
        link(soc / "driver", attrs(self.sys / "bus/platform/drivers/audio"))
        self.audio(soc)
        self.card.update({"device.bus": "platform", "device.form-factor": "internal",
                          "device.sysfs.path": "/" + str(self.sound.relative_to(self.sys)),
                          "alsa.driver_name": "snd_soc_audio"})
        self.mic.update({"alsa.driver_name": "snd_soc_audio", "node.name": "alsa_input.platform-test"})
        self.assertEqual(self.kinds(), ["camera"])
        link(soc / "firmware_node", attrs(self.sys / "firmware/test"))
        self.assertEqual(sources.discover()[1].name, "Built-in microphone")

    def test_untrusted_client_and_failed_node(self):
        self.graph[6]["info"]["state"] = "error"
        self.assertEqual(self.kinds(), ["mic"])
        self.graph[2]["info"]["props"]["pipewire.sec.pid"] = 15
        link(self.proc / "15/exe", attrs(self.root / "untrusted/wireplumber"))
        self.assertEqual(self.kinds(), [])

    def test_ambiguous_identity_and_target(self):
        self.graph.append(obj(7, "Node", {"media.class": "Video/Sink", "node.name": "106"}))
        self.assertEqual(self.kinds(), ["mic"])
        self.graph[-1] = copy.deepcopy(self.graph[4])
        self.graph[-1]["id"] = 7
        self.graph[-1]["info"]["props"]["object.serial"] = 999
        self.assertEqual(self.kinds(), ["camera"])

    def test_integrated_pci_microphone_requires_physical_audio_controller(self):
        for file in (self.sys / "class/sound").iterdir():
            file.unlink()
        pci = attrs(self.pci("0000:00:1f.3", "snd_hda_intel"), vendor="0x8086",
                    device="0x1234", **{"class": "0x040300"})
        self.audio(pci)
        self.card.update({"device.bus": "pci", "device.form-factor": "internal",
                          "device.sysfs.path": "/" + str(self.sound.relative_to(self.sys)),
                          "device.vendor.id": "0x8086", "device.product.id": "0x1234",
                          "device.product.name": "High Definition Audio Controller",
                          "alsa.driver_name": "snd_hda_intel"})
        self.mic.update({"alsa.driver_name": "snd_hda_intel", "node.name": "alsa_input.pci-test"})
        self.assertEqual(self.kinds(), ["camera", "mic"])
        attrs(pci, **{"class": "0x030000"})
        self.assertEqual(self.kinds(), ["camera"])

    def test_missing_malformed_or_remote_graph_never_falls_back(self):
        with patch.dict(os.environ, {"PIPEWIRE_REMOTE": "elsewhere"}):
            self.assertEqual(sources.discover(), [])
            self.dump.assert_not_called()
        for error in (FileNotFoundError(), subprocess.TimeoutExpired(["pw-dump"], 2),
                      subprocess.CalledProcessError(1, ["pw-dump"])):
            self.dump.side_effect = error
            self.assertEqual(sources.discover(), [])
        self.dump.side_effect = None
        for output in (b"{", b"null", b"[]", b"[{}]"):
            self.dump.return_value.stdout = output
            self.assertEqual(sources.discover(), [])


if __name__ == "__main__":
    unittest.main()
