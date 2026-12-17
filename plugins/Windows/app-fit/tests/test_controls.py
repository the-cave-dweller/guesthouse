import os
from pathlib import Path
import sys
import unittest
import tempfile
import tomllib
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bin"))
import controls
import notices
import plasma
import visibility


class Integration(unittest.TestCase):
    def test_desktop_locale_when_the_host_uses_a_c_locale(self):
        with patch.dict(os.environ, {"LANG": "es_MX.UTF-8", "LC_ALL": "C.UTF-8"}, clear=True):
            self.assertTrue(visibility.spanish())
            os.environ["LANGUAGE"] = "en_US"
            self.assertFalse(visibility.spanish())

    def test_transparency_implies_performance(self):
        self.assertTrue(plasma.Desktop.high_performance({"transparency": True}))
        self.assertFalse(plasma.Desktop.high_performance({"transparency": False}))
        self.assertFalse(plasma.Desktop.high_performance({}))

    def test_floating_bar_is_independent_and_opt_in(self):
        with (Path(__file__).resolve().parents[1] / "plugin.toml").open("rb") as f:
            settings = {s["key"]: s for s in tomllib.load(f)["setting"]}
        self.assertFalse(settings["floating_title"]["default"])
        self.assertIn("floating_title", controls.TOGGLES)
        self.assertNotIn("adaptive_theme", settings)
        self.assertNotIn("adaptive_theme", controls.TOGGLES)
        desktop = plasma.Desktop.__new__(plasma.Desktop)
        desktop.machine = "machine-a"
        with tempfile.TemporaryDirectory() as tmp, patch.dict(os.environ, {"GUESTHOUSE_PLUGIN_STATE": tmp}):
            path = plasma.pointer_file(desktop.machine)
            for floating, transparency, blur in [(False, True, True), (True, True, False),
                                                  (True, False, False), (False, False, True)]:
                desktop.options = dict(floating_title=floating, transparency=transparency, title_blur=blur)
                desktop.set_pointer()
                self.assertEqual(path.with_suffix(".floating").is_file(), floating)
                self.assertEqual(path.with_suffix(".coverage").is_file(), transparency)
                self.assertEqual(path.with_suffix(".no-blur").is_file(), not blur)
                self.assertEqual(desktop.high_performance(desktop.options), transparency)
                self.assertFalse(plasma.pointer_file("machine-b").with_suffix(".floating").exists())

    def test_tiles_are_bound_to_the_viewer(self):
        geometry = (800, 530, 639, 32, 224, 82, 751)
        script = controls.tile_script(45, "TopLeft", geometry)
        self.assertIn("p.x < r.x + 863", script)
        self.assertIn("x:r.x + 751", script)
        self.assertNotIn("windowAt(workspace.cursorPos", script)
        with self.assertRaises(ValueError):
            controls.tile_script(45, "TopLeft", (*geometry[:-1], 800))
        self.assertIn("workspace.slotWindowQuickTile", script)
        self.assertIn("w.pid === 45", script)
        self.assertIn("under[0] === w", script)
        self.assertIn("owners.length === 1", script)
        for name in ("Left", "Right", "Top", "Bottom", "TopLeft", "TopRight", "BottomLeft",
                     "BottomRight", "WideLeft", "LeftThird", "MiddleThird", "RightThird"):
            script = controls.tile_script(45, name, geometry)
            self.assertIn("workspace.slotWindowQuickTile", script)
            self.assertLess(script.index("w.tile.unmanage(w)"), script.index("workspace.slotWindowQuickTile"))
            self.assertLess(script.index("workspace.clientArea(KWin.MaximizeArea, w)"), script.index("w.tile = null"))
            self.assertLess(script.index("w.setMaximize"), script.index("w.frameGeometry = target"))
        with self.assertRaises(ValueError):
            controls.tile_script(45, "Top();workspace.slotWindowClose", geometry)

    def test_every_tile_is_absolute_and_uses_the_owners_current_output(self):
        import json
        import shutil
        import subprocess
        if not shutil.which("node"):
            self.skipTest("JavaScript runtime unavailable")
        expected = {
            "Left": [0, 0, 501, 713], "Right": [501, 0, 500, 713],
            "Top": [0, 0, 1001, 357], "Bottom": [0, 357, 1001, 356],
            "TopLeft": [0, 0, 501, 357], "TopRight": [501, 0, 500, 357],
            "BottomLeft": [0, 357, 501, 356], "BottomRight": [501, 357, 500, 356],
            "LeftThird": [0, 0, 334, 713], "MiddleThird": [334, 0, 333, 713],
            "RightThird": [667, 0, 334, 713], "WideLeft": [0, 0, 667, 713],
        }
        scripts = {key: controls.tile_script(45, key, (800, 530, 639, 32, 224, 82, 751))
                   for key in expected}
        test = """
        const KWin={MaximizeArea:1};
        const w={pid:45,normalWindow:true,resizeable:true,toString:()=>"KWin::XdgToplevelWindow(qa)",
                 setMaximize(){this.maximizeMode=0}};
        const workspace={windowList:()=>[w],windowAt:()=>[w],cursorPos:{x:714,y:69},
                         clientArea:(key,owner)=>owner.output};
        for (const x of [-1537, 0, 2049]) for(const [key,script] of Object.entries(scripts)) {
          for (const previous of [null,{},{}]) {
            w.frameGeometry={x:0,y:0,width:800,height:530};
            w.output={x,y:-47,width:1001,height:713};
            w.maximizeMode=previous?0:3; w.tile=previous;
            eval(script);
            const r=w.frameGeometry;
            if (w.tile || w.maximizeMode || JSON.stringify([r.x-x,r.y+47,r.width,r.height]) !==
                JSON.stringify(expected[key])) throw Error(key);
          }
        }
        const free={x:0,y:0,width:800,height:530};
        w.frameGeometry=free; w.output={x:0,y:0,width:1001,height:713};
        for (const side of Object.keys(expected).slice(0,8)) {
          workspace["slotWindowQuickTile"+side]=function() {
            if(w.tile || this.activeWindow!==w) throw Error("previous edge still active");
            const saved=w.frameGeometry;
            w.tile={unmanage(owner){owner.tile=null; owner.frameGeometry=saved}};
          };
        }
        for (const [key,script] of Object.entries(scripts)) {
          // A new popup is measured relative to the new extent.
          w.frameGeometry={...w.frameGeometry,width:800,height:530};
          workspace.cursorPos={x:w.frameGeometry.x+714,y:w.frameGeometry.y+69};
          eval(script);
          const r=w.frameGeometry;
          if(!w.tile || JSON.stringify([r.x,r.y,r.width,r.height])!==JSON.stringify(expected[key])) throw Error(key);
        }
        w.tile.unmanage(w);
        if(JSON.stringify(w.frameGeometry)!==JSON.stringify(free)) throw Error("lost restore size");
        workspace.cursorPos={x:714,y:69};
        for (const limits of [{minSize:{width:650,height:200}}, {maxSize:{width:1000,height:620}}]) {
          Object.assign(w,limits);
          eval(scripts.Left);
          if(w.tile || JSON.stringify(w.frameGeometry)!==JSON.stringify(free)) throw Error("invalid tile");
          delete w.minSize; delete w.maxSize;
        }
        """
        subprocess.run(["node", "-e", "const expected=" + json.dumps(expected) +
                        ",scripts=" + json.dumps(scripts) + ";" + test], check=True, timeout=10)

    @patch("notices.panel.pin")
    @patch("notices.catalogue")
    def test_pin_requests_resolve_again_on_click(self, catalogue, pin):
        actions = {}
        row = (Path("guesthouse-zen.desktop"), "key", "X-Guesthouse-Program=Zen", "Zen", "icon", False)
        catalogue.return_value = [row]
        event = dict(kind="pin", lines=["¿Deseas anclar Zen a la barra?", "Esta solicitud procede de Zen."])
        self.assertTrue(notices.publish("lab", event, lambda *_: 7, actions))
        pin.assert_not_called()
        self.assertFalse(notices.perform("lab", actions, 7, "defaults"))
        catalogue.return_value = []
        self.assertFalse(notices.perform("lab", actions, 7, "pin"))
        self.assertTrue(notices.publish("lab", event, lambda *_: 7, actions))
        self.assertNotIn(7, actions)
        self.assertFalse(notices.publish("lab", event, lambda *_: 0, actions))
        pin.assert_not_called()
        catalogue.return_value = [row]
        self.assertTrue(notices.publish("lab", event, lambda *_: 9, actions))
        self.assertTrue(notices.perform("lab", actions, 9, "pin"))
        self.assertFalse(notices.perform("lab", actions, 9, "pin"))
        pin.assert_called_once()

    @patch("notices.subprocess.Popen")
    def test_defaults_only_open_settings_on_explicit_request(self, start):
        actions = {}
        self.assertFalse(notices.publish("lab", dict(kind="other", lines=["Test"]), lambda *_: 1, actions))
        event = dict(kind="defaults", lines=["¿Usar otro navegador predeterminado?"])
        self.assertTrue(notices.publish("lab", event, lambda *_: 5, actions))
        start.assert_not_called()
        self.assertTrue(notices.perform("lab", actions, 5, "defaults"))
        self.assertEqual(start.call_args.args[0], ["kcmshell6","kcm_componentchooser"])
        self.assertFalse(notices.perform("lab", actions, 5, "windows-defaults"))
        self.assertTrue(notices.publish("lab", event, lambda *_: 6, actions))
        self.assertTrue(notices.perform("lab", actions, 6, "windows-defaults"))
        self.assertEqual(start.call_args.args[0][1:], ["lab", "default-settings"])
