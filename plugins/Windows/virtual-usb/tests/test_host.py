"""Exercise the plugin entry point in an isolated Qt process with no desktop or capture."""
import importlib.util
import json
import os
from pathlib import Path
import runpy
import socket
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import Mock

BIN = Path(__file__).resolve().parents[1] / "bin"


def offscreen():
    sys.path.insert(0, str(BIN))
    import panel
    import stream

    class Picker(panel.Panel):
        def _finish_scan(self):
            super()._finish_scan()
            if self.future is None:
                select, button, _ = self.rows["camera"]
                if self.current["camera"][0] is None:
                    select.setCurrentIndex(0)
                button.click()

    source = panel.sources.Source("a" * 32, "Demo camera", "camera", "80", "binding")
    panel.sources.discover = Mock(return_value=[source])
    panel.sources.revalidate = Mock(return_value=None)
    stream._capture = Mock(side_effect=AssertionError("No capture in host tests"))
    panel.QSystemTrayIcon = Mock()
    panel.Panel = Picker
    runpy.run_path(str(BIN / "host"), run_name="__main__")
    panel.sources.revalidate.assert_not_called()
    stream._capture.assert_not_called()


@unittest.skipUnless(importlib.util.find_spec("PySide6"), "PySide6 is not installed")
class HostTest(unittest.TestCase):
    def setUp(self):
        home = self.enterContext(tempfile.TemporaryDirectory())
        address = str(Path(home) / "demo.sock")
        listener = self.enterContext(socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET))
        listener.bind(address)
        listener.listen(1)
        listener.settimeout(5)
        env = {"PATH": os.defpath, "HOME": home, "XDG_RUNTIME_DIR": home,
               "PIPEWIRE_REMOTE": "absent", "DBUS_SESSION_BUS_ADDRESS": "unix:path=" + home + "/absent",
               "QT_QPA_PLATFORM": "offscreen", "QT_QPA_PLATFORMTHEME": "generic",
               "GUESTHOUSE_PLUGIN_SOCKET": address, "GUESTHOUSE_MACHINE": "demo"}
        self.child = subprocess.Popen([sys.executable, "-B", __file__, "--offscreen"], env=env,
                                      stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                      stderr=subprocess.PIPE)
        self.addCleanup(self.reap)
        self.link = self.enterContext(listener.accept()[0])
        self.link.settimeout(3)
        self.assertEqual(self.packet(), {"t": "hello", "v": 1, "plugin": "virtual-usb"})
        self.send({"t": "hello", "v": 1, "plugin": "virtual-usb", "granted": ["virtual-media"],
                   "settings": {"devices": False}, "machine": {"id": "demo", "os": "windows"}})
        self.assertEqual(self.packet()["level"], "ok")

    def reap(self):
        if self.child.poll() is None:
            self.child.kill()
        self.child.communicate()

    def send(self, message, *sockets):
        socket.send_fds(self.link, [json.dumps(message).encode()], [sock.fileno() for sock in sockets])

    def packet(self):
        return json.loads(self.link.recv(65536))

    def press(self, pressed):
        self.send({"t": "settings", "settings": {"devices": pressed}})
        while (packet := self.packet())["t"] == "status":
            pass
        self.assertEqual(packet["kind"], "camera")
        return packet

    def share(self):
        request = self.press(True)
        self.assertEqual(request["t"], "media-open")
        peer, media = socket.socketpair()
        self.enterContext(peer)
        peer.settimeout(3)
        peer.sendall(b"0")
        with media:
            self.send({"t": "answer", "id": request["id"], "ok": True, "fds": 1}, media)
        while (status := self.packet())["text"] == "camera connecting":
            pass
        self.assertEqual(status["text"], "camera ready")
        return peer

    def assert_exit(self, expected_error=""):
        _, log = self.child.communicate(timeout=5)
        text = log.decode(errors="replace")
        self.assertEqual(self.child.returncode, 0, text)
        self.assertNotIn("Traceback", text)
        if expected_error:
            self.assertIn("Virtual USB link stopped " + expected_error, text)
        else:
            self.assertNotIn("Virtual USB link stopped", text)

    def test_qt_button_callbacks_and_revocation(self):
        first = self.share()
        request = self.press(False)
        self.assertEqual(request["t"], "media-close")
        self.assertEqual(first.recv(1), b"")
        self.send({"t": "answer", "id": request["id"], "ok": True})
        # Wait for a status tick. The host intentionally coalesces identical
        # status text across quick disconnect/reconnect cycles.
        self.assertIn("No sources shared", self.packet()["text"])
        second = self.share()
        self.send({"t": "revoked", "capability": "virtual-media"})
        self.assertEqual(second.recv(1), b"")
        self.assert_exit()

    def test_invalid_answer_stops_already_connected_stream(self):
        channel = self.share()
        self.send({"t": "answer", "id": 0, "ok": True})
        self.assertEqual(channel.recv(1), b"")
        self.assert_exit("ValueError")

    def test_host_link_eof_releases_all_devices(self):
        channel = self.share()
        self.link.close()
        self.assertEqual(channel.recv(1), b"")
        self.assert_exit()


if __name__ == "__main__":
    if sys.argv[1:] == ["--offscreen"]:
        offscreen()
    else:
        unittest.main()
