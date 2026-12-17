from pathlib import Path
import base64
import json
import os
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bin"))
import visibility as v


class TestVisibility(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.d = Path(temp.name)
        env = patch.dict(os.environ, GUESTHOUSE_PLUGIN_STATE=temp.name)
        env.start()
        self.addCleanup(env.stop)
        self.token = v.plasma.identity("work")

    def test_only_owned_menu_entries_change_and_revert_byte_for_byte(self):
        base = "[Desktop Entry]\nType=Application\nName=Editor\nExec=unchanged\n"
        marked = base + "X-Guesthouse-Panel-Machine=work\n"
        files = {"first.desktop": marked, "second.desktop": marked + "NoDisplay=false\n",
                 "linux.desktop": base, "third.desktop": marked + "NoDisplay=true\n",
                 "other.desktop": marked.replace("work", "work-old")}
        for name, text in files.items():
            (self.d / name).write_text(text)
        (self.d / "linked.desktop").symlink_to(self.d / "linux.desktop")
        self.assertTrue(v.apply_menu("work", self.token, self.d, files))
        self.assertFalse(v.apply_menu("work", self.token, self.d, files))
        for name, text in files.items():
            body = (self.d / name).read_text()
            if name in ("first.desktop", "second.desktop"):
                self.assertIn("NoDisplay=true", body)
                self.assertNotIn("NoDisplay=false", body)
                self.assertIn("Exec=unchanged", body)
            else:
                self.assertEqual(body, text)
        self.assertTrue(v.apply_menu("work", self.token, self.d, {}))
        for name, text in files.items():
            self.assertEqual((self.d / name).read_text(), text)

    def test_runtime_id_changes_do_not_reset_the_app_preference(self):
        items = v.tray_items([dict(name="Editor Editor", id=key, invoke=True)
                              for key in ("19:42.-3.9", "21:42.3.8", "bad")])
        self.assertEqual(len(items), 2)
        self.assertEqual({value[0] for value in items.values()}, {"editor"})
        v.save("work", {"tray": {"editor": "Editor"}, "menu": {}})
        self.assertEqual(v.read("work")["menu"], {})
        self.assertEqual(v.read("work")["tray"], {"editor": "Editor"})
        self.assertEqual(v.read("other")["tray"], {})

    def test_tray_keeps_the_guest_artwork_without_inventing_a_click(self):
        # A visible button and one shell-confirmed overflow entry.
        image = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="
        rows = [{"id": "42:11.22", "name": "Editor", "invoke": True, "png": image},
                {"id": "1234:-1.18396897164045261956", "name": "Música", "invoke": False, "png": image}]
        with patch("visibility.subprocess.check_output", return_value=base64.b64encode(json.dumps(rows).encode())):
            items = v.snapshot("work")
        self.assertEqual([row[3] for row in items.values()], [True, False])
        self.assertEqual([row[4] for row in items.values()], [base64.b64decode(image)] * 2)
        self.assertEqual(items[rows[1]["id"]][0], "música")

    def test_unusable_art_never_hides_a_tray_button(self):
        header = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"
        for image in (None, 6, "!!!", "A" * 12000, base64.b64encode(b"other").decode(),
                      base64.b64encode(header + b"\xff" * 48).decode(),
                      base64.b64encode(header + b"\x00" * 48).decode()):
            row = {"id": "7:19.12", "name": "Editor", "invoke": True, "png": image}
            self.assertEqual(v.tray_items([row])["7:19.12"], ("editor", "Editor", "Editor", True, b""))

    def test_republished_menu_entry_keeps_visibility_after_rename(self):
        path = self.d / ("guesthouse-" + self.token + "-edit.desktop")
        item = "[Desktop Entry]\nType=Application\nName={}\nX-Guesthouse-Owner=" + self.token + "\n"
        for title in ("Photos", "Fotos"):
            path.write_text(item.format(title))
            self.assertTrue(v.apply_menu("work", self.token, self.d, {path.name: "Photos"}))
            self.assertIn("NoDisplay=true", path.read_text())

    def test_categories_follow_stable_id_and_keep_machine_menu_and_hidden_state(self):
        path = self.d / "panel-23.desktop"
        text = ("[Desktop Entry]\nType=Application\nX-Guesthouse-Panel-Machine=work\n"
                "Name=Bloc de notas\nExec=/path/to/launcher 23\n"
                "StartupWMClass=guesthouse-work-microsoft-windowsnotepad-194abc\n"
                "Categories=X-VMWork;\n\n[Desktop Action New]\nName=New\n")
        path.write_text(text)
        hidden = {path.name: "Editor"}
        self.assertTrue(v.apply_menu("work", self.token, self.d, hidden, True))
        self.assertIn("\nCategories=X-VMWork;Utility;TextEditor;\n", path.read_text())
        self.assertIn("NoDisplay=true", path.read_text())
        self.assertFalse(v.apply_menu("work", self.token, self.d, hidden, True))
        self.assertTrue(v.apply_menu("work", self.token, self.d, None))
        self.assertIn("NoDisplay=true", path.read_text())
        self.assertTrue(v.apply_menu("work", self.token, self.d, {}))
        self.assertEqual(path.read_text(), text)

    def test_categories_never_guess_by_label_or_replace_a_manual_group(self):
        path = self.d / "guesthouse-work-editor.desktop"
        text = ("[Desktop Entry]\nType=Application\nX-Guesthouse-Machine=work\n"
                "Name=Steam\nX-Guesthouse-Target=unknown.exe\nCategories=Utility;\n")
        path.write_text(text)
        self.assertFalse(v.apply_menu("work", self.token, self.d, {}, True))
        path.write_text(text.replace("unknown.exe", "MSEdge.EXE"))
        self.assertTrue(v.apply_menu("work", self.token, self.d, {}, True))
        self.assertIn("\nCategories=Network;WebBrowser;\n", path.read_text())
        manual = path.read_text().replace("\nCategories=Network;WebBrowser;", "\nCategories=Office;")
        path.write_text(manual)
        for enabled in (True, False):
            self.assertFalse(v.apply_menu("work", self.token, self.d, {}, enabled))
            self.assertEqual(path.read_text(), manual)

    def test_file_handler_categories_use_key_not_language(self):
        for key, expected in (("photos", "Graphics;Viewer;"), ("wmplayer", "AudioVideo;Player;"),
                              ("winword", "Office;")):
            path = self.d / f"guesthouse-{self.token}-{key}.desktop"
            text = ("[Desktop Entry]\nType=Application\nX-Guesthouse-Owner=" + self.token +
                    "\nName=Aplicación\nCategories=Utility;\n")
            path.write_text(text)
            self.assertTrue(v.apply_menu("work", self.token, self.d, {}, True))
            self.assertIn("\nCategories=" + expected + "\n", path.read_text())
