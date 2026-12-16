"""Use a disposable image and a fake plugin socket. Never contact a machine."""
import json
import os
from pathlib import Path
import runpy
import socket
import subprocess
import tempfile
from threading import Thread
from types import SimpleNamespace
import unittest
from unittest.mock import patch

HOST = Path(__file__).resolve().parents[1] / "Windows/dynamic-storage/bin/host"
module = runpy.run_path(str(HOST))
sample, Ledger = module["sample"], module["Ledger"]
MIB = 1 << 20


class DiskTests(unittest.TestCase):
    def setUp(self):
        root = tempfile.TemporaryDirectory()
        self.addCleanup(root.cleanup)
        self.file = Path(root.name) / "system image"
        self.file.write_bytes(b"unchanged")
        self.report = dict(path=str(self.file), capacity=4096 * MIB, snapshots=1)

    def test_volume_is_the_one_holding_the_image(self):
        for size, fallback in [(4096, 512), (0, 1024)]:
            fs = SimpleNamespace(f_frsize=size, f_bsize=fallback, f_bavail=500)
            with patch("os.statvfs", return_value=fs) as volume:
                _, allocated, free = sample(self.report)
                volume.assert_called_once_with(self.file)
                self.assertEqual(allocated, self.file.stat().st_blocks * 512)
                self.assertEqual(free, 500 * (size or fallback))
        with patch("os.statvfs", side_effect=OSError):
            self.assertIsNone(sample(self.report)[2])

    def test_reject_symlinks_and_special_files(self):
        other = self.file.with_name("link")
        other.symlink_to(self.file)
        for path in (other, self.file.parent, Path("/dev/null"), Path("relative")):
            with self.assertRaises(ValueError):
                sample(dict(self.report, path=str(path)))

    def test_highlight_accumulated_movement_only_on_the_same_image(self):
        ledger = Ledger()

        def row(used, ino=1, snaps=1, free=0):
            return ledger.describe(((0, ino, 4096 * MIB, snaps), used, free), 64 * MIB)[1]

        self.assertNotIn("change", row(0))
        self.assertNotIn("change", row(32 * MIB, free=1024 * MIB))
        self.assertIn("up 64 MiB", row(64 * MIB))
        self.assertIn("down 64 MiB", row(0))
        self.assertNotIn("change", row(128 * MIB, snaps=2))
        self.assertNotIn("change", row(0, ino=2, snaps=2))
        self.assertNotIn("change", row(None, ino=2, snaps=2))
        self.assertNotIn("change", row(256 * MIB, ino=2, snaps=2))

    def start(self):
        client, server = socket.socketpair(socket.AF_UNIX, socket.SOCK_SEQPACKET)
        server.settimeout(2)
        self.addCleanup(server.close)
        self.addCleanup(client.close)
        self.addCleanup(patch.stopall)
        patch.dict(os.environ, GUESTHOUSE_MACHINE="test").start()

        def report(command, **kwargs):
            return json.dumps(self.report).encode()

        self.calls = patch.object(subprocess, "check_output", side_effect=report).start()
        worker = Thread(target=module["serve"], args=(client,), daemon=True)
        worker.start()
        self.send = lambda **msg: server.sendall(json.dumps(msg).encode())
        self.read = lambda: json.loads(server.recv(65536))
        self.assertEqual(self.read(), dict(t="hello", plugin="dynamic-storage", v=1))
        return worker

    def hello(self, machine="test"):
        self.send(t="hello", v=1, plugin="dynamic-storage", machine=dict(id=machine, os="windows"),
                  granted=["events"], settings=dict(optimize=True))

    def test_wrong_machine_never_reaches_helper(self):
        worker = self.start()
        self.hello("other")
        self.assertEqual(self.read()["level"], "warn")
        worker.join(2)
        self.assertFalse(worker.is_alive())
        self.calls.assert_not_called()

    def test_only_a_fresh_button_press_in_a_live_session_can_open_windows(self):
        worker = self.start()
        self.hello()
        self.assertEqual(self.read()["t"], "subscribe")
        self.send(t="event", kind="signed-in")
        self.assertIn("Snapshots 1", self.read()["text"])
        self.assertEqual([a.args[0][-1] for a in self.calls.call_args_list], ["report"])
        self.send(t="settings", settings=dict(optimize=False))
        self.send(t="event", kind="guest-restarting")
        self.assertIn("Waiting", self.read()["text"])
        self.send(t="settings", settings=dict(optimize=True))
        self.assertEqual(self.read()["level"], "warn")
        self.send(t="revoked")
        worker.join(2)
        self.assertFalse(worker.is_alive())
        self.assertEqual([a.args[0][-1] for a in self.calls.call_args_list].count("optimize"), 1)
        self.assertEqual(self.file.read_bytes(), b"unchanged")
