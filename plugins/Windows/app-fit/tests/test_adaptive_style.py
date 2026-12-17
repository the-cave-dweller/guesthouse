"""Exercise the installed Qt styles in disposable Plasma configurations."""
from pathlib import Path
import json
import os
import subprocess
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bin"))
import adaptive_style


class AdaptiveStyleTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        self.config = root / ".config"
        self.config.mkdir()
        self.data = root / ".local/share"
        self.env = dict(os.environ, HOME=str(root), XDG_CONFIG_HOME=str(self.config),
                        XDG_DATA_HOME=str(self.data), XDG_CACHE_HOME=str(root / ".cache"),
                        XDG_CONFIG_DIRS=str(self.config / "kdedefaults"),
                        QT_QPA_PLATFORM="offscreen", QT_SCALE_FACTOR="1",
                        DBUS_SESSION_BUS_ADDRESS="unix:path=" + str(root / "no-bus"))
        self.env.pop("QT_STYLE_OVERRIDE", None)

    def write(self, relative, text):
        file = self.config / relative
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text, encoding="utf-8")

    def test_watch_style_and_decoration_independently(self):
        self.write("kdeglobals", "[KDE]\nwidgetStyle=FutureTheme\n")
        previous = adaptive_style.settings(self.env)[0]
        for path in ("darklyrc", "klassy/klassyrc", "kwinrc", "kdedefaults/kwinrc",
                     "futurethemerc", "futuretheme/futurethemerc"):
            self.write(path, "[Style]\n")
            current = adaptive_style.settings(self.env)[0]
            self.assertNotEqual(current, previous, path)
            previous = current

    def test_global_defaults_and_explicit_accent(self):
        defaults = self.data / "plasma/look-and-feel/example/contents/defaults"
        defaults.parent.mkdir(parents=True)
        defaults.write_text("[kdeglobals][General]\nColorScheme=Private\n"
                            "[kdeglobals][KDE]\nwidgetStyle=Klassy\n")
        self.write("kdeglobals", "[KDE]\nLookAndFeelPackage=example\n"
                   "[Colors:Selection]\nBackgroundNormal=4,5,6\n")
        before = adaptive_style.settings(self.env)[0]
        scheme = self.data / "color-schemes/Private.colors"
        scheme.parent.mkdir(parents=True)
        scheme.write_text("[Colors:Selection]\nBackgroundNormal=1,2,3\n"
                          "[Colors:Window]\nBackgroundNormal=20,30,40\n"
                          "[KDE]\nwidgetStyle=Other\n")
        current, config, _ = adaptive_style.settings(self.env)
        self.assertNotEqual(current, before)
        self.assertEqual(current[:3], ("Klassy", "", "example"))
        self.assertEqual(config.get("Colors:Selection", "BackgroundNormal"), "4,5,6")
        self.assertEqual(config.get("Colors:Window", "BackgroundNormal"), "20,30,40")
        self.assertEqual(config.scheme_path, scheme)
        self.assertFalse(config.has_option("KDE", "widgetStyle"))

    def test_kvantum_svg_is_part_of_the_signature(self):
        self.write("kdeglobals", "[KDE]\nwidgetStyle=kvantum\n")
        self.write("Kvantum/kvantum.kvconfig", "[General]\ntheme=A\n")
        self.write("Kvantum/A/A.kvconfig", "[%General]\nblurring=true\n")
        previous, _, kv = adaptive_style.settings(self.env)
        self.assertTrue(kv.getboolean("%General", "blurring"))
        self.write("Kvantum/A/A.svg", "<svg/>")
        self.assertNotEqual(adaptive_style.settings(self.env)[0], previous)

    def profile(self, style):
        try:
            from PySide6.QtWidgets import QStyleFactory
        except ImportError:
            self.skipTest("Qt 6 bindings unavailable")
        if style not in QStyleFactory.keys():
            self.skipTest(f"{style} unavailable")
        self.write("kdeglobals", f"[KDE]\nwidgetStyle={style}\n"
                   "[Colors:Header]\nBackgroundNormal=41,44,48\nForegroundNormal=252,252,252\n"
                   "[Colors:Header][Inactive]\nBackgroundNormal=32,35,38\nForegroundNormal=240,240,240\n"
                   "[Colors:Window]\nBackgroundNormal=32,35,38\nForegroundNormal=252,252,252\n")
        output = subprocess.check_output(
            [sys.executable, "-B", adaptive_style.__file__, "--profile"], timeout=8, env=self.env)
        return json.loads(output)

    def test_kvantum_dark_keeps_alpha_out_of_the_rgb_channels(self):
        self.write("Kvantum/kvantum.kvconfig", "[General]\ntheme=A\n")
        self.write("Kvantum/A/A.kvconfig", "[GeneralColors]\nwindow.color=#141418ff\n"
                   "window.text.color=#ffffffc8\nbase.color=#0000006e\nbutton.color=#f6f6f6\n")
        result = self.profile("kvantum")
        self.assertEqual((result["window"], result["base"], result["text"]),
                         ("#141418", "#000000", "#ffffff"))
        self.assertIn(len(result["tab"]), (0, 17 * 32 * 8))

    def test_darkly_toolbar_alpha_does_not_accumulate_menu_opacity(self):
        self.write("darklyrc", "[Style]\nToolBarOpacity=70\nMenuBarOpacity=55\nMenuOpacity=31\n")
        profile = self.profile("Darkly")
        self.assertAlmostEqual(profile["alpha"], 255*.70, delta=1)
        self.assertTrue(profile["blur"])
        self.write("darklyrc", "[Style]\nToolBarOpacity=100\nMenuOpacity=31\n")
        profile = self.profile("Darkly")
        self.assertEqual(profile["alpha"], 255)
        self.assertFalse(profile["blur"])

    def test_klassy_header_tracks_focus_and_maximize(self):
        options = ("[TitleBarOpacity]\nTitleBarOpacityActive=65\nTitleBarOpacityInactive=35\n"
                   "OverrideTitleBarOpacityActive=true\nOverrideTitleBarOpacityInactive=true\n"
                   "OpaqueMaximizedTitleBars=true\nBlurTransparentTitleBars=false\n")
        self.write("klassy/klassyrc", options + "ApplyOpacityToHeader=true\n")
        profile = self.profile("Klassy")
        self.assertAlmostEqual(profile["alpha"], 255*.65, delta=1)
        self.assertAlmostEqual(profile["inactive"]["alpha"], 255*.35, delta=1)
        self.assertEqual(profile["maximized"]["alpha"], 255)
        self.assertFalse(profile["blur"])
        self.write("klassy/klassyrc", options + "ApplyOpacityToHeader=false\n")
        profile = self.profile("Klassy")
        self.assertEqual(profile["alpha"], 255)
        self.assertEqual(profile["inactive"]["alpha"], 255)

    def test_preview_keeps_opaque_body_when_only_header_is_transparent(self):
        self.write("darklyrc", "[Style]\nToolBarOpacity=60\n")
        profile = self.profile("Darkly")
        self.assertLess(profile["alpha"], 255)
        preview = json.loads(subprocess.check_output(
            [sys.executable, "-B", adaptive_style.__file__], timeout=8, env=self.env))
        self.assertEqual(preview["alpha"], 255)
        self.assertEqual(set(preview["parts"]), {
            "surface", "button0", "button1", "check0", "check1", "field", "progress30", "progress75"})
