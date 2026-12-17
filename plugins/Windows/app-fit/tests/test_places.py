from pathlib import Path
import os
import sys
import subprocess
import tempfile
import unittest
from unittest.mock import patch
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bin"))
from types import SimpleNamespace
import visibility
import places
import plasma


class PlaceTest(unittest.TestCase):
    def test_only_for_opted_in_integrated_session(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            with patch.object(places, "IconChanges") as changes, \
                 patch.object(plasma, "invoke") as guest, \
                 patch.object(plasma.subprocess, "run") as launch:
                view = object.__new__(plasma.Desktop)
                view.places = root / "m.places"
                view.place_changes = None
                view.visibility = SimpleNamespace(themed=False)
                view.folder_icons(True)
                view.visibility.themed = True
                view.folder_icons(False)
                changes.assert_not_called()
                launch.assert_not_called()
                changes.return_value.changed.side_effect = [True, False, False, True, True]
                view.folder_icons(True)
                launch.assert_called_once()
                self.assertEqual(launch.call_args.args[0][-1], view.places)
                # Merely modifying config without a signal must not refresh.
                view.folder_icons(True)
                (root / "kdeglobals").write_text("[Icons]\nTheme=New")
                view.folder_icons(True)
                launch.assert_called_once()
                view.folder_icons(True)
                self.assertEqual(launch.call_count, 2)
                places.publish(view.places, b"sample")
                self.assertTrue(view.places.is_file())
                view.folder_icons(False)
                changes.return_value.close.assert_called_once()
                self.assertFalse(view.places.exists())
                view.folder_icons(True)
                places.publish(view.places, b"second")
                view.visibility.themed = False
                view.folder_icons(True)
                self.assertFalse(view.places.exists())
                self.assertEqual(changes.return_value.close.call_count, 2)
                guest.assert_not_called()

    def test_machine_specific_switch_keeps_hidden_apps(self):
        with tempfile.TemporaryDirectory() as folder, patch.dict(os.environ, GUESTHOUSE_PLUGIN_STATE=folder):
            visibility.save("A", {"menu": {"a": "A"}, "tray": {}})
            a = visibility.Visibility("A")
            self.assertFalse(a.themed)
            a.set_buttons(True)
            a.set_icons(True)
            self.assertTrue(visibility.Visibility("A").windows_buttons)
            self.assertFalse(visibility.Visibility("B").windows_buttons)
            view = object.__new__(plasma.Desktop)
            view.visibility = a
            view.machine = "A"
            view.options = {"floating_title": True}
            view.update_bar()
            self.assertEqual((Path(folder) / "A.floating").read_bytes(), b"windows\n")
            a.set_buttons(False)
            view.update_bar()
            self.assertEqual((Path(folder) / "A.floating").read_bytes(), b"1\n")
            self.assertTrue(visibility.Visibility("A").themed)
            self.assertFalse(visibility.Visibility("B").themed)
            a.set_icons(False)
            self.assertFalse(visibility.Visibility("A").themed)
            self.assertEqual(visibility.read("A")["menu"], {"a": "A"})

    def test_coalesces_desktop_notifications(self):
        watcher = object.__new__(places.IconChanges)
        watcher.bus = None
        watcher.dirty = False
        watcher.settings(3, 0)
        self.assertFalse(watcher.changed())
        for group in range(6):
            watcher.icons(group)
        watcher.settings(4, 0)
        self.assertTrue(watcher.changed())
        self.assertFalse(watcher.changed())
        watcher.settings(0, 0)
        self.assertTrue(watcher.changed())

    def test_kconfig_notifications_are_filtered_and_coalesced(self):
        watcher = object.__new__(places.IconChanges)
        watcher.bus = None
        watcher.dirty = False
        watcher.config({"General": [b"font"], "Icons": [b"Size"]})
        self.assertFalse(watcher.changed())
        for changes in ({"General": [b"AccentColor"]}, {"General": [b"accentColorFromWallpaper"]},
                        {"Colors:Selection": [b"BackgroundNormal"]}, {"Icons": [b"Theme"]}):
            watcher.config(changes)
            self.assertTrue(watcher.changed())
        watcher.config({"General": [b"ColorScheme"]})
        watcher.settings(0, 0)
        watcher.icons(0)
        self.assertTrue(watcher.changed())
        self.assertFalse(watcher.changed())

    def test_kde_accent_for_every_role_and_cached_drag(self):
        try:
            from PySide6.QtCore import QCoreApplication, QPluginLoader
        except ImportError:
            self.skipTest("PySide6 is not installed")
        if not any("kde" in QPluginLoader(str(plugin)).metaData().get("MetaData", {}).get("Keys", [])
                   for path in QCoreApplication.libraryPaths()
                   for plugin in Path(path).glob("platformthemes/*.so")):
            self.skipTest("KDE platform theme is not installed")
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            theme = root / "icons/AccentTest"
            files = theme / "scalable/places"
            files.mkdir(parents=True)
            (theme / "index.theme").write_text(
                "[Icon Theme]\nName=AccentTest\nDirectories=scalable/places\nFollowsColorScheme=true\n"
                "[scalable/places]\nSize=48\nContext=Places\nType=Scalable\nMinSize=8\nMaxSize=256\n")
            names = [role[0] for role in places.ROLES]
            names.extend(["text-x-generic", "application-pdf", "application-x-sharedlib", "video-x-generic"])
            for role, name in enumerate(names):
                (files / (name + ".svg")).write_text(
                    '<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48">'
                    '<defs><style type="text/css" id="current-color-scheme">'
                    '.ColorScheme-Accent {color:#000000;}</style></defs>'
                    '<rect width="48" height="48" class="ColorScheme-Accent" fill="currentColor"/>'
                    f'<rect width="12" height="12" fill="#{role:02x}2030"/></svg>')
            env = dict(os.environ, HOME=folder, XDG_DATA_HOME=folder, XDG_CONFIG_HOME=folder,
                       XDG_CACHE_HOME=folder, XDG_RUNTIME_DIR=folder, XDG_DATA_DIRS=folder,
                       DBUS_SESSION_BUS_ADDRESS="unix:path=" + folder + "/unused",
                       QT_QPA_PLATFORM="offscreen", QT_SCALE_FACTOR="1")
            atlas = root / "pc.places"
            drag = root / "pc.drag/folder"

            def update(accent, rgb):
                (root / "kdeglobals").write_text(
                    "[Icons]\nTheme=AccentTest\n[Colors:Selection]\nBackgroundNormal=18,35,95\n"
                    "[General]\nAccentColor=" + accent)
                subprocess.run([sys.executable, "-B", places.__file__, atlas], env=env, check=True, timeout=5)
                data = atlas.read_bytes()[4:]
                found = set()
                while data and data[0] != 255:
                    role, side = data[:2]
                    end = 2 + 4 * side * side
                    pixels, data = data[2:end], data[end:]
                    if side == 48:
                        found.add(role)
                        center = 4 * 24 * 49
                        self.assertEqual(pixels[center:center + 4], bytes([*rgb[::-1], 255]))
                        self.assertEqual(pixels[:4], bytes([48, 32, role, 255]))
                self.assertEqual(found, set(range(len(places.ROLES))))
                center = 4 * 72 * 145
                for key in ("folder", "file", "image", "pdf", "binary", "movie"):
                    pixel = (drag.parent / key).read_bytes()[center:center + 4]
                    self.assertGreater(pixel[3], 200)
                    for value, expected in zip(pixel, rgb):
                        self.assertAlmostEqual(value, expected * pixel[3] / 255, delta=1)
                return atlas.stat().st_ino, drag.stat().st_ino

            first = update("251,40,68", (251, 40, 68))
            second = update("#42a34c", (66, 163, 76))
            self.assertNotEqual(first, second)
            self.assertEqual(second, update("#42a34c", (66, 163, 76)))
            update("0,0,0,0", (18, 35, 95))

    def test_exact_missing_role_and_atomic_cleanup(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            theme = root / "icons/OnlyFolder"
            files = theme / "scalable/places"
            files.mkdir(parents=True)
            (theme / "index.theme").write_text(
                "[Icon Theme]\nName=OnlyFolder\nDirectories=scalable/places\n"
                "[scalable/places]\nSize=48\nContext=Places\nType=Scalable\n"
                "MinSize=8\nMaxSize=256\n")
            (files / "folder.svg").write_text(
                '<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48">'
                '<rect x="4" y="4" width="40" height="40" fill="blue"/></svg>')
            with patch.dict(os.environ, HOME=folder, XDG_DATA_HOME=folder, XDG_CONFIG_HOME=folder,
                            XDG_DATA_DIRS=folder, QT_QPA_PLATFORM="offscreen"):
                try:
                    import PySide6
                except ImportError:
                    self.skipTest("PySide6 is not installed")
                cfg = root / "kdeglobals"
                cfg.write_text("[Icons]\nTheme=OnlyFolder")
                data = places.palette()
                self.assertTrue(data.startswith(b"GHP1"))
                data = data[4:]
                sizes = set()
                while data:
                    role, side = data[:2]
                    self.assertEqual(role, 0)
                    sizes.add(side)
                    data = data[2 + 4 * side * side:]
                self.assertTrue({16, 24, 48, 64, 96}.issubset(sizes))
                cfg.write_text("[Icons]\nTheme=Missing")
                self.assertEqual(places.palette(), b"")
                marker = root / "m.places"
                places.publish(marker, b"sample")
                self.assertEqual(marker.stat().st_mode & 0o777, 0o600)
                inode = marker.stat().st_ino
                places.publish(marker, b"sample")
                self.assertEqual(marker.stat().st_ino, inode)
                places.publish(marker, b"")
                self.assertFalse(marker.exists())
