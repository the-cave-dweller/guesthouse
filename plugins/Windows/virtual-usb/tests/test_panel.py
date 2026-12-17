"""Exercise the real picker offscreen with a fake tray and a synthetic inventory."""
import os
from pathlib import Path
import sys
import tempfile
import threading
import time
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bin"))
try:
    from PySide6.QtCore import Qt
    from PySide6.QtWidgets import QApplication, QSystemTrayIcon
    import panel
    from sources import Source
except ModuleNotFoundError as exc:
    if exc.name != "PySide6":
        raise
    raise unittest.SkipTest("PySide6 is not installed") from exc


class PickerTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        if QApplication.instance():
            raise unittest.SkipTest("Run picker tests in an isolated Qt process")
        home = cls.enterClassContext(tempfile.TemporaryDirectory())
        cls.enterClassContext(patch.dict(os.environ, HOME=home, XDG_RUNTIME_DIR=home,
                                         QT_QPA_PLATFORM="offscreen", QT_QPA_PLATFORMTHEME="generic",
                                         DBUS_SESSION_BUS_ADDRESS=f"unix:path={home}/absent",
                                         PIPEWIRE_REMOTE="absent", LANGUAGE="es_MX:en"))
        cls.app = QApplication([])
        cls.app.setQuitOnLastWindowClosed(False)

    def setUp(self):
        self.mic = Source("mic-a", "Nube microphone", "mic", "100")
        self.camera = Source("camera-a", "Estudio camera", "camera", "200")
        self.discover = self.enterContext(patch.object(panel.sources, "discover",
                                                       return_value=[self.mic, self.camera]))
        self.tray = Mock()
        tray_class = self.enterContext(patch.object(panel, "QSystemTrayIcon", return_value=self.tray))
        tray_class.Trigger = QSystemTrayIcon.Trigger
        tray_class.DoubleClick = QSystemTrayIcon.DoubleClick
        self.connected, self.disconnected = Mock(), Mock()

    def make_panel(self):
        self.p = panel.Panel("Windows Demo", self.connected, self.disconnected)
        self.addCleanup(self.p.deleteLater)
        self.addCleanup(self.p.close)
        self.addCleanup(self.p._shutdown)
        return self.p

    def wait_for_scan(self):
        end = time.monotonic() + 2
        while self.p.future is not None:
            self.app.processEvents()
            if time.monotonic() > end:
                self.fail("The picker never received its inventory")
            time.sleep(0.005)

    def test_device_discovery_is_explicit_and_never_picks_a_default(self):
        p = self.make_panel()
        self.assertFalse(p.isVisible())
        self.discover.assert_not_called()
        self.tray.setVisible.assert_not_called()
        p.show_picker()
        self.wait_for_scan()
        self.assertIn("Windows Demo", p.windowTitle())
        for select, button, status in p.rows.values():
            self.assertEqual(select.count(), 1)
            self.assertEqual(select.currentIndex(), -1)
            self.assertFalse(button.isEnabled())
            self.assertEqual(status.text(), "Sin compartir")
        select, button, _ = p.rows["mic"]
        select.setCurrentIndex(0)
        self.connected.assert_not_called()
        self.assertEqual(button.text(), "Compartir")
        button.click()
        self.connected.assert_called_once_with(self.mic)
        self.discover.assert_called_once()

    def test_inventory_runs_off_thread_and_refresh_clears_unsent_choice(self):
        unblock = threading.Event()
        self.addCleanup(unblock.set)
        called = threading.Event()
        threads = []

        def scan():
            threads.append(threading.get_ident())
            called.set()
            unblock.wait(1)
            return [self.camera]
        self.discover.side_effect = scan
        p = self.make_panel()
        p.show_picker()
        self.assertTrue(called.wait(0.5))
        self.assertNotEqual(threads, [threading.get_ident()])
        self.assertFalse(p.refresh.isEnabled())
        self.assertFalse(p.rows["camera"][1].isEnabled())
        unblock.set()
        self.wait_for_scan()
        p.rows["camera"][0].setCurrentIndex(0)
        p.refresh.click()
        self.wait_for_scan()
        self.assertEqual(p.rows["camera"][0].currentIndex(), -1)
        self.assertFalse(p.rows["mic"][0].isEnabled())
        self.connected.assert_not_called()

    def test_close_keeps_sharing_and_tray_opens_and_disconnects(self):
        p = self.make_panel()
        p.show_picker()
        p.update_state("camera", self.camera, "connecting")
        self.wait_for_scan()
        self.assertFalse(p.rows["camera"][0].isEnabled())
        self.assertTrue(p.device_labels["camera"].isVisible())
        self.assertEqual(p.device_labels["camera"].text(), "Estudio")
        p.update_state("camera", self.camera, "ready")
        self.assertFalse(p.rows["camera"][2].font().bold())
        p.close()
        self.disconnected.assert_not_called()
        self.tray.setVisible.assert_called_with(True)
        self.assertTrue(p.stop_actions["camera"].isVisible())
        self.assertFalse(p.stop_actions["mic"].isVisible())
        p.update_state("camera", self.camera, "active")
        self.assertTrue(p.rows["camera"][2].font().bold())
        tip = self.tray.setToolTip.call_args.args[0]
        self.assertIn("En uso por Windows", tip)
        self.assertIn("Estudio", tip)
        self.assertFalse(self.tray.setIcon.call_args.args[0].isNull())
        self.tray.activated.connect.call_args.args[0](QSystemTrayIcon.Trigger)
        self.wait_for_scan()
        self.assertTrue(p.isVisible())
        p.stop_actions["camera"].trigger()
        self.disconnected.assert_called_once_with("camera")
        p.update_state("camera", None, "idle")
        self.tray.setVisible.assert_called_with(False)
        self.assertEqual(p.rows["camera"][0].currentIndex(), -1)
        self.assertTrue(p.rows["camera"][0].isVisible())
        self.assertFalse(p.device_labels["camera"].isVisible())

    def test_only_last_disconnect_hides_the_indicator(self):
        p = self.make_panel()
        p.update_state("camera", self.camera, "active")
        p.update_state("mic", self.mic, "ready")
        self.assertTrue(all(a.isVisible() for a in p.stop_actions.values()))
        p.rows["camera"][1].click()
        self.disconnected.assert_called_once_with("camera")
        p.update_state("camera", None, "idle")
        self.tray.setVisible.assert_called_with(True)
        tip = self.tray.setToolTip.call_args.args[0]
        self.assertNotIn("Estudio", tip)
        self.assertIn("Nube", tip)
        p.update_state("mic", None, "error", "Micrófono desconectado")
        self.tray.setVisible.assert_called_with(False)
        self.assertEqual(p.rows["mic"][2].text(), "Micrófono desconectado")
        self.discover.assert_not_called()

    def test_english_failure_is_plain_text_and_does_not_keep_last_inventory(self):
        with patch.dict(os.environ, LANGUAGE="en_GB"):
            p = self.make_panel()
        self.assertEqual(p.rows["camera"][1].text(), "Share")
        p.show_picker()
        self.wait_for_scan()
        self.discover.side_effect = OSError("unavailable")
        p.refresh.click()
        self.wait_for_scan()
        self.assertFalse(p.rows["mic"][0].isEnabled())
        p.update_state("mic", None, "error", "<b>Device disconnected</b>")
        status = p.rows["mic"][2]
        self.assertEqual(status.textFormat(), Qt.PlainText)
        self.assertEqual(status.text(), "<b>Device disconnected</b>")

    def test_same_label_keeps_individual_device_identity(self):
        other = Source("mic-b", self.mic.name, "mic", "333")
        self.discover.return_value = [self.mic, other]
        p = self.make_panel()
        p.show_picker()
        self.wait_for_scan()
        select, button, _ = p.rows["mic"]
        self.assertNotEqual(select.itemText(0), select.itemText(1))
        select.setCurrentIndex(1)
        button.click()
        self.connected.assert_called_once_with(other)
        p.update_state("mic", other, "ready")
        self.assertEqual(p.device_labels["mic"].text(), "Nube (2)")
        self.assertIn("Nube (2)", self.tray.setToolTip.call_args.args[0])

    def test_retry_while_disconnecting_and_localized_error(self):
        p = self.make_panel()
        p.show_picker()
        self.wait_for_scan()
        select, button, status = p.rows["camera"]
        p.update_state("camera", self.camera, "connecting")
        button.click()
        self.disconnected.assert_called_once_with("camera")
        p.update_state("camera", None, "idle")
        select.setCurrentIndex(0)
        button.click()  # Host may still be waiting for the canceled device to detach.
        self.assertTrue(button.isEnabled())
        self.connected.side_effect = lambda source: p.update_state("camera", source, "connecting")
        button.click()
        self.assertEqual(self.connected.call_count, 2)
        self.assertEqual(button.text(), "Desconectar")
        p.update_state("camera", None, "error", "Selected PipeWire source is no longer available")
        self.assertIn("Actualiza la lista", status.text())
        self.assertNotIn("PipeWire", status.text())
