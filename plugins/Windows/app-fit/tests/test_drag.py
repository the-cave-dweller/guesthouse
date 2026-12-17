from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bin"))
import drag


class Drag(unittest.TestCase):
    def test_only_real_shared_items(self):
        with tempfile.TemporaryDirectory() as td:
            base = Path(td)
            folder = base / "PICTURES"
            folder.mkdir()
            item = folder / "fóto #1.png"
            item.touch()
            (folder / "alias").symlink_to(item)
            plan = dict(root=td, dirs={"PICTURES": "local"}, personal=True)
            name = "PICTURES/" + item.name
            self.assertFalse(drag.resolve(plan, [name]))
            with patch.object(Path, "is_mount", return_value=True):
                self.assertEqual(drag.resolve(plan, [name]), [item])
                for bad in ["/etc/passwd", "PICTURES", "PICTURES/../no", "PICTURES/.hidden",
                            "PICTURES//x", "PICTURES/alias", "DOCUMENTS/other", name]:
                    self.assertFalse(drag.resolve(plan, [name, bad]))
                self.assertFalse(drag.resolve(dict(plan, remove=True), [name]))

    def test_documents_use_icons_even_when_decoding_fails(self):
        from unittest.mock import MagicMock
        data = MagicMock()
        data.document.return_value = b"icon"
        with patch.dict(sys.modules, icons=data), patch.dict(drag.os.environ):
            self.assertEqual(drag.preview(Path("plain.txt")), b"icon")
            with patch.object(drag, "thumbnail", side_effect=OSError):
                self.assertEqual(drag.preview(Path("broken.jpg")), b"icon")
            with patch.object(drag, "thumbnail", return_value=bytes(144*144*4)):
                self.assertEqual(drag.preview(Path("empty.png")), b"icon")
            self.assertEqual(data.document.call_count, 3)

    def test_shell_bitmap_is_bounded_and_preserves_alpha_and_colour(self):
        import base64
        pixels = bytes((20, 40, 120, 150)) * (32 * 32)
        data = drag.shell_visual(base64.b64encode(pixels).decode())
        self.assertEqual(len(data), 144 * 144 * 4)
        self.assertEqual(data[:4], bytes(4))
        i = (72*144 + 72) * 4
        self.assertGreater(data[i], data[i+2])
        self.assertTrue(100 < data[i+3] < 150)
        for invalid in [None, "???", base64.b64encode(bytes(4096)).decode(),
                        base64.b64encode(bytes((0, 1, 255, 8))*256).decode(), "x"*49153]:
            self.assertFalse(drag.shell_visual(invalid))

    def test_guest_folder_uses_active_theme_without_granting_a_path(self):
        from io import BytesIO
        from unittest.mock import MagicMock
        with tempfile.TemporaryDirectory() as td:
            marker = Path(td) / "guest.cursor"
            marker.with_suffix(".folders.json").write_text(drag.json.dumps(dict(root=td, personal=True)))
            for enabled, available, expected in [(False, b"plasma", b"win"),
                                                 (True, b"plasma", b"plasma"), (True, b"", None)]:
                if enabled:
                    marker.with_suffix(".places").touch()
                with patch.dict(drag.os.environ, GUESTHOUSE_APP_CURSOR_FILE=str(marker)), \
                        patch.object(drag, "selection", return_value={"visual":"shell","paths":[], "folder":True}), \
                        patch.object(drag, "shell_visual", return_value=b"win"), \
                        patch.object(drag, "themed_visual", return_value=available) as themed, \
                        patch.object(drag.sys, "stdout", MagicMock(buffer=BytesIO())):
                    drag.main("1234")
                    self.assertEqual(drag.sys.stdout.buffer.getvalue(), b"[]\n" + expected if expected else b"")
                    self.assertEqual(themed.called, enabled)

    def test_cached_folder_is_per_machine_and_rejects_truncation(self):
        with tempfile.TemporaryDirectory() as td:
            marker = Path(td) / "guest.cursor"
            cache = marker.with_suffix(".drag") / "folder"
            cache.parent.mkdir()
            pixels = bytes((20, 150, 210, 255)) * (144 * 144)
            cache.write_bytes(pixels)
            self.assertEqual(drag.folder_visual(marker), pixels)
            self.assertFalse(drag.folder_visual(Path(td) / "other.cursor"))
            for invalid in (pixels[:-1], bytes(len(pixels)), pixels + b"x"):
                cache.write_bytes(invalid)
                self.assertFalse(drag.folder_visual(marker))

    def test_home_visual_is_not_a_path_and_never_uses_the_host_icon(self):
        from io import BytesIO
        from unittest.mock import MagicMock
        with tempfile.TemporaryDirectory() as td:
            marker = Path(td)/"guest.cursor"
            marker.with_suffix(".folders.json").write_text(drag.json.dumps(dict(root=td, personal=True)))
            with patch.dict(drag.os.environ, GUESTHOUSE_APP_CURSOR_FILE=str(marker)), \
                    patch.object(drag, "selection", return_value={"visual":"shell","paths":[]}), \
                    patch.object(drag, "shell_visual", return_value=b"icon"), \
                    patch.object(drag, "preview") as fallback, patch.object(drag.sys, "stdout", MagicMock(buffer=BytesIO())):
                drag.main("1234")
                self.assertEqual(drag.sys.stdout.buffer.getvalue(), b"[]\nicon")
                fallback.assert_not_called()
