"""Check per-machine routing and user actions without a running VM."""
import json
from pathlib import Path
import runpy
import subprocess
import unittest
from unittest.mock import patch

run = runpy.run_path(str(Path(__file__).resolve().parents[1] / "bin/host"))["run"]
INITIAL = dict(automatic=False, check=False, apply=False, restore=False)
HELLO = dict(t="hello", v=1, plugin="rtx-frame-generation", granted=["events"],
             machine={"id": "demo", "os": "windows"}, settings=INITIAL)


def event(kind):
    return dict(t="event", kind=kind)


def change(**overrides):
    return dict(t="settings", settings={**INITIAL, **overrides})


class Link:
    def __init__(self, incoming):
        self.incoming = iter(incoming)
        self.sent = []

    def sendall(self, raw):
        self.sent.append(json.loads(raw))

    def recv(self, _size):
        message = next(self.incoming, None)
        return json.dumps(message).encode() if message else b""


class Companion(unittest.TestCase):
    def simulate(self, *messages, hello=HELLO, machine="demo"):
        link = Link([hello, *messages])
        with patch.object(subprocess, "run", return_value=subprocess.CompletedProcess([], 0, "OK Done")) as invoke:
            run(link, machine)
        for request in invoke.call_args_list:
            self.assertEqual(request.args[0][:2], [run.__globals__["TOOL"], "demo"])
        self.sent = link.sent
        return [request.args[0][2] for request in invoke.call_args_list]

    def test_wrong_target(self):
        for machine in ("another", "../demo", ""):
            self.assertEqual(self.simulate(event("signed-in"), change(apply=True), machine=machine), [])
        for change_hello in (dict(machine={"id": "demo", "os": "macos"}), dict(granted=[]),
                             dict(v=9), dict(plugin="other")):
            self.assertEqual(self.simulate(event("signed-in"), change(apply=True),
                                           hello={**HELLO, **change_hello}), [])

    def test_manual(self):
        self.assertEqual(self.simulate(event("signed-in"), change(check=True),
                                       change(check=True, apply=True),
                                       change(check=True, apply=True, restore=True)),
                         ["check", "apply", "restore"])

    def test_sign_in(self):
        auto = {**HELLO, "settings": {**INITIAL, "automatic": True}}
        for reset in ("nobody-signed-in", "guest-restarting"):
            self.assertEqual(self.simulate(event("signed-in"), event("signed-in"),
                                           event(reset), event("signed-in"), hello=auto), ["apply", "apply"])

    def test_off_until_next_sign_in(self):
        self.assertEqual(self.simulate(event("signed-in"), change(automatic=True),
                                       change(automatic=True, restore=True)), [])
        self.assertIn("Turn off automatic", self.sent[-1]["text"])

    def test_stopping(self):
        for ending in (event("stopped"), event("stopping"), {"t": "revoked"}, dict(t="answer", ok=False)):
            self.assertEqual(self.simulate(event("signed-in"), ending, change(apply=True)), [])

    def test_no_user(self):
        self.assertEqual(self.simulate(change(apply=True)), [])
        self.assertIn("Sign in", self.sent[-1]["text"])


if __name__ == "__main__":
    unittest.main()
