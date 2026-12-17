#!/usr/bin/env python3
"""The example plugin's program against a stand-in Guesthouse, which sends what the plugin link's golden
files in shared/plugins hold, and pack.sh with a stand-in cargo.

    python3 plugins/example/tests/test_example.py
"""

import hashlib
import json
import os
import socket
import subprocess
import tempfile
import unittest
from pathlib import Path

EXAMPLE = Path(__file__).resolve().parents[1]
REPO = EXAMPLE.parents[1]
PROGRAM = EXAMPLE / "bin" / "example"
GOLDEN = REPO / "shared" / "plugins" / "tests" / "golden"
WAIT = 10


def goldens(file, kind):
    """Each message of this type in one of the link's golden files."""
    lines = [line.partition(" ") for line in (GOLDEN / file).read_text().splitlines()]
    return [json.loads(text) for name, _, text in lines if name == kind]


def golden(file, kind):
    return goldens(file, kind)[0]


def packet(message):
    return json.dumps(message, separators=(",", ":")).encode()


class Guesthouse:
    """Guesthouse's end of the plugin's socket, with the plugin's program started as Guesthouse starts it."""

    def __init__(self, folder):
        path = os.path.join(folder, "example.sock")
        self.listener = socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET)
        self.listener.bind(path)
        self.listener.listen(1)
        self.listener.settimeout(WAIT)
        environment = dict(
            os.environ, GUESTHOUSE_PLUGIN_SOCKET=path, GUESTHOUSE_PLUGIN="example", GUESTHOUSE_MACHINE="games"
        )
        self.program = subprocess.Popen(
            [str(PROGRAM)],
            cwd=EXAMPLE,
            env=environment,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
        )
        self.link, _ = self.listener.accept()
        self.link.settimeout(WAIT)
        self.statuses = []

    def send(self, message, fds=()):
        socket.send_fds(self.link, [packet(message)], list(fds))

    def next(self, kind):
        """The next message of this type. The status lines on the way are kept in `statuses`."""
        while True:
            message = json.loads(self.link.recv(64 * 1024))
            if message["t"] == "status":
                self.statuses.append((message["level"], message["text"]))
            if message["t"] == kind:
                return message

    def status_saying(self, words):
        while not any(words in text for _, text in self.statuses):
            self.next("status")
        return next(status for status in self.statuses if words in status[1])

    def hello(self, **changes):
        hello = golden("from-guesthouse.txt", "hello")
        hello.update(plugin="example", settings={"greeting": "Hello from this PC"}, **changes)
        self.send(hello)

    def end(self):
        """Closes the link, as Guesthouse does when the machine stops, and what the program said."""
        self.link.close()
        self.listener.close()
        output, _ = self.program.communicate(timeout=WAIT)
        return self.program.returncode, output


def read_line(port):
    line = b""
    while not line.endswith(b"\n"):
        line += port.recv(4096)
    return line


class Program(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.guesthouse = Guesthouse(self.folder.name)

    def tearDown(self):
        if self.guesthouse.program.poll() is None:
            self.guesthouse.program.kill()
            self.guesthouse.program.communicate()
        self.folder.cleanup()

    def test_it_says_each_event_and_the_guest_sends_its_greeting_back(self):
        guesthouse = self.guesthouse
        hello = golden("from-plugin.txt", "hello")
        hello["plugin"] = "example"
        self.assertEqual(guesthouse.next("hello"), hello)
        guesthouse.hello()
        subscribe = guesthouse.next("subscribe")
        self.assertIn("start-finished", subscribe["kinds"])
        self.assertIn("stopped", subscribe["kinds"])
        guesthouse.send({"t": "answer", "id": subscribe["id"], "ok": True})
        asked = guesthouse.next("guest-port")
        self.assertEqual(asked["name"], "echo")
        ours, theirs = socket.socketpair()
        ours.settimeout(WAIT)
        guesthouse.send({"t": "answer", "id": asked["id"], "ok": True, "fds": 1}, [theirs.fileno()])
        theirs.close()
        with ours:
            # As the service in the guest does.
            line = read_line(ours)
            self.assertEqual(line, b"Hello from this PC\n")
            ours.sendall(line)
            level, text = guesthouse.status_saying("sent back")
            self.assertEqual((level, text), ("ok", "The guest's service sent back: Hello from this PC"))
            for event in goldens("from-guesthouse.txt", "event"):
                guesthouse.send(event)
            guesthouse.send({"t": "settings", "settings": {"greeting": "Bye"}})
            line = read_line(ours)
            self.assertEqual(line, b"Bye\n")
            ours.sendall(line)
            self.assertEqual(guesthouse.status_saying(": Bye")[0], "ok")
        code, output = guesthouse.end()
        self.assertEqual(code, 0, output)
        self.assertIn("Linked to Games, a windows machine, with events, guest-port.", output)
        self.assertIn("Event: start-finished\n", output)
        self.assertIn("Event: stopped (Windows shut down.)\n", output)
        self.assertIn("The greeting is now: Bye\n", output)

    def test_a_port_it_is_refused_is_said_in_its_status(self):
        guesthouse = self.guesthouse
        guesthouse.next("hello")
        guesthouse.hello(granted=["guest-port"])
        asked = guesthouse.next("guest-port")
        self.assertEqual(asked["id"], 1, "it subscribes only when it may")
        refusal = golden("from-guesthouse.txt", "answer")
        refusal.update(id=asked["id"], ok=False, error="The plugin's QEMU has no port for it yet.")
        guesthouse.send(refusal)
        self.assertEqual(guesthouse.status_saying("QEMU")[0], "warn")
        code, output = guesthouse.end()
        self.assertEqual(code, 0, output)
        self.assertIn("No guest port: The plugin's QEMU has no port for it yet.", output)

    def test_a_guesthouse_that_speaks_another_version_ends_it(self):
        guesthouse = self.guesthouse
        guesthouse.next("hello")
        guesthouse.hello(v=2)
        self.assertEqual(guesthouse.program.wait(timeout=WAIT), 1)
        _, output = guesthouse.end()
        self.assertIn("version 2 of the plugin link", output)


STAND_IN_CARGO = """#!/bin/sh
echo "$@" >"$CARGO_TARGET_DIR/asked"
mkdir -p "$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release"
printf 'MZ, a stand-in for the service' >"$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release/example-echo.exe"
"""


class Pack(unittest.TestCase):
    def test_the_plugin_it_makes_has_the_service_and_its_sha256(self):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            (folder / "tools").mkdir()
            (folder / "target").mkdir()
            cargo = folder / "tools" / "cargo"
            cargo.write_text(STAND_IN_CARGO)
            cargo.chmod(0o755)
            path = f"{folder / 'tools'}:{os.environ['PATH']}"
            environment = dict(os.environ, PATH=path, CARGO_TARGET_DIR=str(folder / "target"))
            printed = subprocess.run(
                ["sh", str(EXAMPLE / "pack.sh"), str(folder / "out")],
                env=environment,
                check=True,
                capture_output=True,
                text=True,
            ).stdout
            plugin = folder / "out" / "example"
            self.assertEqual(printed, f"{plugin}\n")
            asked = (folder / "target" / "asked").read_text()
            self.assertIn("--target x86_64-pc-windows-gnu -p guesthouse-example-echo", asked)
            service = plugin / "guest" / "windows" / "bin" / "example-echo.exe"
            digest = hashlib.sha256(service.read_bytes()).hexdigest()
            wanted = (EXAMPLE / "plugin.toml").read_text().replace("0" * 64, digest)
            self.assertEqual((plugin / "plugin.toml").read_text(), wanted)
            self.assertEqual((plugin / "bin" / "example").read_bytes(), PROGRAM.read_bytes())
            self.assertTrue(os.access(plugin / "bin" / "example", os.X_OK))
            self.assertEqual((plugin / "LICENSE").read_bytes(), (EXAMPLE / "LICENSE").read_bytes())
            self.assertEqual(
                sorted(path.name for path in plugin.iterdir()), ["LICENSE", "bin", "guest", "plugin.toml"]
            )


if __name__ == "__main__":
    unittest.main()
