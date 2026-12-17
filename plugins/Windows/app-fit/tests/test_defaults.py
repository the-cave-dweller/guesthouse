import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bin"))
import defaults


class DefaultApps(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name).resolve()

    def test_only_web_mail_and_regular_shared_documents(self):
        for uri in ("https://example.invalid/a?q=x%20y&b=3", "http://[::1]/", "mailto:a@example.invalid"):
            self.assertEqual(defaults.resolve(self.root, uri)[1], uri)
        doc = self.root / "Résumé 1.ODT"
        doc.write_text("example")
        self.assertEqual(defaults.resolve(self.root, "file/" + doc.name)[:2], (".odt", str(doc)))
        (self.root / "alias.pdf").symlink_to(doc)
        (self.root / "test.exe").touch()
        (self.root / "test.txt").mkdir()
        for request in ("file:///etc/passwd", "file//etc/passwd", "file/../outside.pdf",
                        "file/alias.pdf", "file/test.exe", "file/test.txt", "file/.private",
                        "mailto:bad%0d%0a@example.invalid", "https://user@host/path",
                        "http://", "https://host\\@foo", "https://host\nx", "https://bad:port",
                        "javascript:alert(1)", "data:text/html,x", "https://a/" + "x"*8192):
            with self.subTest(request=request[:40]), self.assertRaises((ValueError, OSError)):
                defaults.resolve(self.root, request)

    def test_queue_reads_once_and_does_not_follow_links(self):
        box = defaults.Inbox(self.root)
        self.addCleanup(box.close)
        name = box.path / ("b"*32 + ".txt")
        tmp = name.with_suffix(".tmp")
        tmp.write_text("https://example.invalid")
        self.assertIsNone(box.receive())
        tmp.rename(name)
        self.assertEqual(box.receive(), "https://example.invalid")
        self.assertIsNone(box.receive())
        name.write_bytes(b"x" * (defaults.LIMIT + 1))
        self.assertIsNone(box.receive())
        target = self.root / "private"
        target.write_text("original")
        name.symlink_to(target)
        with self.assertRaises(OSError):
            box.receive()
        self.assertEqual(target.read_text(), "original")
        os.link(target, name)
        self.assertIsNone(box.receive())
        os.mkfifo(name)
        self.assertIsNone(box.receive())

    def test_native_excludes_both_generated_launcher_families(self):
        app = Mock()
        app.has_key.return_value = False
        app.get_executable.return_value = "browser"
        for desktop in ("guesthouse-xyz-mediaplayer.desktop", "ghlab-program.desktop"):
            app.get_id.return_value = desktop
            self.assertFalse(defaults.native(app))
        app.get_id.return_value = "real.desktop"
        self.assertTrue(defaults.native(app))
        app.has_key.side_effect = lambda k: k == "X-Guesthouse-Owner"
        self.assertFalse(defaults.native(app))

    def test_update_remove_last_and_disable_leave_no_stale_route(self):
        launch, status = Mock(), Mock()
        share = {"share": str(self.root), "share-read-only": "off"}
        marker = self.root / "enabled"
        bridge = defaults.Defaults("pc", "1"*20, {"HOME": str(self.root)}, marker, lambda m: share, launch)
        self.addCleanup(bridge.pool.shutdown)
        self.addCleanup(bridge.stop)
        bridge.tick(True, False, 0, status)
        launch.assert_not_called()
        bridge.sync({"https": "Browser", ".pdf": "Reader"})
        queue = bridge.box.path
        bridge.sync({"https": "Browser", ".pdf": "Reader"})
        self.assertEqual(launch.call_count, 1)
        bridge.sync({"https": "Other"})
        self.assertEqual(launch.call_args.args[2]["apps"], {"https": "Other"})
        self.assertEqual(queue, bridge.box.path)
        bridge.sync({})
        self.assertTrue(launch.call_args.args[2]["remove"])
        self.assertFalse(queue.exists())
        self.assertFalse(marker.exists())
        bridge.sync({".jpg": "Viewer"})
        self.assertNotEqual(queue, bridge.box.path)
        bridge.tick(True, False, 1, status)
        self.assertFalse(marker.exists())
        share["share-read-only"] = "on"
        with self.assertRaises(ValueError):
            bridge.sync({"https": "Test"})

    def test_detect_creating_and_removing_kde_associations(self):
        env = {"HOME": str(self.root)}
        old = tuple(defaults.versions(env))
        path = self.root / ".config/kde-mimeapps.list"
        path.parent.mkdir()
        path.touch()
        self.assertNotEqual(tuple(defaults.versions(env)), old)
        path.unlink()
        self.assertEqual(tuple(defaults.versions(env)), old)

    def test_direct_open_rechecks_handler_and_document(self):
        try:
            from gi.repository import Gio
        except ImportError:
            self.skipTest("requires Python GObject")
        app = Mock()
        app.equal.side_effect = lambda current: current is app
        target = "https://example.invalid/test?a=1&x=2"
        with patch.object(defaults, "handler", return_value=app) as handler:
            handler.side_effect = [app, None]
            with self.assertRaises(ValueError):
                defaults.dispatch("pc", self.root, target)
            app.launch_uris.assert_not_called()
            handler.side_effect = None
            defaults.dispatch("pc", self.root, target)
            app.launch_uris.assert_called_once_with([target], None)
            path = self.root / "demo.txt"
            path.write_text("a")
            def change_document(kind):
                path.write_text("changed")
                return app
            handler.side_effect = change_document
            with self.assertRaises(ValueError):
                defaults.dispatch("pc", self.root, "file/demo.txt")
            app.launch.assert_not_called()
            handler.side_effect = None
            defaults.dispatch("pc", self.root, "file/demo.txt")
            self.assertEqual(app.launch.call_args.args[0][0].get_path(), str(path))
