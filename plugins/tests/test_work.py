"""Exercise both companions without signing in, starting apps or opening devices."""
import json
from pathlib import Path
import runpy
import socket
import subprocess
import tempfile
import threading
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1] / "Windows"
work = runpy.run_path(str(ROOT / "work-apps/bin/host"))
desk = runpy.run_path(str(ROOT / "desk-devices/bin/host"))


class WorkTests(unittest.TestCase):
    def test_selection_is_per_machine_and_can_be_forgotten(self):
        with tempfile.TemporaryDirectory() as folder:
            file = Path(folder) / "a.json"
            work["save"](file, {"id": "Word"})
            self.assertEqual(work["read_selection"](file), {"id": "Word"})
            self.assertEqual(work["read_selection"](file.with_name("b.json")), {})
            work["save"](file, {})
            self.assertFalse(file.exists())

    def test_picker_cancel_and_clear_are_distinct(self):
        with patch.object(subprocess, "run") as run:
            run.return_value = subprocess.CompletedProcess([], 1, "")
            self.assertIsNone(work["choose"]({"a": "App"}, {}))
            run.return_value = subprocess.CompletedProcess([], 0, "")
            self.assertEqual(work["choose"]({"a": "App"}, {}), {})

    def test_inventory_rejects_switches_and_ambiguous_ids(self):
        items = [{"id": i, "name": "App"} for i in ["A", "a", "--arg", "valid"]]
        with patch.object(subprocess, "check_output", return_value=json.dumps(items)):
            self.assertEqual(work["catalogue"]("a"), {"valid": "App"})

    def test_gone_or_renamed_apps_are_not_opened(self):
        with patch.object(subprocess, "run") as run:
            selected = {"a": "One", "b": "Two", "c": "Three"}
            self.assertEqual(work["launch"]("vm", "one", selected, {"a": "New", "b": "Two"}, lambda: False), 1)
            self.assertEqual(run.call_args.args[0], ["vm", "app", "one", "b", "--start-menu"])
            self.assertEqual(work["launch"]("vm", "one", selected, selected, lambda: True), 0)

    def test_session_and_revocation(self):
        with tempfile.TemporaryDirectory() as folder, patch.object(subprocess, "run") as action, \
             patch.object(subprocess, "check_output", return_value=b'[{"id":"id","name":"Work"}]'):
            api, host = socket.socketpair(socket.AF_UNIX, socket.SOCK_SEQPACKET)
            with api, host:
                api.settimeout(3)
                state = Path(folder)
                work["save"](state / "pc.json", {"id": "Work"})
                worker = threading.Thread(target=work["run"], args=(host, "pc", state, "cli"), daemon=True)
                worker.start()
                def read():
                    return json.loads(api.recv(65536))
                def send(**packet):
                    api.sendall(json.dumps(packet).encode())
                self.assertEqual(read()["t"], "hello")
                options = dict(automatic=False, picker=True, clear=False, launch=False)
                send(t="hello", v=1, plugin="work-apps", machine=dict(id="pc", os="windows"),
                     granted=["events"], settings=options)
                self.assertEqual(read()["t"], "subscribe")
                send(t="answer", id=1, ok=True)
                send(t="event", kind="signed-in")
                self.assertIn("off", read()["text"])
                options["automatic"] = True
                send(t="settings", settings=options)
                self.assertIn("on.", read()["text"])
                send(t="event", kind="signed-in")
                send(t="event", kind="nobody-signed-in")
                self.assertIn("Waiting", read()["text"])
                action.assert_not_called()
                send(t="event", kind="signed-in")
                self.assertIn("1 of 1", read()["text"])
                action.assert_called_once()
                send(t="revoked", capability="events")
                worker.join(2)
                self.assertFalse(worker.is_alive())

    def test_resource_check_does_not_transfer_a_device(self):
        def answer(args, **kwargs):
            if args[0] == "pactl":
                return "1 headset.monitor running"
            self.assertEqual(args, ["vm", "show", "pc", "--json"])
            return '{"id":"pc","screen":"1920x1080","sound":"on"}'
        with patch.object(subprocess, "check_output", side_effect=answer):
            text = desk["report"]("vm", "pc")
            self.assertIn("1920x1080", text)
            self.assertIn("Audio input — none found", text)
            self.assertIn("Virtual sound — on", text)


class LabelTests(unittest.TestCase):
    def test_changed_display_metadata_cannot_become_an_action(self):
        plugin = runpy.run_path(str(ROOT / "display-labels/bin/host"))
        labels = {"gpu_label": "Studio", "screen_label": "Main"}
        answers = [
            {"id": "one", "screen": "3840x2160", "refresh": "165 Hz", "display-driver": "in Windows"},
            {"id": "one", "screen": "1920x1080", "refresh": "60 Hz", "display-driver": "updated"},
            {"id": "two", "screen": "1920x1080", "refresh": "60 Hz", "display-driver": "updated"},
            {"id": "one", "new-schema": True},
        ]
        for item, expected in zip(answers, ("ok", "ok", "warn", "warn")):
            with patch.object(subprocess, "check_output", return_value=json.dumps(item)) as read:
                level, text = plugin["describe"]("vm", "one", labels)
                self.assertEqual(level, expected)
                self.assertTrue(text.startswith("Studio · Main"))
                self.assertEqual(read.call_args.args[0], ["vm", "show", "one", "--json"])
                self.assertEqual(read.call_count, 1)
