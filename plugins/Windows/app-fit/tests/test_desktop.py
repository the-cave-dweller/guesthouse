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
import folders


class DesktopTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        cache = patch.object(plasma.Menus, "refresh")
        self.refresh = cache.start()
        self.addCleanup(cache.stop)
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

    def test_transparency_is_local_opt_in_and_reversible(self):
        with patch.object(plasma, "invoke") as guest, patch.object(subprocess, "Popen") as process:
            desktop = plasma.Desktop("pc", {})
            marker = plasma.pointer_file("pc").with_suffix(".coverage")
            self.assertFalse(marker.exists())
            desktop.changed({"transparency": True})
            self.assertEqual(marker.read_text(), "1\n")
            self.assertFalse(plasma.pointer_file("pc").exists())
            self.assertFalse(plasma.pointer_file("other").with_suffix(".coverage").exists())
            desktop.changed({})
            self.assertFalse(marker.exists())
            guest.assert_not_called()
            process.assert_not_called()

    def test_basic_resize_and_transparency_are_independent_of_blur(self):
        d = plasma.Desktop("pc", {"title_blur": False})
        marker = plasma.pointer_file("pc").with_suffix(".no-blur")
        coverage = marker.with_suffix(".coverage")
        self.assertTrue(marker.exists())
        self.assertFalse(coverage.exists())
        d.changed({"transparency": True, "title_blur": False})
        self.assertTrue(marker.exists())
        self.assertTrue(coverage.exists())
        self.assertFalse(plasma.pointer_file("other").with_suffix(".no-blur").exists())
        d.changed({"transparency": True, "title_blur": True})
        self.assertTrue(coverage.exists())
        self.assertFalse(marker.exists())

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

    def test_notepad_shared_ini(self):
        for name in ("desktop.ini", "config.INI"):
            path = self.root / name
            path.write_bytes(b"\xff\xfe")
            with (self.subTest(name=name),
                  patch.object(plasma, "show", return_value={"share": str(self.root)}),
                  patch.object(plasma, "dialog") as prompt, patch.object(plasma, "invoke") as call):
                plasma.send_file("pc", "notepad", path)
                prompt.assert_not_called()
                call.assert_called_once_with("pc", "open", {"relative": name, "app": "notepad.exe"})
                self.assertFalse(plasma.valid_document(path, "run"))
                self.assertFalse(plasma.valid_document(path, "mspaint"))

    def test_shared_file_uses_relative_path(self):
        path = self.root / "picture.png"
        path.touch()
        with patch.object(plasma, "show", return_value={"share": str(self.root)}), patch.object(plasma, "invoke") as call:
            plasma.send_file("pc", "mspaint", path)
            self.assertEqual(call.call_args.args[2], {"relative": path.name, "app": "mspaint.exe"})

    def test_legacy_video_uses_disk_at_four_gib_without_staging(self):
        path = self.root / "sample.mp4"
        path.touch()
        share = {"share": str(self.root / "Shared")}
        Path(share["share"]).mkdir()
        mapped = r"VIDEOS\sample.mp4"
        with (patch.object(plasma, "show", return_value=share),
              patch.object(plasma, "read_plan", return_value={"root": share["share"]}),
              patch.object(folders, "shared_path", return_value=mapped),
              patch.object(plasma, "invoke") as call):
            for size, enabled in ((2**32 - 1, True), (2**32, True), (2**32 + 1, False)):
                with self.subTest(size=size, enabled=enabled):
                    with path.open("r+b") as sparse:
                        sparse.truncate(size)
                    plasma.send_file("pc", "wmplayer", path, large=enabled)
                    expected = {"relative": mapped, "app": "wmplayer.exe"}
                    if enabled and size >= 2**32:
                        expected["large"] = plasma.identity("pc")
                    expected["request"] = call.call_args.args[2]["request"]
                    self.assertRegex(expected["request"], r"^[a-f0-9]{32}$")
                    self.assertEqual(list(Path(share["share"]).iterdir()), [])
                    call.assert_called_once_with("pc", "open", expected)
                    call.reset_mock()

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
            return str(paths.get(args[1], self.root)) + "\n"
        with patch.object(plasma, "desktop_env", return_value=env), \
             patch.object(subprocess, "check_output", side_effect=lookup), \
             patch.object(plasma, "show", return_value={"share": "none"}), \
             patch.object(plasma, "dialog") as ask:
            ask.return_value.returncode = 1
            plasma.configure("pc")
            self.assertFalse(plasma.config("pc").exists())
            self.assertFalse((self.root / "Guesthouse").exists())
            ask.reset_mock()
            ask.return_value.returncode = 0
            plasma.configure("pc")
            ask.assert_called_once()
            self.assertIn("Share personal folders", ask.call_args.args)
            plan = plasma.read_plan("pc")
            self.assertTrue(plan["personal"])
            self.assertEqual(plan["dirs"], {k: str(p) for k, p in paths.items()})
            self.assertEqual(plan["folder_ids"], plasma.folder_ids(paths))
            for path in paths.values():
                self.assertIn(str(path), ask.call_args.args[-1])
                self.assertFalse((path / "Windows (pc)").is_symlink())

    def test_language_change_follows_same_directory_only(self):
        for name in ("Descargas", "Téléchargements", "ダウンロード", "Загрузки", "التنزيلات"):
            with self.subTest(name=name), tempfile.TemporaryDirectory() as folder:
                old = Path(folder) / "Downloads"
                new = Path(folder) / name
                old.mkdir()
                places = {"DOWNLOAD": str(old)}
                plan = dict(root=folder, dirs=places, folder_ids=plasma.folder_ids(places), direct=False)
                old.rename(new)
                old.mkdir()
                with patch.object(plasma, "known_dirs", return_value={"DOWNLOAD": new}):
                    plasma.follow_renames("pc", plan)
                self.assertEqual(plasma.read_plan("pc")["dirs"]["DOWNLOAD"], str(new))
                with patch.object(plasma, "known_dirs", return_value={"DOWNLOAD": old}):
                    plasma.follow_renames("pc", plan)
                self.assertEqual(plan["dirs"]["DOWNLOAD"], str(new))
                new.rename(Path(folder) / "original")
                new.mkdir()
                (Path(folder) / "DOWNLOAD").mkdir()
                plasma.linux_links("pc", plan, False)
                self.assertFalse((new / "Windows (pc)").is_symlink())

    def test_home_and_duplicate_roles_are_excluded(self):
        paths = [self.root, self.root.parent, self.root / "文档", self.root / "文档", self.root / "x", self.root]
        paths[2].mkdir()
        with patch.object(plasma, "desktop_env", return_value={"HOME":str(self.root)}), \
             patch.object(subprocess, "check_output", side_effect=list(map(str, paths))):
            self.assertEqual(plasma.known_dirs(), {"DOWNLOAD": paths[2]})

    def test_private_paths_recursive_paths_and_foreign_mounts_are_refused(self):
        public = self.root / "Téléchargements"
        secret = self.root / ".profile"
        for path in [public, secret]:
            path.mkdir()
        share = self.root / "drive"
        self.assertTrue(folders.eligible(public, self.root, share))
        for path in [self.root, secret, self.root.parent]:
            self.assertFalse(folders.eligible(path, self.root, share))
        with self.assertRaises(ValueError):
            folders.target_for(share, "../escape")
        m = folders.Mounts()
        share.mkdir()
        (share / "unrelated").write_text("keep")
        with self.assertRaises(ValueError):
            m.start(public, share, plasma.folder_ids({"p":public})["p"])
        with self.assertRaises(ValueError):
            m.start(public, share, [0,0])
        self.assertEqual((share / "unrelated").read_text(), "keep")

    def test_attaching_an_extra_directory_preserves_existing_folders(self):
        root, source, extra = [self.root / n for n in ("drive","Downloads","Other")]
        for path in (root,source,extra):
            path.mkdir()
        with patch.object(plasma, "desktop_env", return_value={"HOME":str(self.root)}), \
             patch.object(plasma, "show", return_value={"share":str(root)}), \
             patch.object(plasma, "dialog") as ask:
            plan = plasma.personal_plan("pc", {"DOWNLOAD":source}, root)
            plasma.config("pc").write_text(json.dumps(plan))
            ask.return_value.returncode = 0
            ask.return_value.stdout = str(extra)
            plasma.configure("pc")
            saved = plasma.read_plan("pc")
            self.assertEqual(set(saved["dirs"].values()), {str(source),str(extra)})
            self.assertEqual(saved["folder_ids"], plasma.folder_ids(saved["dirs"]))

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
                self.assertIn(b"NoDisplay=false", original)
                self.assertIn(b"MimeType=", original)
                self.assertEqual(self.refresh.call_count, 1)
                m.apply(True)
                self.assertEqual(self.refresh.call_count, 1)
                self.assertIn(b"%f", original)
                m.apply(False)
                self.assertFalse(file.exists())
                self.assertEqual(prefs.read_bytes(), before)
                m.apply(True)
                self.assertEqual(original, file.read_bytes())
                self.assertEqual(prefs.read_bytes(), before)
            finally:
                m.apply(False)

    def test_launcher_without_file_skips_picker_and_mounts(self):
        with patch.object(plasma, "dialog") as ask, patch.object(plasma.socket, "socket") as connect, \
             patch.object(plasma, "same_user", return_value=True), patch.object(plasma, "invoke") as invoke:
            client = connect.return_value.__enter__.return_value
            client.recv.return_value = b"ok"
            for key in ("notepad", "mspaint", "photos", "msedge"):
                plasma.request("pc", key)
                self.assertEqual(json.loads(client.sendall.call_args.args[0]), [key, None])
                plasma.launch_app("pc", key)
                invoke.assert_called_with("pc", "open", {"app": key + ".exe", "launch": True})
            for key in ("run", "choose", "bad.exe"):
                with self.assertRaises(ValueError):
                    plasma.launch_app("pc", key)
            with self.assertRaises(ValueError):
                plasma.request("pc", "run")
            ask.assert_not_called()

    def test_empty_requests_only_launch_an_enabled_program(self):
        m = plasma.Menus("pc")
        m.keys = {"mspaint", "run", "choose"}
        with patch.object(plasma.socket, "socket") as socket, patch.object(plasma.subprocess, "Popen") as run, \
             patch.object(plasma, "same_user", return_value=True):
            m.server = socket()
            peer = m.server.accept.return_value = (socket(), None)
            packet = peer[0].recv
            for key in ("run", "choose", "notepad", "browse", "prefer:" + "a" * 20):
                packet.return_value = json.dumps([key, None]).encode()
                m.tick()
            run.assert_not_called()
            packet.return_value = b'["mspaint",null]'
            m.tick(large=True, direct=True)
            self.assertEqual(run.call_args.args[0][-3:], ["launch", "pc", "mspaint"])

    def test_cancel_picker_and_reject_unsupported_files(self):
        with patch.object(plasma, "dialog") as ask, patch.object(plasma.socket, "socket") as connect:
            ask.return_value.returncode = 1
            plasma.request("id", "choose")
            self.assertIn("*.txt", ask.call_args.args[-1])
            with self.assertRaises(ValueError):
                plasma.request("id", "notepad", "/tmp/tool.exe")
            connect.assert_not_called()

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

    def test_shared_shell_and_duplicate_windows_close_only_the_selected_surface(self):
        import selection
        import signal
        from unittest.mock import Mock
        uid = "{2a3da254-34ad-4a10-9962-321aa9bd1f93}"
        pid, desktop = os.getppid(), "guesthouse-pc-explorer"
        kwin, bus = Mock(), Mock()
        kwin.getWindowInfo.return_value = dict(pid=pid, uuid=uid, resourceClass=desktop,
                                                resourceName="guesthouse-screen", localhost=True)
        one = dict(pid=15, id="100", exe="explorer.exe", desktop=desktop, popup=False, title="Folder")
        other = dict(one, exe="App.exe")
        with patch.object(os, "getppid", return_value=-1), patch.object(os, "readlink", return_value="/bin/guesthouse-screen"), \
             patch.object(Path, "read_bytes", return_value=b"viewer\0--app-windows\0pc\0"), \
             patch.object(subprocess, "check_output") as read, patch.object(signal, "pidfd_send_signal") as kill, \
             patch.object(selection, "run_script") as run, patch.object(selection, "invoke") as invoke:
            def select(cells):
                read.return_value = json.dumps(cells)
                selection.end_selected("pc", kwin, uid, pid, "KWin::XdgToplevelWindow", desktop, "Folder", bus)

            for cells in ([one], [one, dict(one, id="101", title="Properties")],
                          [other, dict(other, id="101")], [other, dict(other, pid=16, id="102")]):
                select(cells)
                run.assert_called_once_with(bus, selection.close_script(uid, pid, desktop))
                script = run.call_args.args[1]
                self.assertIn(uid, script)
                self.assertIn("w.closeWindow()", script)
                self.assertNotIn("Folder", script)
                run.reset_mock()
            for cells in ([], [dict(one, popup=True)], [dict(one, title="Changed")]):
                with self.assertRaises(ValueError):
                    select(cells)
            invoke.assert_not_called()
            select([other])
            invoke.assert_called_once_with("pc", "end", selection.selected_app([other], desktop, "Folder"))
            kill.assert_not_called()
            run.assert_not_called()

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
