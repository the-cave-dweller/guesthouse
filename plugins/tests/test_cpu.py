import json
import os
from pathlib import Path
import runpy
import socket
import tempfile
import threading
import unittest
from unittest.mock import patch

cpu = runpy.run_path(str(Path(__file__).resolve().parents[1] / "Windows/shared-cpu/bin/host"))


class CpuTests(unittest.TestCase):
    def test_physical_target_scans_allowed_siblings_and_checks_capacity(self):
        with tempfile.TemporaryDirectory() as temp, patch.object(os, "sched_getaffinity") as allowed:
            root = Path(temp)
            allowed.return_value = {1, 5, 9, 13}
            for n in allowed.return_value:
                folder = root / f"cpu{n}/topology"
                folder.mkdir(parents=True)
                (folder / "core_cpus_list").write_text("1,9" if n in (1, 9) else "5,13")
            target = cpu["physical_target"]
            self.assertEqual(target(2, root), "1,5")
            self.assertIsNone(target(3, root))
            self.assertIsNone(target(None, root))
            allowed.return_value = {5, 9, 13}
            self.assertEqual(target(1, root), "5,9")
            (root / "cpu9/topology/core_cpus_list").unlink()
            self.assertIsNone(target(1, root))

    def test_physical_start_and_return_to_startup(self):
        settings = {"placement": "Physical cores"}
        with patch.dict(cpu["run"].__globals__, cpu_count=lambda _: 2,
                        physical_target=lambda n: "0,1" if n == 2 else None), self.link() as conn:
            self.assertEqual(self.read(conn)["t"], "hello")
            def send(t, **kw):
                conn.sendall(json.dumps(dict(t=t, **kw)).encode())
            send("hello", v=1, plugin="shared-cpu", granted=["events","move-vcpus"],
                 machine=dict(id="test", os="windows"), settings=settings)
            self.assertEqual(self.read(conn)["t"], "subscribe")
            send("event", kind="start-finished")
            req = self.read(conn)
            self.assertEqual((req["t"], req["to"]), ("move-vcpus", "0,1"))
            send("answer", id=req["id"], ok=True)
            self.assertEqual(self.read(conn)["level"], "ok")
            send("settings", settings={"placement":"Startup"})
            req = self.read(conn)
            self.assertEqual((req["t"],req["to"]), ("move-vcpus","all"))
            send("answer", id=req["id"], ok=True)
            self.assertEqual(self.read(conn)["level"], "ok")
            send("revoked")
            self.worker.join(2)
            self.assertFalse(self.worker.is_alive())

    def test_discover_configured_count(self):
        with tempfile.TemporaryDirectory() as temp, patch.dict(os.environ, GUESTHOUSE_PROGRAM=temp):
            command = Path(temp) / "guesthouse-vm"
            command.touch(mode=0o700)
            for cores in (2, 4, 6, 8, 12, 16, 24, 32, 64):
                command.write_text("#!/bin/sh\ntest \"$*\" = 'show test --json' || exit 2\n"
                                   + "echo '" + json.dumps(dict(cores=str(cores), extra=True)) + "'\n")
                self.assertEqual(cpu["cpu_count"]("test"), cores)
            command.write_text("#!/bin/sh\necho '{}'\n")
            self.assertIsNone(cpu["cpu_count"]("test"))

    def test_hysteresis_and_no_cache(self):
        p = cpu["Preference"](({0, 2}, 2))
        total = busy = 0
        def sample(ticks):
            nonlocal total, busy
            total += 100
            busy += ticks
            return p.sample({0: (total, busy), 2: (total, busy)})
        for _ in range(8):
            self.assertEqual(sample(10), "Startup")
        self.assertEqual(sample(10), "Cache only")
        self.assertEqual(sample(90), "Cache only")
        self.assertEqual(sample(90), "Startup")
        self.assertEqual(cpu["Preference"](None).sample({}), "Startup")

    def test_live_switch_and_revocation(self):
        with self.link() as conn:
            self.assertEqual(self.read(conn)["t"], "hello")
            def send(t, **kw):
                conn.sendall(json.dumps(dict(t=t, **kw)).encode())
            send("hello", v=1, plugin="shared-cpu", granted=["events","move-vcpus"],
                 machine=dict(id="test", os="windows"), settings={"placement":"Startup"})
            self.assertEqual(self.read(conn)["t"], "subscribe")
            send("event", kind="start-finished")
            self.assertEqual(self.read(conn)["t"], "status")
            send("settings", settings={"placement":"Cache only"})
            req = self.read(conn)
            self.assertEqual((req["t"],req["to"]), ("move-vcpus","vcache"))
            send("answer", id=req["id"], ok=False)
            self.assertEqual(self.read(conn)["level"], "warn")
            send("revoked")
            self.worker.join(2)
            self.assertFalse(self.worker.is_alive())

    def read(self, conn):
        return json.loads(conn.recv(65536))

    def link(self):
        a, b = socket.socketpair(socket.AF_UNIX, socket.SOCK_SEQPACKET)
        a.settimeout(4)
        self.addCleanup(b.close)
        self.worker = threading.Thread(target=cpu["run"], args=(b,"test"), daemon=True)
        self.worker.start()
        return a


class BalancedTests(unittest.TestCase):
    def test_game_balancing_and_host_pressure(self):
        with patch.dict(cpu["Balance"].__init__.__globals__, physical_target=lambda n: "0,1,2,3"):
            policy = cpu["Balance"](2, ({0, 1}, 2))
        elapsed = active = guest = 0
        def step(focus, load=5, linux=0, psi=0, n=1):
            nonlocal elapsed, active, guest
            for _ in range(n):
                elapsed += 100
                active += load + linux
                guest += load
                policy.sample({i: (elapsed, active, guest) for i in range(4)}, focus, psi)
            return policy.mode
        self.assertEqual(step(False), "Physical cores")
        self.assertEqual(step(True), "Physical cores")
        self.assertEqual(step(True), "Cache only")
        self.assertEqual(step(False), "Cache only")
        self.assertEqual(step(False, n=2), "Physical cores")
        self.assertEqual(step(True, n=2), "Cache only")
        self.assertEqual(step(True, load=60, n=5), "Startup")
        self.assertEqual(step(True, n=11), "Startup")
        self.assertEqual(step(True), "Cache only")
        self.assertEqual(step(True, linux=50, n=3), "Startup")
        self.assertEqual(step(False, n=14), "Startup")
        self.assertEqual(step(False), "Physical cores")
        self.assertEqual(step(False, psi=10, n=3), "Startup")

    def test_large_game_restores_scheduler_freedom_without_changing_cpu_count(self):
        for layout in [None, ({0, 1, 2, 3}, 2)]:
            with patch.dict(cpu["Balance"].__init__.__globals__, physical_target=lambda n: "0,1,2,3"):
                policy = cpu["Balance"](4, layout)
            for sample in range(6):
                policy.sample({i: (sample * 100, sample * 10, sample * 9) for i in range(4)},
                              sample < 3, 0)
                if sample == 2:
                    self.assertEqual(policy.mode, "Startup")
            self.assertEqual(policy.mode, "Physical cores")

    def test_no_desktop_repacking_for_game_detection(self):
        import fcntl
        with tempfile.TemporaryDirectory() as tmp:
            notes = Path(tmp) / "run-1-notes"
            notes.mkdir()
            sock = str(notes / "plugins/shared-cpu.sock")
            with patch.dict(os.environ, GUESTHOUSE_PROGRAM=tmp, GUESTHOUSE_PLUGIN_SOCKET=sock), \
                    patch.object(cpu["subprocess"], "check_output") as cmd:
                self.assertFalse(cpu["game_focused"]("work", {"game.exe"}))
                with (notes / "app-windows-viewer.lock").open("wb") as lock:
                    self.assertFalse(cpu["has_window_viewer"]())
                    fcntl.flock(lock, fcntl.LOCK_EX)
                    self.assertTrue(cpu["has_window_viewer"]())
                cmd.assert_not_called()

    def test_games_use_exact_names_and_foreground_only(self):
        names = cpu["game_names"]("test.exe, Other game.EXE, x/y.exe, *.exe, x.exe.args")
        self.assertEqual(names, {"test.exe", "other game.exe"})
        with patch.dict(os.environ, GUESTHOUSE_PROGRAM="/tmp"), patch.object(cpu["subprocess"],"check_output") as cmd, patch.dict(cpu["game_focused"].__globals__, has_window_viewer=lambda: True):
            for exe, focus, popup, expected in (("TEST.exe",True,False,True),("test.exe",False,False,False),
                    ("test.exe",True,True,False),("test.exe.exe",True,False,False)):
                cmd.return_value=json.dumps(dict(cells=[dict(exe=exe, focus=focus, popup=popup, state="shown")]))
                self.assertEqual(cpu["game_focused"]("test",names),expected)
            cmd.reset_mock()
            self.assertFalse(cpu["game_focused"]("test",set()))
            cmd.assert_not_called()
