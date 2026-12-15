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
