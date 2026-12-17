from pathlib import Path
import re
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bin"))
import defaults
import picker
import plasma


class Explore(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.file = self.root / "Vídeo & música.MP4"
        self.file.touch()
        self.item = 'browse/file/' + self.file.name
        self.windows = ["choose", "notepad", "mediaplayer", "run"]
        self.player = Mock()
        self.player.get_id.return_value = "native.desktop"
        self.player.get_display_name.return_value = "Reproductor"
        self.player.get_executable.return_value = "player"
        self.player.has_key.return_value = False

    def test_video_with_windows_first_still_has_plasma_choices(self):
        with (patch.object(defaults, "handler", return_value=None),
              patch.object(defaults, "alternatives", return_value={"native.desktop": self.player})):
            catalog = defaults.catalog()
            for ext in ("mp4", "mkv", "m4v", "webm", "aac", "flac"):
                self.assertEqual(catalog["." + ext], ["Reproductor"])
            self.assertNotIn("https", catalog)
            local, windows = picker.options(self.file, self.windows)
            self.assertEqual(list(local), ["native.desktop"])
            self.assertEqual(list(windows), ["mediaplayer", "choose"])

    def test_browser_rejects_other_requests(self):
        with patch.object(picker, "select") as select:
            for value in ("browse/https://example.invalid", "browse/file/../other.mp4",
                          "browse/file/.private", "browse/file/test.exe"):
                with self.assertRaises((ValueError, OSError)):
                    defaults.dispatch("pc", self.root, value, self.windows)
            with self.assertRaises(ValueError):
                defaults.dispatch("pc", self.root, self.item)
            select.assert_not_called()

    def test_selection_only_uses_current_desktop_and_machine_choices(self):
        try:
            from gi.repository import Gio
        except ImportError:
            self.skipTest("requires Python GObject")
        with (patch.object(defaults, "handler", return_value=None),
              patch.object(Gio.AppInfo, "get_all_for_type", return_value=[self.player]) as apps,
              patch.object(picker, "select") as select,
              patch.object(plasma, "request") as launch):
            def dispatch():
                defaults.dispatch("pc", self.root, self.item, self.windows)
            select.return_value = None
            dispatch()
            launch.assert_not_called()
            self.player.launch.assert_not_called()
            for key in ("run", "cmd", "notepad"):
                select.return_value = (1, key)
                with self.assertRaises(ValueError):
                    dispatch()
            select.return_value = (1, "mediaplayer")
            dispatch()
            launch.assert_called_once_with(plasma.identity("pc"), "mediaplayer", str(self.file), fallback=False)
            select.return_value = (0, "native.desktop")
            dispatch()
            self.assertEqual(self.player.launch.call_args.args[0][0].get_path(), str(self.file))
            apps.side_effect = [[self.player], []]
            with self.assertRaises(ValueError):
                dispatch()
            self.player.launch.assert_called_once()

    def test_addressed_file_cannot_be_substituted(self):
        def changed(*args):
            self.file.write_bytes(b"new")
            return 1, "mediaplayer"
        with (patch.object(picker, "options", return_value=({}, {"mediaplayer": "Player"})),
              patch.object(picker, "select", side_effect=changed),
              patch.object(plasma, "request") as launch):
            with self.assertRaises(ValueError):
                defaults.dispatch("pc", self.root, self.item, self.windows)
            launch.assert_not_called()

    def test_choose_service_belongs_to_profile_and_is_localized(self):
        service = plasma.menu("pc", "choose", "123")
        self.assertIn("Name[es]=Explorar más", service)
        self.assertIn(" browse 123 %f", service)
        self.assertIn("X-KDE-Protocol=file", service)
        self.assertNotIn("X-KDE-Submenu", service)
        self.assertIn("video/webm;", service)

    def test_launch_prompt_option_keeps_file_checks_and_limits(self):
        with (patch.object(plasma, "read_plan", return_value=None),
              patch.object(plasma, "show", return_value={"share": "none"}),
              patch.object(plasma, "invoke") as launch,
              patch.object(plasma, "dialog") as ask):
            plasma.send_file("pc", "mediaplayer", self.file, direct=True)
            self.assertEqual(launch.call_args.args[2]["name"], self.file.name)
            exe = self.root / "Demo.EXE"
            exe.touch()
            plasma.send_file("pc", "run", exe, direct=True)
            self.assertTrue(launch.call_args.args[2]["run"])
            with self.assertRaises(ValueError):
                plasma.send_file("pc", "run", self.file, direct=True)
            ask.assert_not_called()
            self.assertEqual(launch.call_count, 2)

    def test_both_media_allowlists_agree(self):
        source = Path(__file__).resolve().parents[1] / "open.ps1"
        line = next(row for row in source.read_text().splitlines() if row.startswith("$media ="))
        self.assertEqual(set(re.findall(r"'\.([a-z0-9]+)'", line)), set(plasma.MEDIA))

    def test_explorer_verb_lifecycle_tracks_enabled_directions(self):
        invoke = Mock()
        bridge = defaults.Defaults("pc", "1"*20, {"HOME": str(self.root)}, self.root/"active",
                                   lambda m: {"share": str(self.root), "share-read-only": "off"}, invoke)
        self.addCleanup(bridge.pool.shutdown)
        self.addCleanup(bridge.stop)
        apps = {".txt": "Editor", ".mp4": ["VLC"]}
        bridge.windows = self.windows
        bridge.sync(apps)
        self.assertTrue(invoke.call_args.args[2]["browse"])
        bridge.windows = ()
        bridge.sync(apps)
        self.assertFalse(invoke.call_args.args[2]["browse"])
        self.assertEqual(invoke.call_args.args[2]["apps"], {".txt": "Editor"})

    def test_live_desktop_choices_are_rechecked_and_never_execute_a_guest_command(self):
        tag = defaults.app_id("native.desktop")
        with (patch.object(defaults, "handler", return_value=None),
              patch.object(defaults, "alternatives", return_value={"native.desktop": self.player}) as apps):
            menu = defaults.catalog(True)
            self.assertIn(".mp4", menu["choices"][tag][1])
            action = "app/" + tag + "/file/" + self.file.name
            defaults.dispatch("pc", self.root, action, self.windows)
            self.player.launch.assert_called_once()
            apps.return_value = {}
            for value in [action, "app/../../bin/sh/file/name", "app/" + tag + "/https://example.invalid/"]:
                with self.assertRaises(ValueError):
                    defaults.dispatch("pc", self.root, value, self.windows)
            self.player.launch.assert_called_once()

    def test_set_default_passes_the_verified_desktop_identity(self):
        with (patch.object(picker, "options", return_value=({"native.desktop": self.player}, {"choose": "Other"})),
              patch.object(picker, "select", return_value=(2, "native.desktop")),
              patch.object(plasma, "request") as ask):
            picker.browse("lab", self.file, self.windows)
            ask.assert_called_once_with(plasma.identity("lab"), "choose", str(self.file),
                                        prefer=defaults.app_id("native.desktop"), fallback=False)
            self.player.launch.assert_not_called()

    def test_large_files_use_kio_only_after_local_folder_selection(self):
        import subprocess
        with self.file.open("wb") as stream:
            stream.truncate(2**32 + 1)
        item = "file/" + self.file.name
        for op in ("move", "copy"):
            with patch.object(subprocess, "run", return_value=subprocess.CompletedProcess([], 0, "/tmp\n")) as run:
                defaults.dispatch("lab", self.root, op + "/" + item, self.windows)
                self.assertEqual(run.call_args.args[0], ["kioclient", op, self.file.as_uri(), "file:///tmp/"])
                run.reset_mock()
                with self.assertRaises(ValueError):
                    defaults.dispatch("lab", self.root, op + "/file/../other.mp4", self.windows)
                run.assert_not_called()
                run.return_value.returncode = 1
                defaults.dispatch("lab", self.root, op + "/" + item, self.windows)
                run.assert_called_once()

    def test_packaged_image_viewer_uses_verified_drive_even_for_small_files(self):
        image = self.root / "fóto.png"
        image.touch()
        with (patch.object(plasma, "read_plan", return_value={"root": str(self.root)}),
              patch.object(plasma, "show", return_value={"share": str(self.root)}),
              patch.object(plasma.folders, "shared_path", return_value="Imágenes\\fóto.png"),
              patch.object(plasma, "invoke") as launch):
            for key in ("photos", "mspaint"):
                plasma.send_file("pc", key, image, large=True)
                data = launch.call_args.args[2]
                self.assertEqual(data["app"], key + ".exe")
                self.assertEqual("large" in data, key == "photos")
