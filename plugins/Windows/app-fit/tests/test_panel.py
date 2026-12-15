"""Session changes must never overwrite a Plasma user's other launchers."""
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bin"))
import panel
import plasma


class PanelTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.path = Path(temp.name)
        env = patch.dict(os.environ, GUESTHOUSE_PLUGIN_STATE=temp.name)
        env.start()
        self.addCleanup(env.stop)
        self.app = "applications:editor.desktop"
        self.entry = self.path / "editor.desktop"
        self.entry.write_text("[Desktop Entry]\nX-Guesthouse-Machine=work\n")
        self.native = "applications:linux.desktop"
        self.other = "applications:work-old.desktop"
        (self.path / "work-old.desktop").write_text("[Desktop Entry]\nX-Guesthouse-Machine=work-old\n")
        self.pins = {"1/2": [self.native, self.app, self.other], "1/3": [self.app]}
        self.controller = panel.Panel("work", "token", self.path, {})

        def live(env, changes=None):
            for key, edit in (changes or {}).items():
                if edit["before"] == ",".join(self.pins[key]):
                    self.pins[key] = edit["after"].split(",") if edit["after"] else []
            return {key: list(pins) for key, pins in self.pins.items()}
        query = patch.object(panel, "current", side_effect=live)
        self.live = query.start()
        self.addCleanup(query.stop)

    def test_late_catalogue_and_user_changes(self):
        c = self.controller
        c.tick(True, 1)
        self.entry.unlink()
        c.close("stopping")
        self.assertEqual(self.pins, {"1/2": [self.native, self.other], "1/3": []})
        self.pins["1/2"].append("preferred://browser")
        new = panel.Panel("work", "token", self.path, {})
        new.tick(True, 2)
        self.assertTrue(new.state.is_file())
        self.entry.write_text("[Desktop Entry]\nX-Guesthouse-Panel-Machine=work\n")
        new.tick(True, 6)
        self.assertEqual(self.pins["1/2"], [self.native, self.app, self.other, "preferred://browser"])
        self.assertEqual(self.pins["1/3"], [self.app])
        self.assertFalse(new.state.exists())

    def test_unpinning_or_disabling_is_respected(self):
        c = self.controller
        c.tick(False, 1)
        self.live.assert_not_called()
        c.tick(True, 2)
        c.close("disabled")
        self.assertIn(self.app, self.pins["1/2"])
        c.tick(True, 10)
        self.pins["1/2"].remove(self.app)
        c.close("nobody-signed-in")
        c.tick(True, 12)
        self.assertNotIn(self.app, self.pins["1/2"])
        self.assertFalse(c.owns("applications:../editor.desktop"))
        self.assertFalse(c.owns("file:///editor.desktop"))

    def test_whole_screen_never_probes_windows(self):
        with patch.object(plasma, "desktop_path", return_value=self.path), \
                patch.object(plasma.Desktop, "set_pointer"):
            d = plasma.Desktop("work", {"monitor": True, "open_with": True, "theme_sync": True})
            with patch.object(d.theme, "update") as theme, patch.object(d.monitor, "tick") as processes, \
                    patch.object(d.menus, "apply") as handlers:
                d.tick(True, lambda *args: None, windows=False)
                theme.assert_not_called()
                processes.assert_not_called()
                handlers.assert_not_called()
                self.assertFalse(d.active)
                d.selection.enabled = True
                with patch.object(d.selection, "stop") as release:
                    d.tick(True, lambda *args: None, windows=False)
                    release.assert_called_once_with()
