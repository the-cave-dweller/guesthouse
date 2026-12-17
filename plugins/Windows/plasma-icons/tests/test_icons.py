import base64
import importlib.machinery
import json
import os
from pathlib import Path
import socket
import struct
import sys
import tempfile
import threading
import tomllib
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "bin"))
import theme

host = importlib.machinery.SourceFileLoader("icon_host", str(ROOT / "bin/host"))
spec = importlib.util.spec_from_loader(host.name, host)
module = importlib.util.module_from_spec(spec)
host.exec_module(module)


class Theme(unittest.TestCase):
    def test_exact_icons_only(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder) / "example"
            (root / "places").mkdir(parents=True)
            (root / "index.theme").write_text("""[Icon Theme]
Name=Example
Directories=places

[places]
Size=48
Type=Scalable
MinSize=16
MaxSize=256
Context=Places
""")
            for name, color in (("folder", "red"), ("folder-pictures", "green"), ("folder-videos", "red")):
                (root / "places" / (name + ".svg")).write_text(
                    '<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48">'
                    f'<circle cx="24" cy="24" r="14" fill="{color}"/></svg>')
            os.environ["QT_QPA_PLATFORM"] = "offscreen"
            icons = theme.collect("example", [folder])
            self.assertEqual(set(icons), {"folder", "pictures"})
            self.assertEqual(theme.collect("absent", [folder]), {})
            self.assertEqual(icons["folder"], base64.b64decode(json.loads(theme.encode(icons))["folder"]))
            for data in icons.values():
                self.assertEqual(struct.unpack_from("<HHH", data), (0, 1, len(theme.SIZES)))
                for i, size in enumerate(theme.SIZES):
                    x, y, _, _, _, bits, length, offset = struct.unpack_from("<BBBBHHII", data, 6 + i*16)
                    self.assertEqual((x, y, bits), (size % 256, size % 256, 32))
                    png = data[offset:offset + length]
                    self.assertEqual(png[:8], b"\x89PNG\r\n\x1a\n")
                    self.assertEqual(struct.unpack_from(">II", png, 16), (size, size))

    def test_path_not_accepted_as_theme(self):
        with tempfile.TemporaryDirectory() as folder:
            config = Path(folder) / "kdeglobals"
            config.write_text("[Icons]\nTheme=../other\n")
            self.assertEqual(theme.active_theme(config), "")
            config.write_text("[Icons]\nTheme=Breeze Dark\n")
            self.assertEqual(theme.active_theme(config), "Breeze Dark")

    def test_settings(self):
        manifest = tomllib.loads((ROOT / "plugin.toml").read_text())
        self.assertEqual(manifest["target"], "windows")
        self.assertEqual(manifest["capabilities"], ["events"])
        self.assertFalse(manifest["setting"][0]["default"])
        self.assertEqual(manifest["setting"][0]["key"], "sync_icons")
        self.assertLessEqual(len(manifest["description"]), 160)


class Lifecycle(unittest.TestCase):
    def setUp(self):
        active = mock.patch.object(module, "active_theme", return_value="first")
        self.active = active.start()
        self.addCleanup(active.stop)
        render = mock.patch.object(module, "render", return_value=b'{"folder":"abc"}')
        self.render = render.start()
        self.addCleanup(render.stop)

    def test_follow_refresh_and_restore(self):
        s = module.Session("one")
        s.send = mock.Mock(side_effect=["active", "active", "active", "restored"])
        s.tick(False, True, 0)
        s.tick(True, False, 1)
        self.assertFalse(s.send.called)
        s.tick(True, True, 2)
        s.tick(True, True, 3)
        s.tick(True, True, 35)
        self.active.return_value = "second"
        s.tick(True, True, 36)
        s.tick(False, True, 37)
        s.restore()
        self.assertEqual([c.args[0] for c in s.send.call_args_list], ["start", "renew", "start", "restore"])

    def test_no_match_removes_existing_theme(self):
        s = module.Session("one")
        s.send = mock.Mock(side_effect=["active", "restored"])
        s.tick(True, True, 0)
        self.active.return_value = "missing"
        self.render.return_value = b"{}"
        self.assertEqual(s.tick(True, True, 1)[0], "warn")
        self.assertEqual([c.args[0] for c in s.send.call_args_list], ["start", "restore"])

    def test_disappearing_worker_restarts(self):
        s = module.Session("one")
        s.send = mock.Mock(side_effect=["active", "absent", "active"])
        s.tick(True, True, 0)
        s.tick(True, True, 40)
        self.assertEqual([c.args[0] for c in s.send.call_args_list], ["start", "renew", "start"])

    def test_link_disconnect_and_switch(self):
        for disable in [False, True]:
            a, b = socket.socketpair(socket.AF_UNIX, socket.SOCK_SEQPACKET)
            with a, b, mock.patch.dict(os.environ, GUESTHOUSE_MACHINE="one"), mock.patch.object(
                    module.Session, "send", side_effect=["active", "restored"]) as calls:
                b.settimeout(2)
                loop = threading.Thread(target=module.serve, args=(a,))
                loop.start()
                self.assertEqual(json.loads(b.recv(4096))["t"], "hello")
                def send(**fields):
                    b.sendall(json.dumps(fields).encode())
                send(t="hello", v=1, plugin="plasma-icons", machine=dict(id="one", os="windows"),
                     settings=dict(sync_icons=True), granted=["events"])
                self.assertEqual(json.loads(b.recv(4096))["t"], "subscribe")
                self.assertIn("sign-in", json.loads(b.recv(4096))["text"])
                send(t="event", kind="signed-in")
                self.assertIn("matching", json.loads(b.recv(4096))["text"])
                if disable:
                    send(t="settings", settings=dict(sync_icons=False))
                    self.assertEqual(json.loads(b.recv(4096))["text"], "Using Windows icons.")
                b.shutdown(socket.SHUT_RDWR)
                loop.join(timeout=2)
                self.assertFalse(loop.is_alive())
                self.assertEqual([c.args[0] for c in calls.call_args_list], ["start", "restore"])


if __name__ == "__main__":
    unittest.main()
