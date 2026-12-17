"""Exercise the Mac companion without pinning a live virtual machine."""
import json
import os
from pathlib import Path
import runpy
import socket
import subprocess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

HOST = Path(__file__).resolve().parents[1] / "mac-cores/bin/host"
plugin = runpy.run_path(str(HOST))
GRANTS = ["events", "move-vcpus", "schedule-vcpus"]
DEFAULTS = {"placement": "Startup", "policy": "Follow Linux"}


class Policy(unittest.TestCase):
    def test_pressure_must_persist_in_both_directions(self):
        balance = plugin["Balance"]()
        for wait in [90, 80, 4, 8, 8]:
            self.assertFalse(balance.sample("Linux", wait))
        self.assertTrue(balance.sample("Linux", 8))
        for wait in [0] * 14 + [2] + [0] * 14:
            self.assertTrue(balance.sample("Linux", wait))
        self.assertFalse(balance.sample("Linux", 0))

    def test_external_scheduler_and_lost_readings_release_batch(self):
        for owner, wait in [("sched_ext scx_test", 80), ("Linux", None), ("Unknown scheduler", 9)]:
            balance = plugin["Balance"]()
            for _ in range(3):
                balance.sample("Linux", 20)
            self.assertTrue(balance.background)
            self.assertFalse(balance.sample(owner, wait))
            self.assertFalse(balance.sample("Linux", 20))

    def test_live_scheduler_names_and_transitions(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            self.assertEqual(plugin["scheduler"](root), "Linux")
            for state in ["enabling", "disabling", "enabled"]:
                (root / "state").write_text(state)
                self.assertEqual(plugin["scheduler"](root), "sched_ext")
            (root / "root").mkdir()
            (root / "root/ops").write_text("scx_test\n")
            self.assertEqual(plugin["scheduler"](root), "sched_ext scx_test")
            (root / "state").write_text("disabled")
            self.assertEqual(plugin["scheduler"](root), "Linux")

    def test_pressure_uses_some_and_ignores_invalid_counters(self):
        with TemporaryDirectory() as folder:
            path = Path(folder) / "cpu"
            self.assertIsNone(plugin["pressure"](path))
            for bad in ["nan", "-1", "101", "bad"]:
                path.write_text("some avg10=" + bad)
                self.assertIsNone(plugin["pressure"](path))
            path.write_text("full avg10=0.0\nsome total=13 avg10=8.50\n")
            self.assertEqual(plugin["pressure"](path), 8.5)

    def test_physical_cores_respect_cpuset_and_do_not_count_smt_twice(self):
        with TemporaryDirectory() as folder, patch.object(os, "sched_getaffinity", return_value={1, 4, 5, 6}):
            root = Path(folder)
            for cpu, siblings in [(1, "1,5"), (4, "0,4"), (5, "1,5"), (6, "2,6")]:
                topology = root / f"cpu{cpu}/topology"
                topology.mkdir(parents=True)
                (topology / "core_cpus_list").write_text(siblings)
            self.assertIsNone(plugin["physical_target"](4, root))
            self.assertIsNone(plugin["physical_target"](None, root))
            self.assertEqual(plugin["physical_target"](3, root), "1,4,6")


class Companion(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        path = str(Path(folder.name) / "plugin.sock")
        with socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET) as server:
            server.bind(path)
            server.settimeout(4)
            server.listen()
            env = {"PATH": os.environ["PATH"], "GUESTHOUSE_MACHINE": "test-mac",
                   "GUESTHOUSE_PLUGIN_SOCKET": path}
            self.child = subprocess.Popen([str(HOST)], env=env)
            self.addCleanup(self.child.wait, 3)
            self.addCleanup(self.child.terminate)
            self.link, _ = server.accept()
        self.addCleanup(self.link.close)
        self.link.settimeout(4)
        self.assertEqual(self.read(), {"t": "hello", "v": 1, "plugin": "mac-cores"})

    def send(self, t, **fields):
        self.link.sendall(json.dumps(dict(t=t, **fields)).encode())

    def read(self):
        return json.loads(self.link.recv(65536))

    def hello(self, settings=DEFAULTS, os_name="macos", grants=GRANTS):
        self.send("hello", v=1, plugin="mac-cores", machine={"id": "test-mac", "os": os_name},
                  settings=settings, granted=grants)

    def start(self, **settings):
        self.hello(dict(DEFAULTS, **settings))
        self.assertEqual(self.read()["t"], "subscribe")
        self.send("answer", id=1, ok=True)
        self.send("event", kind="start-finished")

    def test_windows_cannot_run_this_plugin(self):
        self.hello(os_name="windows")
        self.assertEqual(self.link.recv(64), b"")

    def test_missing_grant_stops_before_subscribing(self):
        self.hello(grants=GRANTS[:-1])
        self.assertEqual(self.link.recv(64), b"")

    def test_startup_does_not_repin_and_revocation_ends_the_link(self):
        self.start()
        self.assertEqual(self.read()["t"], "status")
        self.send("revoked", capability="schedule-vcpus")
        self.assertEqual(self.link.recv(64), b"")
        self.assertEqual(self.child.wait(2), 0)

    def test_replacement_ignores_stale_answers_and_waits_for_new_start(self):
        self.start(policy="Background")
        first = self.read()
        self.assertEqual(first, {"t": "schedule-vcpus", "id": 2, "background": True})
        self.send("event", kind="qemu-replaced")
        self.send("answer", id=2, ok=True)
        self.send("settings", settings=dict(DEFAULTS, policy="Normal"))
        self.send("event", kind="start-finished")
        self.assertEqual(self.read()["t"], "status")
        self.send("event", kind="stopping")
        self.assertEqual(self.link.recv(64), b"")

    def test_new_settings_survive_an_inflight_answer(self):
        self.start(policy="Background")
        request = self.read()
        self.send("settings", settings=dict(DEFAULTS, policy="Normal"))
        self.send("answer", id=request["id"], ok=True)
        self.assertEqual(self.read(), {"t": "schedule-vcpus", "id": 3, "background": False})
        self.send("answer", id=3, ok=True)
        self.assertIn("Default scheduling", self.read()["text"])

    def test_refused_manual_placement_reports_a_warning(self):
        self.start(placement="Cache only", policy="Normal")
        self.assertEqual(self.read(), {"t": "move-vcpus", "id": 2, "to": "vcache"})
        self.send("answer", id=2, ok=False)
        self.assertEqual(self.read()["level"], "warn")
        self.send("settings", settings=dict(DEFAULTS, policy="Normal"))
        self.assertEqual(self.read()["level"], "ok")


if __name__ == "__main__":
    unittest.main()
