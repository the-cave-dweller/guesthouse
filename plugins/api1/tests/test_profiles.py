# SPDX-License-Identifier: GPL-2.0-or-later
"""Exercise the plugin boundary with a simulated Windows session and provider."""
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import runpy
import socket
import tempfile
import time
import unittest


host = runpy.run_path(str(Path(__file__).resolve().parents[2] / "Windows/spatial-game-depth/bin/host"))


class Profiles(unittest.TestCase):
    def test_sign_in_profiles_and_cleanup(self):
        with tempfile.TemporaryDirectory() as tmp, ThreadPoolExecutor(1) as pool:
            root = Path(tmp)
            server, client = socket.socketpair(socket.AF_UNIX, socket.SOCK_SEQPACKET)
            server.settimeout(6)
            client.settimeout(4)
            with server, client:
                worker = pool.submit(host["serve"], server, root, "test")

                def send(**fields):
                    client.sendall(json.dumps(fields).encode())

                def read(kind):
                    reply = json.loads(client.recv(65536))
                    self.assertEqual(reply["t"], kind)
                    return reply

                hello = read("hello")
                self.assertEqual(hello, dict(t="hello", v=1, plugin="spatial-game-depth"))
                send(**hello, machine=dict(id="test", os="windows"), granted=["events"],
                     settings=dict(games="Race.exe", videos="Film.exe", provider=True, follow_fullscreen=True))
                self.assertIn("signed-in", read("subscribe")["kinds"])
                self.assertFalse(list(root.iterdir()))
                send(t="event", kind="signed-in")
                self.assertEqual(read("status")["level"], "ok")
                maps = root / "spatialhub-vm.test.@maps"
                route = root / "spatialhub-vm.test.@screen.follow"
                provider = root / "spatialhub-vm.test.race.provider"
                self.assertTrue(provider.is_file())
                watch = (maps / "@watch").read_text().splitlines()
                self.assertEqual(set(watch[1:]), {"D race", "V film"})
                token = watch[0].split()[1]

                def switch(source, expected):
                    for seq in range(20):
                        (maps / "@fullscreen").write_text(f"VHF1 {token} {seq} {source}\n")
                        time.sleep(0.12)
                        if route.read_text().strip() == expected:
                            return
                    self.fail(f"Profile did not change to {expected}")

                switch("123 race", "route=G 123 race")
                switch("0 film", "route=V 0 film")
                send(t="event", kind="nobody-signed-in")
                read("status")
                for marker in [provider, route, maps / "@watch"]:
                    self.assertFalse(marker.exists())
                send(t="revoked")
                worker.result(timeout=2)
