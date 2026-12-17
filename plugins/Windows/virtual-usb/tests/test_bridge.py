"""Control packets and synthetic media channels. No device discovery or capture."""
import json
from pathlib import Path
import socket
import sys
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bin"))
import bridge
from sources import Source


HELLO = {"t": "hello", "plugin": "virtual-usb", "v": 1, "granted": ["virtual-media"],
         "settings": {"devices": False}, "machine": {"id": "demo", "os": "windows", "name": "Demo"}}
MIC = Source("a" * 32, "Árbol microphone", "mic", "428019", "microphone-binding")
CAMERA = Source("b" * 32, "Studio camera", "camera", "109829", "camera-binding")


class FakeStream:
    def __init__(self, sock, source):
        self.sock = sock
        self.source = source
        self.active = self.started = False
        self.error = None

    def start(self):
        self.started = True

    def interrupt(self):
        self.sock.shutdown(socket.SHUT_RDWR)

    def stop(self):
        self.sock.close()


class BridgeTest(unittest.TestCase):
    def test_manifest_fits_host_catalogue_and_requests_media_only(self):
        path = Path(__file__).resolve().parents[1] / "plugin.toml"
        manifest = path.read_text()
        self.assertIn('capabilities = ["virtual-media"]', manifest)
        description, = [line for line in manifest.splitlines() if line.startswith("description = ")]
        self.assertLessEqual(len(description.split('"')[1]), 160)

    def setUp(self):
        self.peer, self.link = self.pair(socket.SOCK_SEQPACKET)
        self.link.setblocking(False)
        self.bridge = bridge.Bridge(self.link, "demo")
        self.bridge.panel = Mock()
        self.addCleanup(self.bridge.stop)
        self.stream = self.enterContext(patch.object(bridge, "Stream", side_effect=FakeStream))
        self.discover = self.enterContext(patch.object(bridge.sources, "discover", return_value=[MIC, CAMERA]))

    def pair(self, kind=socket.SOCK_STREAM):
        a, b = socket.socketpair(socket.AF_UNIX, kind)
        for sock in (a, b):
            self.addCleanup(sock.close)
            sock.settimeout(1)
        return a, b

    def send(self, msg, *channels):
        socket.send_fds(self.peer, [json.dumps(msg).encode()], [sock.fileno() for sock in channels])
        for sock in channels:
            sock.close()

    def next(self):
        return json.loads(self.peer.recv(65536))

    def hello(self):
        self.send(HELLO)
        self.assertEqual(self.bridge.hello(), "Demo")
        self.assertEqual(self.next(), {"t": "hello", "v": 1, "plugin": "virtual-usb"})

    def answer_open(self, request_id):
        peer, fd = self.pair()
        self.send({"t": "answer", "ok": True, "id": request_id, "fds": 1}, fd)
        self.bridge.read()
        return peer

    def test_only_machine_specific_windows_grant_and_boolean_button_accepted(self):
        self.bridge.connect_source(MIC)
        self.assertFalse(self.bridge.pending)
        for bad in ({"plugin": "other"}, {"v": True}, {"granted": ["events"]},
                    {"granted": ["virtual-media", "usb-devices"]},
                    {"granted": "non-virtual-media"}, {"machine": {"id": "other", "os": "windows"}},
                    {"machine": {"id": "demo", "os": "macos"}}, {"settings": {"devices": 1}}):
            with self.subTest(bad=bad):
                self.send({**HELLO, **bad})
                with self.assertRaises((PermissionError, ValueError)):
                    self.bridge.hello()
                self.assertIsNone(self.bridge.button)
                self.next()
        self.bridge.panel.show_picker.assert_not_called()
        self.stream.assert_not_called()

    def test_never_probe_unselected_or_open_unverified_source(self):
        self.hello()
        self.bridge.connect_source(Source("a" * 32, "Device", "mic", "123"))
        self.bridge.connect_source(Source("untrusted", "Device", "mic", "123", "verified"))
        self.assertFalse(self.bridge.pending)
        self.bridge.next_probe = 0
        self.bridge.check()
        self.discover.assert_not_called()

    def test_lost_idle_and_active_endpoints_are_detached_together(self):
        self.hello()
        self.bridge.connect_source(MIC)
        self.bridge.connect_source(CAMERA)
        self.next()
        self.next()
        mic = self.answer_open(1)
        cam = self.answer_open(2)
        self.bridge.streams["camera"].active = True
        self.discover.return_value = [Source(MIC.key, MIC.name, MIC.kind, MIC.target, "other-session")]
        self.bridge.next_probe = 0
        self.bridge.check_sources()
        self.bridge.probe[0].result(timeout=2)
        self.bridge.check()
        self.assertEqual(mic.recv(1), b"")
        self.assertEqual(cam.recv(1), b"")
        self.assertFalse(self.bridge.streams)
        self.assertEqual(self.next(), {"t": "media-close", "kind": "mic", "id": 3})
        self.assertEqual(self.next(), {"t": "media-close", "kind": "camera", "id": 4})
        self.assertEqual(self.next()["level"], "warn")
        self.discover.assert_called_once()

    def test_old_probe_cannot_cancel_a_new_selection(self):
        self.hello()
        self.bridge.connect_source(MIC)
        self.next()
        self.answer_open(1)
        self.discover.return_value = []
        self.bridge.next_probe = 0
        self.bridge.check_sources()
        self.bridge.probe[0].result(timeout=2)
        self.bridge.disconnect_source("mic")
        self.next()
        self.send({"t": "answer", "id": 2, "ok": True})
        self.bridge.read()
        self.bridge.connect_source(MIC)
        self.next()
        self.answer_open(3)
        self.bridge.check()
        self.assertIn("mic", self.bridge.streams)
        self.assertEqual(self.next()["level"], "ok")

    def test_spurious_wakeup_and_button_changes_only(self):
        self.hello()
        self.bridge.read()
        for pressed in (False, True, True, False):
            self.send({"t": "settings", "settings": {"devices": pressed}})
            self.bridge.read()
        self.assertEqual(self.bridge.panel.show_picker.call_count, 2)
        self.assertFalse(self.bridge.pending)
        self.stream.assert_not_called()

    def test_open_out_of_order_disconnect_and_stream_error(self):
        self.hello()
        self.bridge.connect_source(MIC)
        self.bridge.connect_source(MIC)
        self.bridge.connect_source(CAMERA)
        self.assertEqual(self.next(), {"t": "media-open", "name": MIC.name, "kind": "mic",
                                       "id": 1, "serial": "GHmic" + MIC.key})
        self.assertEqual(self.next()["kind"], "camera")
        self.stream.assert_not_called()
        cam = self.answer_open(2)
        mic = self.answer_open(1)
        stream = self.bridge.streams["mic"]
        self.assertTrue(stream.started)
        self.assertFalse(stream.sock.get_inheritable())
        self.assertEqual(stream.source, MIC)
        stream.active = True
        self.bridge.check()
        self.assertEqual(self.next()["level"], "ok")
        self.bridge.panel.update_state.assert_called_with("mic", MIC, "active", "")
        self.bridge.check()  # No duplicate status packet on each timer tick.
        self.bridge.disconnect_source("camera")
        self.assertEqual(cam.recv(1), b"")
        self.assertEqual(self.next(), {"t": "media-close", "kind": "camera", "id": 3})
        self.send({"t": "answer", "id": 3, "ok": True})
        self.bridge.read()
        stream.error = "Device disappeared"
        self.bridge.check()
        self.assertEqual(mic.recv(1), b"")
        self.assertEqual(self.next(), {"t": "media-close", "kind": "mic", "id": 4})
        self.assertEqual(self.next()["level"], "warn")
        self.bridge.panel.update_state.assert_called_with("mic", None, "error", stream.error)
        self.send({"t": "answer", "id": 4, "ok": False})
        with self.assertRaises(ConnectionError):
            self.bridge.read()

    def test_cancel_before_answer_closes_late_channel_without_arming(self):
        self.hello()
        self.bridge.connect_source(MIC)
        self.next()
        self.bridge.disconnect_source("mic")
        self.bridge.connect_source(MIC)
        channel = self.answer_open(1)
        self.assertEqual(channel.recv(1), b"")
        self.stream.assert_not_called()
        self.assertEqual(self.next(), {"t": "media-close", "kind": "mic", "id": 2})
        self.send({"t": "answer", "id": 2, "ok": True})
        self.bridge.read()
        self.bridge.connect_source(MIC)
        self.assertEqual(self.next()["id"], 3)
        self.send({"t": "answer", "id": 3, "ok": False, "error": "Unavailable"})
        self.bridge.read()
        self.bridge.panel.update_state.assert_called_with("mic", None, "error", "Unavailable")
        self.assertFalse(self.bridge.streams)

    def test_late_response_cannot_start_capture_between_timer_ticks(self):
        self.hello()
        with patch.object(bridge.time, "monotonic", return_value=0):
            self.bridge.connect_source(MIC)
        self.next()
        with patch.object(bridge.time, "monotonic", return_value=13):
            with self.assertRaises(TimeoutError):
                self.bridge.check()
            with self.assertRaises(TimeoutError):
                self.answer_open(1)
        self.stream.assert_not_called()

    def test_invalid_answer_discards_every_received_descriptor(self):
        self.hello()
        self.bridge.connect_source(MIC)
        self.next()
        base = {"t": "answer", "id": 1, "ok": True, "fds": 1}
        for bad in ({"id": True}, {"id": 2}, {"ok": 1}, {"ok": False}, {"fds": True},
                    {"fds": 0}, {"t": "settings"}, {"fds": 3}):
            with self.subTest(bad=bad):
                pairs = [self.pair() for _ in range(3 if bad == {"fds": 3} else 1)]
                self.send({**base, **bad}, *(fd for _, fd in pairs))
                with self.assertRaises((ValueError, ConnectionError)):
                    self.bridge.read()
                for peer, _ in pairs:
                    self.assertEqual(peer.recv(1), b"")
        seq, fd = self.pair(socket.SOCK_SEQPACKET)
        self.send(base, fd)
        with self.assertRaises(ValueError):
            self.bridge.read()
        self.assertEqual(seq.recv(1), b"")
        self.send(base)
        with self.assertRaises(ValueError):
            self.bridge.read()
        self.send({**base, "fds": 0})
        with self.assertRaises(ConnectionError):
            self.bridge.read()
        self.stream.assert_not_called()

    def test_control_backpressure_never_leaves_fake_pending_open(self):
        self.hello()
        self.link.setsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF, 2048)
        with self.assertRaises(BlockingIOError):
            for _ in range(1000):
                self.link.send(b"x" * 256)
        with self.assertRaises(BlockingIOError):
            self.bridge.connect_source(MIC)
        self.assertFalse(self.bridge.pending)

    def test_revocation_empties_all_grants_and_closes_channels(self):
        self.hello()
        self.bridge.connect_source(CAMERA)
        self.next()
        channel = self.answer_open(1)
        self.bridge.connect_source(MIC)
        self.next()
        self.send({"t": "revoked", "capability": "virtual-media"})
        with self.assertRaises(bridge.SessionEnded):
            self.bridge.read()
        self.bridge.stop()
        self.assertEqual(channel.recv(1), b"")
        self.assertEqual(self.peer.recv(1), b"")
        self.assertFalse(self.bridge.pending)
        self.assertFalse(self.bridge.states)
        self.assertFalse(self.bridge.streams)
        self.bridge.connect_source(MIC)
        self.assertFalse(self.bridge.pending)
