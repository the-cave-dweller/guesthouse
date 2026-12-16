from pathlib import Path
import json
import os
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bin"))
import plasma


class DesktopTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.env = patch.dict(os.environ, GUESTHOUSE_PLUGIN_STATE=folder.name)
        self.env.start()
        self.addCleanup(self.env.stop)
        paths = patch.object(plasma, "desktop_path", return_value=self.root)
        paths.start()
        self.addCleanup(paths.stop)

    def test_theme_coalesces_writes_and_restores_once(self):
        theme = plasma.Appearance("pc")
        theme.path.write_text("[Colors:Window]\nBackgroundNormal=32,35,38\n"
                              "[Colors:Selection]\nBackgroundNormal=61,174,233\n")
        with patch.object(plasma, "invoke") as invoke:
            theme.update(False, 0)
            theme.update(True, 1)
            invoke.assert_not_called()
            theme.update(True, 2)
            theme.update(True, 5)
            invoke.assert_called_once_with("pc", "theme", {"light": 0, "rgb": "3daee9"})
            theme.path.write_text("[Colors:Window]\nBackgroundNormal=240,241,242\n"
                                  "[General]\nAccentColor=#aaff01\n")
            theme.update(True, 6)
            theme.update(True, 7)
            self.assertEqual(invoke.call_args.args[2], {"light": 1, "rgb": "aaff01"})
            theme.update(False, 15)
            theme.update(False, 16)
            self.assertEqual(invoke.call_count, 3)
            self.assertEqual(invoke.call_args.args[2], {"restore": True})
            self.assertFalse(theme.marker.exists())

    def test_incomplete_theme_and_failed_restore_keep_original(self):
        theme = plasma.Appearance("pc")
        theme.path.write_text("[Colors:Window]\nBackgroundNormal=980,40,10")
        self.assertIsNone(plasma.colors(theme.path))
        theme.marker.touch()
        with patch.object(plasma, "invoke", side_effect=OSError), self.assertRaises(OSError):
            theme.restore()
        self.assertTrue(theme.marker.exists())

    def test_cursor_toggle_is_independent(self):
        d = plasma.Desktop("pc", {})
        d.changed({"linux_cursor": False})
        self.assertTrue(plasma.pointer_file("pc").exists())
        d.changed({"linux_cursor": True})
        self.assertFalse(plasma.pointer_file("pc").exists())
        self.assertFalse(d.theme.marker.exists())

    def test_only_known_inbox_and_installed_targets(self):
        rows = [{"target": "C:\\Office\\WINWORD.EXE"}, {"name": "Excel", "target": "unrelated.exe"}]
        with patch.object(subprocess, "check_output", return_value=json.dumps(rows)):
            self.assertEqual(plasma.installed("pc"), {"notepad", "mspaint", "winword", "choose"})

    def test_menu_ownership_and_cleanup(self):
        m = plasma.Menus("pc")
        m.folder.mkdir(parents=True)
        other = m.folder / f"guesthouse-{m.token}-msedge.desktop"
        other.write_text("personal")
        with patch.object(plasma, "installed", return_value={"msedge", "notepad"}):
            try:
                m.apply(True)
                own = next(m.folder.glob("*notepad.desktop"))
                self.assertEqual(own.stat().st_mode & 0o777, 0o700)
                self.assertIn("text/plain", own.read_text())
                self.assertNotIn("image/png", own.read_text())
                self.assertIn("%f", own.read_text())
            finally:
                m.apply(False)
            self.assertEqual(other.read_text(), "personal")
            self.assertFalse(own.exists())

    def test_copy_requires_confirmation_and_one_file(self):
        path = self.root / "café menu.txt"
        path.write_text("Example")
        with patch.object(plasma, "show", return_value={"share": "none"}), patch.object(plasma, "dialog") as ask, patch.object(plasma, "invoke") as call:
            ask.return_value.returncode = 1
            plasma.send_file("pc", "notepad", path)
            call.assert_not_called()
            ask.return_value.returncode = 0
            plasma.send_file("pc", "notepad", path)
            self.assertEqual(call.call_args.args[2]["name"], path.name)
        (self.root / "link.txt").symlink_to(path)
        self.assertFalse(plasma.valid_document(self.root / "link.txt", "notepad"))
        self.assertFalse(plasma.valid_document(path, "mspaint"))
        self.assertFalse(plasma.valid_document(path, "other"))

    def test_dolphin_labels_stay_in_english_across_desktop_locales(self):
        with patch.dict(os.environ, {"LANG": "es_MX.UTF-8", "LANGUAGE": "es"}):
            menu = plasma.menu("pc", "notepad", "token")
            self.assertIn("X-KDE-Submenu=Open in Windows (pc)", menu)
            self.assertIn("Name=Notepad", menu)
            self.assertNotIn("Name[", menu)
            self.assertNotIn("X-KDE-Submenu[", menu)

    def test_shared_file_uses_relative_path(self):
        path = self.root / "picture.png"
        path.touch()
        with patch.object(plasma, "show", return_value={"share": str(self.root)}), patch.object(plasma, "invoke") as call:
            plasma.send_file("pc", "mspaint", path)
            self.assertEqual(call.call_args.args[2], {"relative": path.name, "app": "mspaint.exe"})

    def test_localized_links_keep_the_files(self):
        # This is a user-configured XDG path on a Spanish desktop.
        docs = self.root / "Documentos"
        docs.mkdir()
        folder = self.root / "shared" / "DOCUMENTS"
        folder.mkdir(parents=True)
        plan = dict(root=str(folder.parent), dirs={"DOCUMENTS":str(docs)}, direct=False)
        plasma.linux_links("pc", plan, False)
        link = docs / "Windows (pc)"
        (link / "file").write_text("data")
        plasma.linux_links("pc", plan, True)
        self.assertFalse(link.is_symlink())
        self.assertEqual((folder / "file").read_text(), "data")
        link.write_text("personal")
        plasma.linux_links("pc", plan, False)
        plasma.linux_links("pc", plan, True)
        self.assertEqual(link.read_text(), "personal")

    def test_offline_set_does_not_replace_existing_share(self):
        plan = dict(root=str(self.root), dirs={}, direct=False, remove=False)
        plasma.config("pc").write_text(json.dumps(plan))
        with patch.object(plasma, "show", return_value={"share": "other"}), patch.object(plasma, "cli", return_value='{"state":"off"}') as cli:
            plasma.apply_after_stop("pc")
            cli.assert_called_once_with("status","pc","--json")

    def test_offline_config_and_unlink_only_the_owned_root(self):
        plan = dict(root=str(self.root), dirs={}, direct=False, remove=False)
        def respond(*args):
            if args[0] == "status":
                return '{"state":"off"}'
            if args[0] == "plugins":
                return '{"plugins":[{"id":"app-fit","machine":{"enabled":true,"waits":null}}]}'
        with patch.object(plasma, "show") as show, patch.object(plasma, "cli", side_effect=respond) as call:
            show.return_value = {"share": "none"}
            plasma.config("pc").write_text(json.dumps(plan))
            plasma.apply_after_stop("pc")
            call.assert_called_with("set", "pc", "share", str(self.root))
            plan["remove"] = True
            show.return_value = {"share": str(self.root)}
            plasma.config("pc").write_text(json.dumps(plan))
            plasma.apply_after_stop("pc")
            call.assert_called_with("set", "pc", "share", "none")
            self.assertTrue(self.root.exists())

    def test_folder_batch_uses_roles_and_one_consent_for_every_locale(self):
        names = ["桌面", "Home 仕事", "Téléchargements", "صور", "Видео", "音楽"]
        paths = {key: self.root / name for key, name in zip(plasma.FOLDERS, names)}
        for path in paths.values():
            path.mkdir()
        env = {"HOME": str(self.root), "LANG": "fr_FR.UTF-8"}
        def lookup(args, **kwargs):
            return str(paths[args[1]]) + "\n"
        with patch.object(plasma, "desktop_env", return_value=env), \
             patch.object(subprocess, "check_output", side_effect=lookup), \
             patch.object(plasma, "show", return_value={"share": "none"}), \
             patch.object(plasma, "dialog") as ask:
            ask.return_value.stdout = "\n".join(reversed(plasma.FOLDERS))
            ask.return_value.returncode = 1
            plasma.configure("pc")
            self.assertFalse(plasma.config("pc").exists())
            self.assertFalse((self.root / "Guesthouse").exists())
            ask.reset_mock()
            ask.return_value.returncode = 0
            plasma.configure("pc")
            ask.assert_called_once()
            args = ask.call_args.args
            self.assertIn("Share selection", args)
            self.assertEqual(args.count("on"), 6)
            self.assertEqual(args[-1], "off")
            plan = plasma.read_plan("pc")
            self.assertFalse(plan["direct"])
            self.assertEqual(Path(plan["root"]).parent, self.root / "Guesthouse" / "Shared")
            self.assertEqual(plan["dirs"], {k: str(p) for k, p in paths.items()})
            plasma.linux_links("pc", plan, False)
            for key, path in paths.items():
                self.assertIn(str(path), args)
                self.assertEqual((path / "Windows (pc)").resolve(), Path(plan["root"]) / key)
            plasma.linux_links("pc", plan, True)

    def test_home_and_duplicate_roles_are_excluded(self):
        paths = [self.root, self.root.parent, self.root / "文档", self.root / "文档", self.root / "x", self.root]
        paths[2].mkdir()
        with patch.object(plasma, "desktop_env", return_value={"HOME":str(self.root)}), \
             patch.object(subprocess, "check_output", side_effect=list(map(str, paths))):
            self.assertEqual(plasma.known_dirs(), {"DOWNLOAD": paths[2]})

    def test_whole_folder_requires_one_explicit_selection(self):
        dirs = {"DOCUMENTS": self.root / "資料", "DOWNLOAD": self.root / "Downloads"}
        with patch.object(plasma, "known_dirs", return_value=dirs), \
             patch.object(plasma, "show", return_value={"share": "none"}), \
             patch.object(plasma, "dialog") as ask:
            ask.return_value.returncode = 0
            ask.return_value.stdout = "DIRECT\nDOCUMENTS\nDOWNLOAD"
            plasma.configure("pc")
            self.assertIsNone(plasma.read_plan("pc"))
            ask.return_value.stdout = "DOCUMENTS\nDIRECT\n"
            plasma.configure("pc")
            self.assertEqual(plasma.read_plan("pc")["root"], str(dirs["DOCUMENTS"]))
            self.assertTrue(plasma.read_plan("pc")["direct"])

    def test_dolphin_default_survives_session_without_rewriting_preferences(self):
        prefs = self.root / "mimeapps.list"
        m = plasma.Menus("pc")
        file = self.root / "applications" / f"guesthouse-{m.token}-notepad.desktop"
        prefs.write_text(f"[Default Applications]\ntext/plain={file.name};kate.desktop;\n")
        before = prefs.read_bytes()
        with patch.object(plasma, "installed", return_value={"notepad", "choose"}):
            try:
                m.apply(True)
                original = file.read_bytes()
                self.assertIn(b"Type=Application", original)
                self.assertIn(b"%f", original)
                m.apply(False)
                self.assertFalse(file.exists())
                self.assertEqual(prefs.read_bytes(), before)
                m.apply(True)
                self.assertEqual(original, file.read_bytes())
                self.assertEqual(prefs.read_bytes(), before)
            finally:
                m.apply(False)

    def test_monitor_groups_by_pid_and_rejects_changed_windows(self):
        import monitor
        cells = [dict(pid=14, id="101", exe="Demo.exe", popup=False),
                 dict(pid=14, id="102", exe="Demo.exe", popup=False),
                 dict(pid=14, id="103", exe="Demo.exe", popup=True),
                 dict(pid=21, id="120", exe="guesthouse-guest.exe", popup=False),
                 dict(pid=22, id="121", exe="explorer.exe", popup=False)]
        rows = monitor.applications(cells)
        self.assertEqual(len(rows), 2)
        tag = next(iter(rows))
        self.assertEqual(rows[tag]["windows"], ["101", "102"])
        page = monitor.Monitor("pc")
        page.rows = rows
        self.assertFalse(page.ask(list(rows)[1], "end"))
        with patch.object(monitor, "snapshot", return_value=monitor.applications(cells[1:])), \
             patch.object(subprocess, "Popen") as p, patch.object(monitor, "invoke") as launch:
            p.return_value.returncode = 0
            self.assertTrue(page.ask(tag, "end"))
            with self.assertRaises(ValueError):
                page.check_answer()
            launch.assert_not_called()

    def test_page_install_and_remove_only_namespaced_files(self):
        import monitor
        page = monitor.Monitor("pc")
        page.publish()
        stock = page.page.with_name("processes.page")
        stock.write_text("stock")
        self.assertIn(page.face, page.page.read_text())
        page.remove()
        self.assertFalse(page.page.exists())
        self.assertEqual(stock.read_text(), "stock")

    def test_window_selector_never_guesses_by_title_or_process_name(self):
        import selection
        one = dict(pid=14, id="101", exe="Demo.exe", popup=False, desktop="guesthouse-pc-demo", title="Demo")
        self.assertEqual(selection.selected_app([one], one["desktop"], "Demo")["pid"], 14)
        self.assertIsNone(selection.selected_app([one], "another", "Demo"))
        self.assertIsNone(selection.selected_app([one, dict(one, pid=15, id="103")], one["desktop"], "Demo"))
        self.assertIsNone(selection.selected_app([dict(one, exe="explorer.exe")], one["desktop"], "Demo"))
        with self.assertRaises(ValueError):
            selection.inspect_script("not a window", ":1.2", "0"*32)

    def test_shared_viewer_cannot_be_signaled(self):
        import selection
        import signal
        from unittest.mock import Mock
        kwin = Mock()
        uid = "id"
        pid = os.getppid()
        kwin.getWindowInfo.return_value = dict(pid=pid, uuid=uid, resourceClass="guesthouse-pc-demo", localhost=True)
        with patch.object(os, "getppid", return_value=-1), patch.object(os, "readlink", return_value="/bin/guesthouse-screen"), \
             patch.object(Path, "read_bytes", return_value=b"viewer\0--app-windows\0pc\0"), \
             patch.object(subprocess, "check_output", return_value=b"[]"), patch.object(signal, "pidfd_send_signal") as kill:
            with self.assertRaises(ValueError):
                selection.end_selected("pc", kwin, uid, pid, "KWin::XdgToplevelWindow", "guesthouse-pc-demo", "x")
            kill.assert_not_called()
