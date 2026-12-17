"""Per-profile launcher and tray visibility. All Windows UI work runs off the viewer thread."""
import base64
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import time

import plasma


def spanish():
    lang = next((os.environ[k] for k in ("LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG") if os.environ.get(k) and os.environ[k].split(".")[0] not in ("C","POSIX")), "")
    return bool(re.match(r"^es([_:.@-]|$)", lang, re.I))


def tr(es, en):
    return es if spanish() else en


def preferences(machine):
    return plasma.pointer_file(machine).with_suffix(".visibility.json")


def read(machine):
    path = preferences(machine)
    if not path.exists():
        return {"menu": {}, "tray": {}}
    if path.is_symlink() or path.stat().st_size > 1024 * 1024:
        raise ValueError("Invalid visibility file")
    obj = json.loads(path.read_bytes())
    if not isinstance(obj, dict) or not all(isinstance(obj.get(k), dict) and
        all(isinstance(v, str) for v in obj[k].values()) for k in ("menu", "tray")):
        raise ValueError("Invalid visibility settings")
    return obj


def save(machine, obj):
    plasma.atomic(preferences(machine), json.dumps(obj, ensure_ascii=False, sort_keys=True))


def launchers(machine, token, folder):
    # The label is localized and may change. Store only the stable desktop ID as the key.
    mark = "X-Guesthouse-HiddenBy=" + token
    for path in folder.glob("*.desktop"):
        try:
            meta = path.lstat()
            if (not stat.S_ISREG(meta.st_mode) or meta.st_uid != os.getuid()
                    or meta.st_size > 65536 or meta.st_nlink != 1):
                continue
            text = path.read_bytes().decode("utf-8")
        except (OSError, UnicodeError):
            continue
        lines = text.partition("\n[")[0].splitlines()
        if not lines or lines[0] != "[Desktop Entry]" or "Type=Application" not in lines:
            continue
        if not (("X-Guesthouse-Owner=" + token in lines and path.name.startswith("guesthouse-" + token + "-"))
                or ("X-Guesthouse-Machine=" + machine in lines and path.name.startswith("guesthouse-" + machine + "-"))
                or "X-Guesthouse-Panel-Machine=" + machine in lines):
            continue
        fields = dict(row.split("=", 1) for row in lines if "=" in row)
        ours = mark in lines
        if (fields.get("Hidden") == "true" or ("X-Guesthouse-HiddenBy" in fields and not ours)
                or (fields.get("NoDisplay", "false").lower() != "false" and not ours)):
            continue
        label = fields.get("Name[es]" if spanish() else "Name") or fields.get("Name", path.stem)
        yield path, meta, text, label, fields.get("Icon", ""), ours


# Use program identity, never translated labels or shell command strings.
# Keep X- categories for menus supplied by the VM alongside Plasma's groups.
CATEGORIES = {
    app: category
    for category, programs in (
        ("Network;WebBrowser;", "msedge zen firefox chrome chromium brave opera vivaldi private-browsing"),
        ("Network;", "mstsc onedrive remoteman-host-app telegram discord teams slack thunderbird"),
        ("Graphics;Viewer;", "photos microsoft-windows-photos microsoft-photos photoviewer"),
        ("Graphics;", "mspaint paint microsoft-paint photoshop snippingtool inkscape gimp"),
        ("AudioVideo;Player;", "mediaplayer wmplayer vlc microsoft-zunemusic microsoft-zunevideo spotify"),
        ("Office;", "winword excel powerpnt outlook onenote msaccess acrobat acrord32 soffice"),
        ("Game;", "steam steamwebhelper epicgameslauncher goggalaxy xbox"),
        ("Utility;TextEditor;", "notepad microsoft-windowsnotepad notepad++ wordpad"),
        ("Utility;Accessibility;", "narrator magnify livecaptions osk voiceaccess"),
        ("Utility;", "charmap calc calculator microsoft-windowscalculator 7zfm winrar"),
        ("Development;", "code devenv pycharm idea cmake-gui git-gui node python pythonw powershell-ise "
                         "appcertui appverif vkconfig-gui vkcube vulkancapsviewer"),
        ("System;TerminalEmulator;", "cmd powershell pwsh wt microsoft-windowsterminal git-bash git-cmd"),
        ("System;FileManager;", "explorer file-explorer"),
        ("Settings;", "control control-panel systemsettings msconfig iscsicpl odbcad32"),
        ("System;", "taskmgr regedit mdsched msinfo32 perfmon psr cleanmgr dfrgui recoverydrive "
                    "maintenancetool run mmc"),
    ) for app in programs.split()
}


def category(machine, token, path, fields):
    wmclass = fields.get("StartupWMClass", "").removeprefix("guesthouse-" + machine + "-")
    target = fields.get("X-Guesthouse-Target", "").replace("\\", "/").rsplit("/", 1)[-1]
    ids = [target.casefold().removesuffix(".exe"), re.sub("-[a-f0-9]{6}$", "", wmclass.casefold())]
    if fields.get("X-Guesthouse-Owner") == token:
        ids.append(path.stem.removeprefix("guesthouse-" + token + "-"))
    for item in ids:
        if item in CATEGORIES:
            return CATEGORIES[item]
        if item.endswith((".msc", "-msc")):
            return "System;"
    return ""


def with_category(machine, token, path, text, enabled):
    section = text.partition("\n[")[0]
    fields = dict(row.split("=", 1) for row in section.splitlines() if "=" in row)
    value = fields.get("Categories", "")
    if not value or section.count("\nCategories=") != 1:
        return text
    mark = "X-Guesthouse-CategorizedBy=" + token
    previous = fields.get("X-Guesthouse-PreviousCategories")
    assigned = fields.get("X-Guesthouse-AssignedCategories")
    original = value
    old = "Categories=" + value
    if "X-Guesthouse-CategorizedBy" in fields:
        if assigned != value or not previous:
            return text  # An external editor now owns this category.
        old = f"{mark}\nX-Guesthouse-PreviousCategories={previous}\nX-Guesthouse-AssignedCategories={value}\n{old}"
        if "\n" + old + "\n" not in section + "\n":
            return text
        original = previous
    elif previous is not None or assigned is not None:
        return text
    if original != "Utility;" and not re.fullmatch(r"(?:X-[a-zA-Z0-9_-]+;)+", original):
        return text
    new = "Categories=" + original
    group = category(machine, token, path, fields) if enabled else ""
    if group and group != original:
        value = (original if original.startswith("X-") else "") + group
        new = (f"{mark}\nX-Guesthouse-PreviousCategories={original}\n"
               f"X-Guesthouse-AssignedCategories={value}\nCategories={value}")
    return text.replace("\n" + old, "\n" + new, 1)


def apply_menu(machine, token, folder, hidden, classify=False):
    # Only reverse a change made by this pairing. Never run or replace an Exec field.
    changed = False
    for path, meta, text, _, _, ours in launchers(machine, token, folder):
        new = with_category(machine, token, path, text, classify)
        mark = "X-Guesthouse-HiddenBy=" + token
        if hidden is not None and (path.name in hidden) != ours:
            if ours:
                new = new.replace(mark + "\nNoDisplay=true\n", "", 1)
                new = new.replace(mark + "\nX-Guesthouse-WasVisible=true\nNoDisplay=true\n", "NoDisplay=false\n", 1)
            elif "\nNoDisplay=false\n" in new.partition("\n[")[0] + "\n":
                new = new.replace("\nNoDisplay=false\n", "\n" + mark + "\nX-Guesthouse-WasVisible=true\nNoDisplay=true\n", 1)
            else:
                new = new.replace("[Desktop Entry]\n", "[Desktop Entry]\n" + mark + "\nNoDisplay=true\n", 1)
        if new != text and path.lstat() == meta and path.read_bytes() == text.encode():
            plasma.atomic(path, new, stat.S_IMODE(meta.st_mode) & 0o777)
            changed = True
    return changed


def tray_art(value):
    """Accept only bounded PNG snapshots. The guest supplies neither filenames nor theme IDs."""
    if not isinstance(value, str) or len(value) > 10924:
        return b""
    try:
        png = base64.b64decode(value, validate=True)
    except ValueError:
        return b""
    if not 45 <= len(png) <= 8192 or not png.startswith(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"):
        return b""
    if not all(1 <= int.from_bytes(png[i:i + 4], "big") <= 128 for i in (16, 20)):
        return b""
    return png


def tray_items(rows):
    result = {}
    for row in rows[:96]:
        if not isinstance(row, dict):
            continue
        key, name = row.get("id"), row.get("name")
        if (not isinstance(key, str) or not re.fullmatch(r"[0-9]{1,10}:[0-9.-]{1,200}", key)
                or not isinstance(name, str) or not re.fullmatch(r"[^\x00-\x1f@/\\]{1,96}", name)):
            continue
        label = re.sub(r"^(.+) \1$", r"\1", name.strip())
        if label:
            result[key] = (label.casefold(), label, name, row.get("invoke") is True, tray_art(row.get("png")))
    return result


def snapshot(machine, background=False):
    data = subprocess.check_output([plasma.APP, machine, "tray"],
                                   input=b'{"background":true}' if background else b"{}",
                                   timeout=5 if background else 12)
    if background and data.strip() == b"tray-busy":
        return None
    rows = json.loads(base64.b64decode(data.strip(), validate=True))
    if not isinstance(rows, list):
        raise ValueError("Invalid tray report")
    return tray_items(rows)


def menu_reply(data):
    if data.strip() == b"activated":
        return None
    if not data or len(data) > 65536:
        raise ValueError("Invalid menu reply")
    body = json.loads(base64.b64decode(data.strip(), validate=True))
    if not isinstance(body, dict) or not isinstance(body.get("menu"), str) or not re.fullmatch(
            r"[0-9][0-9.:]{1,95}", body["menu"]):
        raise ValueError("Invalid menu identity")
    items = body.get("items")
    if not isinstance(items, list) or not 1 <= len(items) <= 128:
        raise ValueError("Invalid menu")
    seen = set()
    for item in items:
        if (not isinstance(item, dict) or not isinstance(item.get("id"), str)
                or not re.fullmatch(r"[0-9a-fA-F]{16}", item["id"]) or item["id"] in seen
                or not isinstance(item.get("name"), str) or not 1 <= len(item["name"]) <= 512
                or any(ord(c) < 32 and c != "\t" for c in item["name"])
                or not isinstance(item.get("separator", False), bool)
                or any(not isinstance(item.get(k), bool) for k in ("enabled", "checked", "submenu"))):
            raise ValueError("Invalid menu item")
        seen.add(item["id"])
    return body["menu"], items


def tray_action(machine, handle, name, action):
    data = json.dumps(dict(action, activate=handle, name=name)).encode()
    for attempt in range(2):
        reply = subprocess.check_output([plasma.APP, machine, "tray-click"], input=data, timeout=12)
        failure = re.fullmatch(rb"tray-error:(prepare|activate|context|command|read|target|broker|session|script|unreadable)",
                               reply.strip())
        if not failure:
            return menu_reply(reply)
        retry = ((failure[1] == b"prepare" and "button" in action) or
                 (failure[1] == b"broker" and action.get("item") == "dismiss"))
        if attempt or not retry:
            raise RuntimeError("Windows tray " + failure[1].decode() + " failed")
        # Explorer hadn't invoked the button, or the broker confirmed
        # the dismissal didn't reach Windows. Never replay a timeout.
        time.sleep(0.15)


def dismiss_menu(machine, handle, name, token):
    # Fire-and-forget futures have no finish() callback. Keep a failure
    # visible in the plugin log without exposing menu text or handles.
    try:
        tray_action(machine, handle, name, {"menu": token, "item": "dismiss"})
    except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as exc:
        reason = str(exc) if isinstance(exc, RuntimeError) else type(exc).__name__
        print(f"Tray dismissal failed ({reason})", file=sys.stderr)


class Visibility:
    def __init__(self, machine):
        self.machine = machine
        self.token = plasma.identity(machine)
        self.folder = plasma.desktop_path("DATA") / "applications"
        self.worker = self.dialog = None
        self.menu_state = None
        self.themed = self.windows_buttons = False
        try:
            self.load_style()
        except (ValueError, OSError):
            pass
        self.after = 0
        self.changed = True

    def load_style(self):
        prefs = read(self.machine)
        self.themed = prefs.get("theme_icons") is True
        self.windows_buttons = prefs.get("windows_buttons") is True

    def set_buttons(self, windows):
        prefs = read(self.machine)
        prefs["windows_buttons"] = windows
        save(self.machine, prefs)
        self.windows_buttons = windows

    def set_icons(self, value):
        prefs = read(self.machine)
        prefs["theme_icons"] = value
        save(self.machine, prefs)
        self.themed = value

    def start(self, mode):
        return subprocess.Popen([sys.executable, "-B", __file__, mode, self.machine],
                                stdin=subprocess.DEVNULL)

    def choose(self):
        if not self.dialog or self.dialog.poll() is not None:
            self.dialog = self.start("choose")

    def restore_categories(self):
        if apply_menu(self.machine, self.token, self.folder, None):
            plasma.Menus.refresh()

    def tick(self, enabled, now, classify=False):
        if not enabled and self.worker:
            self.worker.terminate()
            self.worker = None
        if self.dialog and self.dialog.poll() is not None:
            self.dialog = None
            self.load_style()
            self.after = 0
            self.changed = True
        if now < self.after:
            return
        self.after = now + 5
        if enabled and (not self.worker or self.worker.poll() is not None):
            self.worker = self.start("watch")
        hidden = read(self.machine)["menu"]
        if not self.folder.is_dir():
            return
        # Entry publishers use atomic replacement. Avoid opening every
        # launcher every five seconds when nothing has been published.
        state = (classify, hidden, self.folder.stat().st_mtime_ns)
        if self.changed or self.menu_state != state:
            if apply_menu(self.machine, self.token, self.folder, hidden, classify):
                plasma.Menus.refresh()
            self.menu_state = state
            self.changed = False

    def close(self):
        for child in (self.worker, self.dialog):
            if child and child.poll() is None:
                child.terminate()
        self.worker = self.dialog = None
        self.menu_state = None
        self.after = 0
        self.changed = True


class TrayMenu:
    """Live DBusMenu for one tray icon. Plasma owns the popup and its Wayland parent."""
    path = "/Menu"
    interface = "com.canonical.dbusmenu"

    def __init__(self, bus, request, dismiss):
        from gi.repository import Gio, GLib
        from PySide6.QtCore import QTimer
        self.request, self.dismiss = request, dismiss
        self.revision = self.serial = 0
        self.entries, self.children = {}, {}
        self.unannounced = set()
        self.root = None
        self.closing = False
        self.expiry = QTimer()
        self.expiry.setSingleShot(True)
        self.expiry.timeout.connect(self.cancel)
        props = {"Version": GLib.Variant("u", 4), "TextDirection": GLib.Variant("s", "ltr"),
                 "Status": GLib.Variant("s", "normal"), "IconThemePath": GLib.Variant("as", [])}
        methods = {
            "GetLayout": (["i", "i", "as"], ["u", "(ia{sv}av)"]),
            "GetGroupProperties": (["ai", "as"], ["a(ia{sv})"]),
            "GetProperty": (["i", "s"], ["v"]),
            "AboutToShow": (["i"], ["b"]), "AboutToShowGroup": (["ai"], ["ai", "ai"]),
            "Event": (["i", "s", "v", "u"], []), "EventGroup": (["a(isvu)"], ["ai"]),
        }
        xml = f'<node><interface name="{self.interface}">'
        for key, value in props.items():
            xml += f'<property name="{key}" type="{value.get_type_string()}" access="read"/>'
        for method, (args, result) in methods.items():
            xml += f'<method name="{method}">'
            for direction, types in (("in", args), ("out", result)):
                xml += "".join(f'<arg type="{t}" direction="{direction}"/>' for t in types)
            xml += '</method>'
        xml += '<signal name="LayoutUpdated"><arg type="u"/><arg type="i"/></signal></interface></node>'
        iface = Gio.DBusNodeInfo.new_for_xml(xml).interfaces[0]
        self.handle = bus.register_object(self.path, iface, self.call,
                                          lambda b, s, p, i, key: props.get(key), None)

    def reset(self):
        self.expiry.stop()
        self.root = None
        self.closing = False
        self.entries.clear()
        self.children.clear()
        self.unannounced.clear()

    def cancel(self):
        if self.root:
            self.dismiss(self.root)
        self.reset()

    def publish(self, parent, result):
        token, items = result
        if parent == 0:
            self.reset()
            self.root = token
            # If Plasma gave up waiting for AboutToShow/Activate, no layout
            # or close will follow. Don't leave Windows holding focus.
            self.expiry.start(3000)
        self.revision += 1
        self.children[parent] = []
        for entry in items:
            if entry.get("separator") and self.children[parent]:
                self.serial += 1
                self.entries[self.serial] = (None, None)
                self.children[parent].append(self.serial)
            # Never recycle an action number. A delayed event from an old
            # menu must not select a same-position command in a new one.
            self.serial += 1
            self.entries[self.serial] = (token, entry)
            self.children[parent].append(self.serial)
            if entry["submenu"] and entry["enabled"]:
                self.unannounced.add(self.serial)

    def properties(self, item, names):
        from gi.repository import GLib
        props = {}
        if item == 0:
            props["children-display"] = GLib.Variant("s", "submenu")
        elif item < 0 and -item in self.entries:
            props["label"] = GLib.Variant("s", tr("Cargando…", "Loading…"))
            props["enabled"] = GLib.Variant("b", False)
        elif item in self.entries:
            _, entry = self.entries[item]
            if entry is None:
                props["type"] = GLib.Variant("s", "separator")
                return {k: v for k, v in props.items() if not names or k in names}
            props["label"] = GLib.Variant("s", entry["name"].replace("_", "__"))
            props["enabled"] = GLib.Variant("b", entry["enabled"])
            if entry["checked"]:
                props["toggle-type"] = GLib.Variant("s", "checkmark")
                props["toggle-state"] = GLib.Variant("i", 1)
            if entry["submenu"]:
                props["children-display"] = GLib.Variant("s", "submenu")
        return {k: v for k, v in props.items() if not names or k in names}

    def layout(self, parent, depth, names):
        from gi.repository import GLib
        if parent == 0 and depth and self.root and not self.closing:
            self.expiry.stop()
        items = self.children.get(parent, ()) if depth else ()
        if depth and parent in self.entries and parent not in self.children:
            entry = self.entries[parent][1]
            if entry and entry["submenu"] and entry["enabled"]:
                items = [-parent]
        return (parent, self.properties(parent, names),
                [GLib.Variant("(ia{sv}av)", self.layout(i, depth - 1, names)) for i in items])

    def show(self, parent, done):
        # Passive GetLayout probes must never click a notification icon.
        # Hold just the asynchronous method reply while Windows responds.
        if not parent and self.closing:
            self.cancel()
        if parent in self.children:
            done(True)
            return
        if parent == 0:
            action = {"button": "right"}
        else:
            token, entry = self.entries.get(parent, (None, None))
            if not entry or not entry["submenu"] or not entry["enabled"]:
                done(False)
                return
            action = {"menu": token, "item": entry["id"]}

        def ready(result):
            if result:
                if self.closing or (parent and parent not in self.entries):
                    self.dismiss(result[0])
                else:
                    self.publish(parent, result)
            # Always replace the old layout, even on failure.
            done(True)
        self.request(action, ready)

    def event(self, item, event, *_):
        if event == "closed" and item == 0:
            # Qt closes before dispatching the command. On Wayland Plasma
            # also obtains an activation token between these two events.
            # A close before the root arrives also invalidates that result.
            self.closing = True
            if self.root:
                self.expiry.start(500)
        elif event == "clicked" and item in self.entries:
            token, entry = self.entries[item]
            if entry and entry["enabled"] and not entry["submenu"]:
                self.reset()
                self.request({"menu": token, "item": entry["id"]}, None)

    def call(self, bus, sender, path, interface, method, params, reply):
        from gi.repository import GLib
        args = params.unpack()
        if method == "GetLayout":
            reply.return_value(GLib.Variant("(u(ia{sv}av))", (self.revision, self.layout(*args))))
            # Plasma imports one level at a time. Prime each submenu with
            # a disabled row, or Qt closes the empty popup before the real
            # entries arrive. Reading this row never expands a guest menu.
            if args[1]:
                for item in self.children.get(args[0], ()):
                    if item in self.unannounced:
                        self.unannounced.remove(item)
                        bus.emit_signal(None, self.path, self.interface, "LayoutUpdated",
                                        GLib.Variant("(ui)", (self.revision, item)))
        elif method == "GetGroupProperties":
            ids, names = args
            rows = [(i, self.properties(i, names)) for i in ids or [0, *self.entries]
                    if i == 0 or i in self.entries]
            reply.return_value(GLib.Variant("(a(ia{sv}))", (rows,)))
        elif method == "GetProperty":
            item, key = args
            value = self.properties(item, ()).get(key)
            if value is None:
                reply.return_dbus_error("com.canonical.dbusmenu.Error.UnknownProperty", "Unknown property")
            else:
                reply.return_value(GLib.Variant("(v)", (value,)))
        elif method == "AboutToShow":
            self.show(args[0], lambda ok: reply.return_value(GLib.Variant("(b)", (ok,))))
        elif method == "AboutToShowGroup":
            ids = args[0]
            if ids:
                self.show(ids[0], lambda ok: reply.return_value(
                    GLib.Variant("(aiai)", (ids[:1], ids[1:]) if ok else ([], ids))))
            else:
                reply.return_value(GLib.Variant("(aiai)", ([], [])))
        elif method == "Event":
            self.event(*args)
            reply.return_value(None)
        elif method == "EventGroup":
            for event in args[0]:
                self.event(*event)
            reply.return_value(GLib.Variant("(ai)", ([],)))


class TrayItem:
    """Each SNI exports its own live menu on the same D-Bus connection."""
    service = "org.kde.StatusNotifierWatcher"
    interface = "org.kde.StatusNotifierItem"
    path = "/StatusNotifierItem"

    def __init__(self, title, icon, trigger, request, dismiss):
        from gi.repository import Gio, GLib
        from PySide6.QtCore import QPoint
        from PySide6.QtGui import QImage

        self.title = title
        # SNI pixmaps are unpremultiplied ARGB in network byte order.
        image = icon.pixmap(32, 32).toImage().convertToFormat(QImage.Format_RGBA8888)
        pixmaps = []
        if not image.isNull():
            rgba = bytes(image.constBits())
            argb = bytearray(len(rgba))
            for dst, src in enumerate((3, 0, 1, 2)):
                argb[dst::4] = rgba[src::4]
            pixmaps.append((image.width(), image.height(), bytes(argb)))
        props = {
            "Id": ("s", title), "Title": ("s", title), "Category": ("s", "ApplicationStatus"),
            "Status": ("s", "Active"), "IconName": ("s", "" if pixmaps else "computer"),
            "IconPixmap": ("a(iiay)", pixmaps), "IconThemePath": ("s", ""),
            "OverlayIconName": ("s", ""), "OverlayIconPixmap": ("a(iiay)", []),
            "AttentionIconName": ("s", ""), "AttentionIconPixmap": ("a(iiay)", []),
            "AttentionMovieName": ("s", ""), "WindowId": ("i", 0),
            "ToolTip": ("(sa(iiay)ss)", ("", [], title, "")),
            "Menu": ("o", TrayMenu.path), "ItemIsMenu": ("b", False),
        }
        methods = {"Activate": "ii", "ContextMenu": "ii", "SecondaryActivate": "ii",
                   "ProvideXdgActivationToken": "s", "Scroll": "is"}
        xml = '<node><interface name="' + self.interface + '">'
        for key, (signature, _) in props.items():
            xml += f'<property name="{key}" type="{signature}" access="read"/>'
        for key, args in methods.items():
            xml += f'<method name="{key}">' + "".join(
                f'<arg type="{arg}" direction="in"/>' for arg in args) + '</method>'
        iface = Gio.DBusNodeInfo.new_for_xml(xml + '</interface></node>').interfaces[0]
        values = {k: GLib.Variant(*v) for k, v in props.items()}

        def call(bus, sender, path, interface, method, params, reply):
            if method in ("Activate", "ContextMenu"):
                trigger(method == "ContextMenu", QPoint(*params.unpack()), reply)
            else:
                reply.return_value(None)

        def register(bus, *_):
            bus.call(self.service, "/StatusNotifierWatcher", self.service, "RegisterStatusNotifierItem",
                     GLib.Variant("(s)", (self.path,)), None, Gio.DBusCallFlags.NONE, 2500, None)

        # Each item has its own lifetime. Closing one connection removes
        # precisely that icon, including when the notification area restarts.
        flags = Gio.DBusConnectionFlags
        address = Gio.dbus_address_get_for_bus_sync(Gio.BusType.SESSION, None)
        self.bus = Gio.DBusConnection.new_for_address_sync(
            address, flags.AUTHENTICATION_CLIENT | flags.MESSAGE_BUS_CONNECTION, None, None)
        self.bus.set_exit_on_close(False)
        self.menu = TrayMenu(self.bus, request, dismiss)
        self.handle = self.bus.register_object(
            self.path, iface, call, lambda b, s, p, i, key: values.get(key), None)
        self.watch = Gio.bus_watch_name_on_connection(
            self.bus, self.service, Gio.BusNameWatcherFlags.NONE, register, lambda *_: self.menu.cancel())

    def close(self):
        from gi.repository import Gio
        Gio.bus_unwatch_name(self.watch)
        self.menu.cancel()
        self.bus.unregister_object(self.menu.handle)
        self.bus.unregister_object(self.handle)
        self.bus.close(None)


def run(mode, machine):
    from PySide6.QtCore import Qt, QTimer
    from PySide6.QtGui import QIcon, QPixmap
    from PySide6.QtWidgets import (QApplication, QDialog, QDialogButtonBox, QCheckBox, QLabel, QLineEdit,
                                   QListWidget, QListWidgetItem, QMenu, QTabWidget, QVBoxLayout)
    app = QApplication([])
    app.setApplicationName("Windows · " + machine)
    app.setQuitOnLastWindowClosed(False)
    token = plasma.identity(machine)
    folder = plasma.desktop_path("DATA") / "applications"
    launch = {p.name: (label, icon) for p, _, _, label, icon, _ in launchers(machine, token, folder)}
    icons = {re.split(r" · Windows | \(", label)[0].casefold(): icon for label, icon in launch.values()}

    def picture(key, icon=""):
        if isinstance(icon, bytes):
            pixmap = QPixmap()
            if icon and pixmap.loadFromData(icon, "PNG"):
                return QIcon(pixmap)
            icon = ""
        icon = icon or icons.get(key, "")
        fallback = QIcon.fromTheme("computer")
        if icon and os.path.isabs(icon):
            pic = QIcon(icon)
            if not pic.isNull():
                return pic
        return QIcon.fromTheme(icon or "application-x-executable", fallback)

    if mode == "choose":
        prefs = read(machine)
        window = QDialog()
        window.setWindowTitle(tr("Visibilidad en Plasma", "Plasma visibility") + " · " + machine)
        layout = QVBoxLayout(window)
        layout.addWidget(QLabel(tr("Desmarca lo que quieras ocultar. Las aplicaciones seguirán abiertas.",
                                  "Uncheck items to hide them. Apps will keep running.")))
        use_icons = QCheckBox(tr("Iconos de Plasma en el Explorador y las ventanas de Windows",
                                  "Plasma icons in File Explorer and Windows app windows"))
        initial_icons = prefs.get("theme_icons") is True
        use_icons.setChecked(initial_icons)
        layout.addWidget(use_icons)
        use_buttons = QCheckBox(tr("Botones de Windows en la barra flotante",
                                   "Windows buttons on the floating title bar"))
        initial_buttons = prefs.get("windows_buttons") is True
        use_buttons.setChecked(initial_buttons)
        layout.addWidget(use_buttons)
        search = QLineEdit()
        search.setPlaceholderText(tr("Buscar aplicaciones", "Search applications"))
        layout.addWidget(search)
        tabs = QTabWidget()
        layout.addWidget(tabs)
        lists = {}
        for kind, title in (("menu", tr("Menú principal", "Application launcher")),
                            ("tray", tr("Bandeja del sistema", "System tray"))):
            lists[kind] = QListWidget()
            tabs.addTab(lists[kind], title)
        def fill(kind, entries):
            items = lists[kind]
            for key, (name, icon) in sorted(entries.items(), key=lambda pair: pair[1][0].casefold()):
                item = QListWidgetItem(picture(key, icon), name, items)
                item.setData(Qt.UserRole, key)
                item.setCheckState(Qt.Unchecked if key in prefs[kind] else Qt.Checked)
                item.setHidden(search.text().casefold() not in name.casefold())
        def filter_rows(text):
            for items in lists.values():
                for i in range(items.count()):
                    item = items.item(i)
                    item.setHidden(text.casefold() not in item.text().casefold())
        search.textChanged.connect(filter_rows)
        fill("menu", {**{k: (v, "") for k, v in prefs["menu"].items()}, **launch})
        info = QLabel(tr("Consultando la bandeja de Windows…", "Reading the Windows tray…"))
        layout.addWidget(info)
        buttons = QDialogButtonBox(QDialogButtonBox.Save | QDialogButtonBox.Cancel)
        buttons.button(QDialogButtonBox.Save).setText(tr("Guardar", "Save"))
        buttons.button(QDialogButtonBox.Cancel).setText(tr("Cancelar", "Cancel"))
        buttons.accepted.connect(window.accept)
        buttons.rejected.connect(window.reject)
        layout.addWidget(buttons)
        window.resize(520, 530)
        pool = ThreadPoolExecutor(max_workers=1)
        pending = pool.submit(snapshot, machine)
        timer = QTimer(window)
        def ready():
            if not pending.done():
                return
            timer.stop()
            entries = {k: (v, "") for k, v in prefs["tray"].items()}
            if not pending.exception():
                entries.update({key: (label, png) for key, label, _, _, png in pending.result().values()})
                info.setText(tr("La bandeja muestra las apps detectadas en esta sesión.",
                                "The tray lists applications detected in this session."))
            else:
                info.setText(tr("Bandeja no disponible. Se conservan las preferencias.",
                                "Tray unavailable. Saved preferences are preserved."))
            fill("tray", entries)
        timer.timeout.connect(ready)
        timer.start(150)
        if window.exec() == QDialog.Accepted:
            current = read(machine)
            if initial_buttons != use_buttons.isChecked():
                current["windows_buttons"] = use_buttons.isChecked()
            if initial_icons != use_icons.isChecked():
                current["theme_icons"] = use_icons.isChecked()
            for kind, items in lists.items():
                for i in range(items.count()):
                    item = items.item(i)
                    key = item.data(Qt.UserRole)
                    if item.checkState() == Qt.Unchecked:
                        current[kind][key] = item.text()
                    else:
                        current[kind].pop(key, None)
            save(machine, current)
        pool.shutdown(wait=False)
        return

    tray = {}
    pending = None
    after = 0
    rows = {}
    last_ok = 0
    parent = os.getppid()
    # Serialize snapshots, commands and dismissal. Polling the shell while
    # a flyout changes state can race the button lookup or the next click.
    # A menu token belongs to exactly one tray button and one live menu.
    actions = ThreadPoolExecutor(max_workers=1)
    current = None
    flight = None
    tick = QTimer()
    tick.setInterval(30)

    def submit(handle, name, action, done):
        nonlocal flight, pending, after
        if flight is not None:
            if done:
                done(None)
            return
        if "button" in action:
            # Discard a queued poll. Already-sent inventory requests have
            # a short separate deadline and must drain their agent reply.
            if pending is not None and pending.cancel():
                pending = None
                after = time.monotonic() + 2
            if current is not None:
                current.close()
            for icon, _ in tray.values():
                icon.menu.cancel()
        flight = (handle, name, done, actions.submit(tray_action, machine, handle, name, action))
        tick.start()

    def finish():
        nonlocal flight
        if not flight or not flight[3].done():
            return
        tick.stop()
        handle, name, done, future = flight
        flight = None
        icon = tray.get(handle)
        if future.exception():
            failure = future.exception()
            reason = str(failure) if isinstance(failure, RuntimeError) else type(failure).__name__
            print(f"Tray operation failed ({reason})", file=sys.stderr)
            if icon:
                from gi.repository import GLib, Gio
                message = tr("Windows no pudo completar la acción de bandeja.",
                             "Windows could not complete the tray action.")
                service = "org.freedesktop.Notifications"
                icon[0].bus.call(service, "/org/freedesktop/Notifications", service, "Notify",
                    GLib.Variant("(susssasa{sv}i)", ("Guesthouse", 0, "dialog-information",
                                 icon[0].title, message, [], {}, 4000)),
                    None, Gio.DBusCallFlags.NONE, 2000, None)
        result = None if future.exception() else future.result()
        if result and (not icon or icon[1][2] != name or not done):
            actions.submit(dismiss_menu, machine, handle, name, result[0])
            result = None
        if done:
            done(result)

    def legacy_menu(handle, name, point, result):
        # Compatibility with hosts calling ContextMenu directly instead
        # of importing the menu from the SNI.
        nonlocal current
        if not result:
            return
        token, items = result
        menu = QMenu()
        current = menu

        def select(key):
            nonlocal current
            if current is not menu:
                return
            current = None
            menu.close()
            menu.deleteLater()
            if key == "dismiss":
                actions.submit(dismiss_menu, machine, handle, name, token)
            else:
                submit(handle, name, {"menu": token, "item": key},
                       lambda result: legacy_menu(handle, name, point, result))

        for index, entry in enumerate(items):
            if index and entry.get("separator"):
                menu.addSeparator()
            label = entry["name"].replace("&", "&&")
            action = menu.addAction(label + ("  ›" if entry["submenu"] else ""))
            action.setEnabled(entry["enabled"])
            if entry["checked"]:
                action.setCheckable(True)
                action.setChecked(True)
            action.triggered.connect(lambda _, key=entry["id"]: select(key))
        # Qt hides the menu before emitting the selected action.
        menu.aboutToHide.connect(lambda: QTimer.singleShot(0, lambda: select("dismiss")))
        menu.popup(point)

    tick.timeout.connect(finish)

    def create(handle, row):
        key, label, name, _, png = row
        title = label + " · Windows (" + machine + ")"

        def request(action, done):
            submit(handle, name, action, done)

        def dismiss(token):
            actions.submit(dismiss_menu, machine, handle, name, token)

        def clicked(right, point, reply):
            def activated(result):
                if result and not right and "KDE" in os.environ.get("XDG_CURRENT_DESKTOP", "").split(":"):
                    # Some Windows buttons have a menu as their primary
                    # action. Plasma falls back to the icon's context menu
                    # on unsupported Activate. Reuse the exact live menu.
                    icon.menu.publish(0, result)
                    reply.return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", "Menu activation")
                else:
                    reply.return_value(None)
                    legacy_menu(handle, name, point, result)
            request({"button": "right" if right else "left"}, activated)
        icon = TrayItem(title, picture(key, png), clicked, request, dismiss)
        return icon, row

    def update():
        nonlocal pending, after, rows, last_ok
        if os.getppid() != parent:
            app.quit()
            return
        now = time.monotonic()
        if pending and pending.done():
            if not pending.exception() and pending.result() is not None:
                rows = pending.result()
                last_ok = now
            else:
                # A busy agent is not evidence that any icons disappeared.
                after = now + 3
            pending = None
        # Polling the shell while its overflow is open can change a
        # live menu's identity. Let the command finish before refreshing.
        if current is not None or flight is not None or any(icon.menu.root for icon, _ in tray.values()):
            return
        if pending is None and now >= after:
            pending = actions.submit(snapshot, machine, True)
            after = now + 15
        hidden = read(machine)["tray"]
        desired = {h: v for h, v in rows.items() if v[0] not in hidden and now - last_ok < 40}
        for handle in list(tray):
            if desired.get(handle) != tray[handle][1]:
                icon, _ = tray.pop(handle)
                icon.close()
        for handle, row in desired.items():
            if handle not in tray:
                tray[handle] = create(handle, row)
    timer = QTimer()
    timer.timeout.connect(update)
    timer.start(900)
    update()
    app.exec()
    if current is not None:
        current.close()
    for icon, _ in tray.values():
        icon.close()
    actions.shutdown(wait=False)


if __name__ == "__main__":
    run(*sys.argv[1:])
