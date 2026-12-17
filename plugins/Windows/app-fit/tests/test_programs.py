from pathlib import Path
import json
import os
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bin"))
import plasma
import folders


class Programs(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        for ctx in (patch.dict(os.environ, GUESTHOUSE_PLUGIN_STATE=temp.name),
                    patch.object(plasma, "desktop_path", return_value=self.root),
                    patch.object(plasma, "show", return_value={"share": str(self.root)})):
            ctx.start()
            self.addCleanup(ctx.stop)
        self.app = self.root / "Setup 1.EXE"
        self.app.touch()

    def test_only_exe_may_use_run(self):
        self.assertTrue(plasma.valid_document(self.app, "run"))
        self.assertFalse(plasma.valid_document(self.app, "choose"))
        for name in ["test.dll", "test.exe.txt", "evil.scr", "test.cmd", "x.bat", "nul.exe"]:
            path = self.root / name
            path.touch()
            self.assertFalse(plasma.valid_document(path, "run"))
        link = self.root / "link.exe"
        link.symlink_to(self.app)
        self.assertFalse(plasma.valid_document(link, "run"))

    def test_launch_requires_confirmation_and_does_not_pass_arguments(self):
        with patch.object(plasma, "invoke") as call, patch.object(plasma, "dialog") as confirm:
            confirm.return_value.returncode = 1
            plasma.send_file("lab", "run", self.app)
            call.assert_not_called()
            confirm.return_value.returncode = 0
            plasma.send_file("lab", "run", self.app)
            call.assert_called_once_with("lab", "open", dict(app="run.exe", run=True, relative=self.app.name))

    def test_change_while_prompt_is_open_cancels_run(self):
        def replace(*args):
            self.app.write_bytes(b"changed")
            return type("OK", (), {"returncode": 0})
        with patch.object(plasma, "dialog", side_effect=replace), patch.object(plasma, "invoke") as call:
            with self.assertRaises(ValueError):
                plasma.send_file("lab", "run", self.app)
            call.assert_not_called()

    def test_exe_default_scope_and_removal(self):
        prefs = self.root / "mimeapps.list"
        prefs.write_text("[Default Applications]\napplication/x-msdownload=local.desktop;\n")
        old = prefs.read_bytes()
        menu = plasma.Menus("pc")
        with patch.object(plasma.Menus, "refresh"), patch.object(plasma.subprocess, "run"):
            try:
                menu.apply(False, True)
                self.assertEqual(menu.keys, {"run"})
                entry = next((self.root / "applications").glob("*-run.desktop"))
                self.assertIn("MimeType=" + plasma.PROGRAM + ";", entry.read_text())
                spec = next((self.root / "mime/packages").glob("*.xml"))
                self.assertIn('pattern="*.exe"', spec.read_text())
                self.assertNotIn("*.dll", spec.read_text())
            finally:
                menu.apply(False)
            self.assertFalse(spec.exists())
            self.assertFalse(entry.exists())
            self.assertEqual(old, prefs.read_bytes())

    def test_stream_drive_challenges_and_releases_only_profile(self):
        token = "1" * 20
        plan = dict(root=str(self.root), personal=True, dirs={"VIDEOS": "/example"})
        def respond(machine, op, data):
            self.assertEqual((machine, op), ("lab", "large"))
            note = self.root / ("GH-" + data["request"] + ".txt")
            self.assertEqual(note.read_text(), data["request"])
            self.assertEqual(data["roles"], ["VIDEOS"])
            note.write_text("ready M:")
        with patch.object(Path, "is_mount", return_value=True), patch.object(folders.time, "sleep"):
            self.assertEqual(folders.large_drive("lab", plan, token, respond), "M:")
            with self.assertRaises(ValueError):
                folders.large_drive("lab", plan, token, lambda *args: None)
            self.assertFalse(list(self.root.glob("GH-*.txt")))
            plan["dirs"] = {"../other": "/x"}
            with self.assertRaises(ValueError):
                folders.large_drive("lab", plan, token, respond)
        with patch.object(plasma, "invoke") as call:
            folders.large_drive("lab", None, token, call)
            call.assert_called_once_with("lab", "large", dict(token=token, remove=True))

    def test_stream_only_above_webclient_limit_with_live_share(self):
        video = self.root / "test.mp4"
        plasma.config("lab").write_text(json.dumps({"root": str(self.root)}))
        with patch.object(folders, "shared_path", return_value=r"VIDEOS\test.mp4"), patch.object(plasma, "invoke") as call:
            for size, enabled, stream in ((2**32 - 1, True, False), (2**32, False, False), (2**32, True, True)):
                with video.open("wb") as f:
                    f.truncate(size)
                plasma.send_file("lab", "mediaplayer", video, enabled)
                data = call.call_args.args[2]
                self.assertEqual("large" in data, stream)
                self.assertNotIn("local", data)
                self.assertEqual(data["app"], "mediaplayer.exe")
