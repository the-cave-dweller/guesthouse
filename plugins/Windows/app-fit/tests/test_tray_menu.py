from pathlib import Path
import base64
import json
import sys
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bin"))
import visibility


def reply(menu="12:23:34:0", **entry):
    item = dict(id="abc123abc123abc1", name="Abrir imágenes", checked=True, enabled=True, submenu=False)
    return base64.b64encode(json.dumps({"menu": menu, "items": [dict(item, **entry)]}).encode())


class TestTrayMenu(unittest.TestCase):
    def test_background_poll_yields_on_busy_agent_without_emptying_icons(self):
        with patch.object(visibility.subprocess, "check_output", return_value=b"tray-busy") as call:
            self.assertIsNone(visibility.snapshot("lab", True))
            self.assertEqual(json.loads(call.call_args.kwargs["input"]), {"background": True})
            self.assertEqual(call.call_args.kwargs["timeout"], 5)
            call.return_value = base64.b64encode(b"[]")
            self.assertEqual(visibility.snapshot("lab"), {})
            self.assertEqual(call.call_args.kwargs["input"], b"{}")
            self.assertEqual(call.call_args.kwargs["timeout"], 12)

    def test_forward_buttons_even_when_the_shell_was_collapsed(self):
        with patch.object(visibility.subprocess, "check_output", return_value=b"activated\n") as call:
            for button in ("left", "right"):
                result = visibility.tray_action("lab", "42:-1.516", "Demo", {"button": button})
                self.assertIsNone(result)
                self.assertEqual(json.loads(call.call_args.kwargs["input"]),
                                 {"activate": "42:-1.516", "name": "Demo", "button": button})

    def test_menu_comes_from_windows(self):
        token, rows = visibility.menu_reply(reply(enabled=False, submenu=True))
        self.assertEqual(token, "12:23:34:0")
        self.assertEqual(rows[0]["name"], "Abrir imágenes")
        self.assertEqual([rows[0][k] for k in ("checked", "enabled", "submenu")], [True, False, True])

    def test_reject_ambiguous_targets(self):
        for value in [b"not_base64", reply(id="0"), reply(menu="12:name"), reply(checked="true"), reply(separator=1),
                      reply(enabled=1), reply(name="a\nb"), reply(submenu=None), b"x" * 65537]:
            with self.assertRaises(ValueError):
                visibility.menu_reply(value)

    def test_dispatch_only_an_identifier(self):
        with patch.object(visibility.subprocess, "check_output", return_value=reply()) as call:
            token, rows = visibility.tray_action("lab", "12:0", "App", {"button": "right"})
            visibility.tray_action("lab", "12:0", "App", {"menu": token, "item": rows[0]["id"]})
            self.assertEqual(json.loads(call.call_args.kwargs["input"]),
                             {"activate": "12:0", "name": "App", "menu": token, "item": "abc123abc123abc1"})

    def test_opening_retries_only_before_guest_input(self):
        with patch.object(visibility.time, "sleep"), patch.object(
                visibility.subprocess, "check_output", side_effect=[b"tray-error:prepare", reply()]) as call:
            token, _ = visibility.tray_action("lab", "12:0", "App", {"button": "right"})
            self.assertEqual(token, "12:23:34:0")
            self.assertEqual(call.call_count, 2)
        for stage in ("context", "activate", "read", "command", "target", "broker", "session", "script", "unreadable"):
            with patch.object(visibility.subprocess, "check_output",
                              return_value=("tray-error:" + stage).encode()) as call:
                with self.assertRaisesRegex(RuntimeError, stage):
                    visibility.tray_action("lab", "12:0", "App", {"button": "left"})
                call.assert_called_once()

    def test_never_repeat_a_command_or_an_ambiguous_timeout(self):
        with patch.object(visibility.subprocess, "check_output", return_value=b"tray-error:prepare") as call:
            with self.assertRaises(RuntimeError):
                visibility.tray_action("lab", "12:0", "App", {"menu": "12:23:34:0", "item": "a"*16})
            call.assert_called_once()
        with patch.object(visibility.subprocess, "check_output",
                          side_effect=visibility.subprocess.TimeoutExpired("command", 12)) as call:
            with self.assertRaises(visibility.subprocess.TimeoutExpired):
                visibility.tray_action("lab", "12:0", "App", {"button": "right"})
            call.assert_called_once()

    def test_dismiss_retries_only_when_the_broker_confirmed_it_never_ran(self):
        with patch.object(visibility.time, "sleep"), patch.object(
                visibility.subprocess, "check_output", side_effect=[b"tray-error:broker", b"activated"]) as call:
            visibility.dismiss_menu("lab", "12:0", "App", "12:23:34:0")
            self.assertEqual(call.call_count, 2)
            self.assertEqual(call.call_args_list[0], call.call_args_list[1])
        with patch.object(visibility.sys, "stderr") as log, patch.object(
                visibility.subprocess, "check_output", return_value=b"tray-error:session") as call:
            visibility.dismiss_menu("lab", "12:0", "Private", "12:23:34:0")
            call.assert_called_once()
            self.assertIn("session", str(log.write.call_args_list))
            self.assertNotIn("Private", str(log.write.call_args_list))


class TestPanelMenu(unittest.TestCase):
    def setUp(self):
        try:
            from gi.repository import GLib, Gio
            from PySide6 import QtCore
        except ImportError:
            self.skipTest("Tray integration requires PySide6 and PyGObject")
        self.variant = GLib.Variant
        self.bus, self.request, self.dismiss = Mock(), Mock(), Mock()
        with patch.object(QtCore, "QTimer"):
            self.menu = visibility.TrayMenu(self.bus, self.request, self.dismiss)
        self.token, self.items = visibility.menu_reply(reply(name="Menú_uno"))

    def layout(self, parent=0, depth=1):
        result = Mock()
        self.menu.call(self.bus, ":1.2", "/Menu", self.menu.interface, "GetLayout",
                       self.variant("(iias)", (parent, depth, [])), result)
        return result.return_value.call_args.args[0].unpack()[1][2]

    def test_probe_and_opened_event_never_invoke_a_button(self):
        self.assertEqual(self.bus.register_object.call_args.args[0], "/Menu")
        self.assertEqual(self.layout(), [])
        self.menu.event(0, "opened")
        self.request.assert_not_called()
        done = Mock()
        self.menu.show(0, done)
        done.assert_not_called()
        action, complete = self.request.call_args.args
        self.assertEqual(action, {"button": "right"})
        complete((self.token, self.items))
        done.assert_called_once_with(True)
        _, props, _ = self.layout()[0]
        self.assertEqual(props["label"], "Menú__uno")
        self.assertEqual(props["toggle-state"], 1)
        self.assertEqual(self.layout(depth=0), [])

    def test_menu_from_primary_action_does_not_repeat_the_click(self):
        self.menu.publish(0, (self.token, self.items))
        self.menu.show(0, Mock())
        self.request.assert_not_called()
        self.menu.event(0, "closed")
        self.dismiss.assert_not_called()
        self.menu.event(self.layout()[0][0], "clicked")
        self.request.assert_called_once_with({"menu": self.token, "item": self.items[0]["id"]}, None)
        self.menu.cancel()
        self.dismiss.assert_not_called()

    def test_a_window_or_a_dismissed_popup_does_not_publish_a_stale_menu(self):
        self.menu.publish(0, (self.token, self.items))
        self.menu.event(0, "closed")
        complete = Mock()
        self.menu.show(0, complete)
        self.request.call_args.args[1](None)
        complete.assert_called_once_with(True)
        self.assertEqual(self.layout(), [])
        self.dismiss.assert_called_once_with(self.token)

    def test_native_separators_preserve_all_commands_and_are_never_activatable(self):
        second = dict(self.items[0], name="More", id="b"*16, separator=True, submenu=True)
        self.menu.publish(0, (self.token, [dict(self.items[0], separator=True), second]))
        first, rule, last = self.layout(depth=-1)
        self.assertEqual(first[1]["label"], "Menú__uno")
        self.assertEqual(rule[1], {"type": "separator"})
        self.assertEqual(last[1]["label"], "More")
        self.assertEqual(last[1]["children-display"], "submenu")
        self.menu.event(rule[0], "clicked")
        self.request.assert_not_called()
        self.menu.show(last[0], Mock())
        self.assertEqual(self.request.call_args.args[0], {"menu": self.token, "item": "b"*16})

    def test_expire_a_menu_plasma_never_imported(self):
        self.menu.show(0, Mock())
        self.request.call_args.args[1]((self.token, self.items))
        self.menu.expiry.start.assert_called_with(3000)
        self.menu.expiry.stop.reset_mock()
        self.layout(depth=0)
        self.menu.expiry.stop.assert_not_called()
        self.layout()
        self.menu.expiry.stop.assert_called_once()
        self.menu.event(0, "closed")
        self.menu.expiry.stop.reset_mock()
        self.layout()
        self.menu.expiry.stop.assert_not_called()

    def test_close_before_root_reply_dismisses_it(self):
        self.menu.show(0, Mock())
        self.menu.event(0, "closed")
        self.request.call_args.args[1]((self.token, self.items))
        self.dismiss.assert_called_once_with(self.token)
        self.assertEqual(self.layout(), [])

    def test_cancelled_disabled_and_stale_entries_are_inert(self):
        self.menu.publish(0, (self.token, self.items))
        old = self.layout()[0][0]
        self.menu.event(0, "closed")
        self.menu.cancel()
        self.dismiss.assert_called_once_with(self.token)
        self.menu.publish(0, visibility.menu_reply(reply(enabled=False)))
        new = self.layout()[0][0]
        self.assertNotEqual(new, old)
        for key in (old, new):
            self.menu.event(key, "clicked")
        self.request.assert_not_called()

    def test_submenu_can_wait_for_windows_and_uses_its_own_token(self):
        self.menu.publish(0, visibility.menu_reply(reply(submenu=True)))
        parent = self.layout()[0][0]
        self.bus.emit_signal.assert_called_once()
        loading, props, _ = self.layout(parent)[0]
        self.assertFalse(props["enabled"])
        self.menu.event(loading, "clicked")
        self.request.assert_not_called()
        self.menu.show(parent, Mock())
        action, complete = self.request.call_args.args
        self.assertEqual(action["menu"], self.token)
        complete(visibility.menu_reply(reply(menu="12:59:1:0", name="Anidada")))
        nested, props, _ = self.layout(parent)[0]
        self.assertEqual(props["label"], "Anidada")
        self.menu.event(nested, "clicked")
        self.assertEqual(self.request.call_args.args[0]["menu"], "12:59:1:0")

    def test_closing_during_a_submenu_request_dismisses_the_late_result(self):
        self.menu.publish(0, visibility.menu_reply(reply(submenu=True)))
        self.menu.show(self.layout()[0][0], Mock())
        complete = self.request.call_args.args[1]
        self.menu.cancel()
        complete(visibility.menu_reply(reply(menu="12:59:1:0")))
        self.dismiss.assert_called_with("12:59:1:0")
        self.assertEqual(self.layout(), [])
