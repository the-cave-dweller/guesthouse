"""Reversible Plasma shortcut for closing one selected Wayland surface."""
from contextlib import closing
import json
import os
import re
import signal
import subprocess
from pathlib import Path
import tempfile
import uuid

from plasma import APP, atomic, desktop_env, invoke
from visibility import tr

KEY = 0x15000000  # Meta + Ctrl + Escape
NATIVE = ["kwin", "Kill Window", "", ""]
ACTION = ["guesthouse_plasma", "CloseSelectedWindow", "Guesthouse Plasma", "End selected application"]
ACCEL = "org.kde.kglobalaccel"
KWIN = "org.kde.KWin"


def inspect_script(identifier, destination, nonce):
    # Only the compositor can attest that a surface is a native Wayland toplevel.
    uid = "{" + str(uuid.UUID(str(identifier))) + "}"
    if not re.fullmatch(r":[0-9]+[.][0-9]+", destination) or not re.fullmatch("[0-9a-f]{32}", nonce):
        raise ValueError("Invalid selection")
    return """for (const w of workspace.windowList()) {
    if (String(w.internalId) === "%s" && (w.normalWindow || w.dialog) && !w.specialWindow) {
        callDBus("%s", "/Selection", "org.guesthouse.Selection", "Inspect",
                 "%s", String(w.internalId), String(w.pid), String(w).split("(")[0],
                 String(w.resourceClass), String(w.captionNormal));
        break;
    }
}
""" % (uid, destination, nonce)


def selected_app(cells, desktop, caption):
    from monitor import applications
    # Ending a process is only appropriate for a single unambiguous application
    # window. An Explorer dialog and its folder may share the shell's PID.
    matches = [c for c in cells if c.get("popup") is False and c.get("desktop") == desktop
               and c.get("title") == caption]
    if len(matches) != 1:
        return None
    cell = matches[0]
    return next((r for r in applications(cells).values() if r["pid"] == cell["pid"]
                 and r["canEnd"] and r["windows"] == [cell["id"]]), None)


def close_script(identifier, pid, desktop):
    # Recheck the compositor's exact surface at dispatch time. The viewer
    # routes xdg_toplevel.close to its current guest HWND even for duplicate titles.
    uid = "{" + str(uuid.UUID(str(identifier))) + "}"
    if type(pid) is not int or pid <= 1:
        raise ValueError("Invalid viewer")
    return """for (const w of workspace.windowList()) {
    if (String(w.internalId) === "%s" && w.pid === %d && String(w.resourceClass) === %s &&
        (w.normalWindow || w.dialog) && !w.specialWindow && w.closeable) {
        w.closeWindow();
        break;
    }
}
""" % (uid, pid, json.dumps(desktop))


def end_x11(pid, desktop, caption):
    # X clients supply their own PID. Disconnect only the matching X client.
    from Xlib import X, display
    with closing(display.Display()) as d:
        windows = d.screen().root.get_full_property(d.intern_atom("_NET_CLIENT_LIST"), X.AnyPropertyType)
        matches = []
        for xid in windows.value:
            win = d.create_resource_object("window", xid)
            owner = win.get_full_property(d.intern_atom("_NET_WM_PID"), X.AnyPropertyType)
            if not owner or list(owner.value) != [pid]:
                continue
            cls = win.get_wm_class()
            name = win.get_full_property(d.intern_atom("_NET_WM_NAME"), X.AnyPropertyType)
            if cls and cls[-1] == desktop and name and name.value.decode("utf-8") == caption:
                matches.append(win)
        if len(matches) != 1:
            raise ValueError("Ambiguous X client")
        matches[0].kill_client()
        d.sync()


def end_selected(machine, kwin, uid, pid, kind, desktop, caption, bus=None):
    if pid <= 1 or pid in (os.getpid(), os.getppid()):
        raise ValueError("Not an application")
    proc = Path("/proc") / str(pid)
    # Bind to the selected Linux process before asking KWin for a fresh
    # snapshot. A reused numeric PID must never receive the pending action.
    fd = os.pidfd_open(pid)
    try:
        exe = Path(os.readlink(proc / "exe").removesuffix(" (deleted)"))
        current = kwin.getWindowInfo(uid)
        if (proc.stat().st_uid != os.getuid() or current.get("pid") != pid or current.get("uuid") != uid
                or current.get("resourceClass") != desktop or not current.get("localhost")):
            raise ValueError("Selection changed")
        if exe.name == "guesthouse-screen":
            args = (proc / "cmdline").read_bytes().split(bytes(1))
            if args[1:3] != [b"--app-windows", machine.encode()] or not desktop.startswith("guesthouse-" + machine + "-"):
                raise ValueError("Not this machine's app viewer")
            cells = json.loads(subprocess.check_output([APP, machine, "targets"], timeout=5))
            row = selected_app(cells, desktop, caption)
            if row:
                invoke(machine, "end", row)
            elif (bus is not None and kind == "KWin::XdgToplevelWindow"
                  and current.get("resourceName") == "guesthouse-screen"
                  and any(c.get("popup") is False and c.get("desktop") == desktop
                          and c.get("title") == caption for c in cells)):
                run_script(bus, close_script(uid, pid, desktop))
            else:
                raise ValueError("Windows selection changed")
            return
        if (exe.name.startswith(("guesthouse", "qemu-", "kwin", "plasmashell", "Xwayland", "systemd"))
                or desktop.startswith("guesthouse-") or current.get("resourceName") == "guesthouse-screen"):
            raise ValueError("Protected host component")
        if kind == "KWin::XdgToplevelWindow" and current.get("resourceName") == exe.name:
            signal.pidfd_send_signal(fd, signal.SIGKILL)
        elif kind == "KWin::X11Window":
            end_x11(pid, desktop, caption)
        else:
            raise ValueError("Unverified host process")
    finally:
        os.close(fd)


def inspection_receiver(bus, selection):
    import dbus.service

    class Receiver(dbus.service.Object):
        @dbus.service.method("org.guesthouse.Selection", in_signature="ssssss", out_signature="", sender_keyword="sender")
        def Inspect(self, nonce, uid, pid, kind, desktop, caption, sender=None):
            if (not selection.enabled or selection.pending != (nonce, uid)
                    or bus.get_name_owner(KWIN) != sender):
                return
            selection.pending = None
            selection.result = (str(uid), int(pid), str(kind), str(desktop), str(caption))

    return Receiver(bus, "/Selection")


def run_script(bus, source):
    import dbus
    scripting = dbus.Interface(bus.get_object(KWIN, "/Scripting"), "org.kde.kwin.Scripting")
    with tempfile.TemporaryDirectory(dir=desktop_env()["XDG_RUNTIME_DIR"]) as folder:
        path = Path(folder) / "selected.js"
        path.write_text(source)
        # Some KWin releases reuse an occupied index after another script is unloaded.
        # Only run a new object path, and unload only our temporary script names.
        inspect = dbus.Interface(bus.get_object(KWIN, "/Scripting"), "org.freedesktop.DBus.Introspectable")
        names = []
        try:
            for _ in range(6):
                before = inspect.Introspect()
                name = "guesthouse-close-" + uuid.uuid4().hex
                index = int(scripting.loadScript(str(path), name, signature="ss"))
                if index < 0:
                    break
                names.append(name)
                if f'name="Script{index}"' in before:
                    continue
                script = bus.get_object(KWIN, f"/Scripting/Script{index}")
                dbus.Interface(script, "org.kde.kwin.Script").run(timeout=3)
                return
            raise RuntimeError("KWin did not accept the close request")
        finally:
            for name in reversed(names):
                scripting.unloadScript(name)


class Selection:
    def __init__(self, machine):
        self.machine = machine
        self.endpoint = self.pending = self.result = None
        self.bus = self.core = self.receiver = None
        self.picking = self.enabled = False
        self.marker = Path(os.environ["GUESTHOUSE_PLUGIN_STATE"]) / "plasma-selection.json"
        self.lease = None

    def owner(self):
        return list(map(str, self.core.action(KEY)))[:2]

    def pressed(self, component, action, stamp):
        if self.enabled and not self.picking and [component, action] == ACTION[:2]:
            import dbus
            kwin = dbus.Interface(self.bus.get_object(KWIN, "/KWin"), KWIN)
            self.picking = True
            kwin.queryWindowInfo(reply_handler=self.selected, error_handler=self.cancel, timeout=120)

    def cancel(self, error):
        self.picking = False

    def selected(self, window):
        self.picking = False
        if self.enabled and window.get("uuid"):
            self.pending = (uuid.uuid4().hex, str(window["uuid"]))
            run_script(self.bus, inspect_script(self.pending[1], self.bus.get_unique_name(), self.pending[0]))

    def enable(self, active):
        import dbus.service
        from dbus.mainloop.glib import DBusGMainLoop
        self.bus = dbus.SessionBus(private=True, mainloop=DBusGMainLoop())
        self.bus.set_exit_on_disconnect(False)
        self.core = dbus.Interface(self.bus.get_object(ACCEL, "/kglobalaccel"), "org.kde.KGlobalAccel")
        # Do not take a custom binding, compete with another machine or touch other keys.
        self.lease = dbus.service.BusName("org.guesthouse.CloseSelectedWindow", bus=self.bus,
                                          do_not_queue=True)
        if self.marker.exists():
            self.restore()
        if not active:
            return
        if self.owner() != NATIVE[:2] or list(self.core.shortcut(NATIVE)) != [KEY]:
            raise RuntimeError("Plasma's default shortcut is not available")
        if self.core.shortcut(ACTION):
            raise RuntimeError("Selection shortcut already in use")
        self.endpoint = inspection_receiver(self.bus, self)
        self.receiver = self.bus.add_signal_receiver(
            self.pressed, signal_name="globalShortcutPressed", dbus_interface="org.kde.kglobalaccel.Component",
            bus_name=ACCEL, path="/component/guesthouse_plasma")
        atomic(self.marker, str(KEY))
        self.core.doRegister(ACTION)
        self.core.setForeignShortcut(NATIVE, dbus.Array([], signature="i"))
        if self.owner():
            raise RuntimeError("Plasma kept the shortcut")
        self.core.setShortcut(ACTION, dbus.Array([KEY], signature="i"), 6)
        if self.owner() != ACTION[:2]:
            raise RuntimeError("Could not register the window selector")
        self.enabled = True

    def restore(self):
        if self.marker.read_text() != str(KEY):
            raise RuntimeError("Unexpected shortcut state")
        if self.owner() == ACTION[:2] or not self.core.shortcut(ACTION):
            self.core.unregister(*ACTION[:2])
        if not self.owner() and not any(self.core.shortcut(NATIVE)):
            self.core.setForeignShortcut(NATIVE, [KEY])
            if self.owner() != NATIVE[:2]:
                raise RuntimeError("Plasma could not restore the shortcut")
        self.marker.unlink(missing_ok=True)

    def tick(self, active):
        if not active and not self.enabled and not self.marker.exists():
            return
        from gi.repository import GLib
        if not self.enabled:
            try:
                self.enable(active)
            except Exception:
                self.stop()
                raise
        if not active:
            self.stop()
            return
        context = GLib.MainContext.default()
        for _ in range(10):
            if not context.iteration(False):
                break

        if self.result:
            import dbus
            target, self.result = self.result, None
            try:
                end_selected(self.machine, dbus.Interface(self.bus.get_object(KWIN, "/KWin"), KWIN), *target)
            except Exception:
                message = tr("No se pudo verificar o cerrar la ventana seleccionada.",
                             "Could not verify or close the selected window.")
                subprocess.Popen(["kdialog", "--passivepopup", message, "4"], env=desktop_env())

    def stop(self):
        self.enabled = self.picking = False
        self.pending = self.result = None
        try:
            if self.endpoint:
                self.endpoint.remove_from_connection()
                self.endpoint = None
            if self.receiver:
                self.receiver.remove()
                self.receiver = None
            if self.core and self.lease and self.marker.exists():
                self.restore()
        finally:
            self.lease = self.core = None
            if self.bus:
                self.bus.close()
                self.bus = None
