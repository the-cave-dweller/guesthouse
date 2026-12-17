"""Bridge Windows requests to the current Plasma session, without accepting them in Windows."""
import html
import json
import os
import re
import subprocess
import sys
import unicodedata

import panel
import plasma
from visibility import launchers, tr


def normalized(s):
    return " ".join(unicodedata.normalize("NFC", s).casefold().split())


def pin_target(lines, entries):
    # Windows names the requester in both the consent question and its
    # attribution. Only compare names from this machine's visible catalogue.
    if len(lines) < 2:
        return None
    matches = {}
    for path, _, text, label, icon, hidden in entries:
        if hidden or not re.fullmatch(r"[A-Za-z0-9_.-]+\.desktop", path.name):
            continue
        fields = dict(line.split("=", 1) for line in text.partition("\n[")[0].splitlines() if "=" in line)
        name = fields.get("X-Guesthouse-Program") or re.split(r" · Windows | \(", label)[0]
        key = normalized(name)
        if not key or len(key) > 128:
            continue
        word = re.compile(r"(?<!\w)" + re.escape(key) + r"(?!\w)")
        if all(word.search(normalized(line)) for line in lines[:2]):
            matches[path.name] = (name, icon)
    if matches:
        size = max(len(normalized(name)) for name, _ in matches.values())
        best = [(path, name, icon) for path, (name, icon) in matches.items() if len(normalized(name)) == size]
        return best[0] if len(best) == 1 else None


def catalogue(machine):
    return launchers(machine, plasma.identity(machine), plasma.desktop_path("DATA") / "applications")


def publish(machine, event, notify, actions):
    lines = event.get("lines")
    if not isinstance(lines, list) or not 1 <= len(lines) <= 3 or not all(
            isinstance(s, str) and 0 < len(s) <= 320 for s in lines):
        return False
    kind = event.get("kind")
    icon, choice = "preferences-system-windows", None
    title = event.get("app") or "Windows"
    if not isinstance(title, str) or len(title) > 100:
        return False
    if kind == "pin":
        target = pin_target(lines, catalogue(machine))
        if not target:
            # Still surface the request. Do not guess a launcher or give
            # the guest a generic command to run on the host.
            ident=notify(title, "\n".join(lines), icon, [])
            if ident:
                actions.pop(ident, None)
            return bool(ident)
        desktop, title, icon = target
        body = tr("¿Quieres anclar esta aplicación de Windows al panel de Plasma?",
                  "Pin this Windows application to the Plasma panel?")
        choice = ("pin", tr("Anclar a la barra de tareas", "Pin to Task Manager"), (lines, desktop))
    elif kind == "defaults":
        body = "\n".join(lines)
        choice = ("defaults", tr("Predeterminadas de Plasma", "Plasma defaults"), None)
    elif kind == "message":
        body = "\n".join(lines)
    else:
        return False
    buttons = list(choice[:2]) if choice else []
    if kind == "defaults":
        buttons.extend(["windows-defaults", tr("Predeterminadas de Windows", "Windows defaults")])
    ident = notify(title, body, icon, buttons)
    if not ident:
        return False
    actions.pop(ident, None)
    if choice:
        if len(actions) >= 64:
            actions.pop(next(iter(actions)))
        actions[ident] = choice
    return True


def perform(machine, actions, ident, action):
    choice = actions.get(ident)
    if not choice or (action != choice[0] and (choice[0], action) != ("defaults", "windows-defaults")):
        return False
    del actions[ident]
    if action == "pin":
        lines, desktop = choice[2]
        target = pin_target(lines, catalogue(machine))
        return bool(target and target[0] == desktop and panel.pin(plasma.desktop_env(), desktop))
    if action == "defaults":
        # Use the actual desktop configuration, even if Guesthouse runs
        # under a separate XDG profile. The guest cannot supply arguments.
        subprocess.Popen(["kcmshell6", "kcm_componentchooser"], env=plasma.desktop_env(),
                         stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return True
    if action == "windows-defaults":
        subprocess.Popen([plasma.APP, machine, "default-settings"], stdin=subprocess.DEVNULL,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return True
    return False


def run(machine, mode):
    from gi.repository import Gio, GLib
    bus = Gio.bus_get_sync(Gio.BusType.SESSION)
    service = "org.freedesktop.Notifications"
    path = "/org/freedesktop/Notifications"
    loop = GLib.MainLoop()
    actions = {}

    def call(method, values, result):
        return bus.call_sync(service, path, service, method, values, GLib.VariantType.new(result),
                             Gio.DBusCallFlags.NONE, 2500, None).unpack()[0]

    actionable = "actions" in call("GetCapabilities", None, "(as)")

    def notify(title, body, icon, buttons):
        payload = GLib.Variant("(susssasa{sv}i)", ("Windows · " + machine, 0, icon,
                               title, html.escape(body), buttons if actionable else [], {}, -1))
        return call("Notify", payload, "(u)")

    def signal(connection, sender, object_path, interface, name, params):
        ident, value = params.unpack()
        if name == "NotificationClosed":
            actions.pop(ident, None)
        else:
            try:
                if ident in actions and value == "pin" and actions[ident][0] == "pin":
                    if not perform(machine, actions, ident, value):
                        notify("Windows", tr("No se pudo anclar la aplicación.", "Could not pin this app."), "", [])
                else:
                    perform(machine, actions, ident, value)
            except (OSError, ValueError, GLib.Error, subprocess.SubprocessError):
                pass

    for name in ("ActionInvoked", "NotificationClosed"):
        bus.signal_subscribe(service, service, name, path, None, Gio.DBusSignalFlags.NONE, signal)
    child = subprocess.Popen([plasma.APP, machine, mode], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                             stderr=subprocess.DEVNULL, bufsize=0)
    pending = bytearray()

    def receive(fd, flags):
        try:
            block = os.read(fd, 16384)
            if not block or len(pending) + len(block) > 16384:
                loop.quit()
                return False
            pending.extend(block)
            if b"\n" not in pending:
                return True
            event = json.loads(bytes(pending))
            pending.clear()
            response = "-"
            if publish(machine, event, notify, actions) and actionable and event.get("kind") == "pin":
                response = str(event["id"]) + " " + str(event["created"])
            child.stdin.write((response + "\n").encode())
            return True
        except (OSError, ValueError, KeyError, TypeError, GLib.Error):
            loop.quit()
            return False

    GLib.unix_fd_add_full(GLib.PRIORITY_DEFAULT, child.stdout.fileno(), GLib.IO_IN | GLib.IO_HUP, receive)
    GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, 15, lambda: loop.quit())
    try:
        loop.run()
    finally:
        child.terminate()
        child.wait(timeout=3)


class Notices:
    def __init__(self, machine):
        self.machine = machine
        self.child = self.mode = None
        self.retry = 0

    def tick(self, active, options, now):
        mode = "notices-all" if options.get("plasma_requests") == "all" else "notices"
        if not active or options.get("plasma_requests", "requests") not in ("requests", "all"):
            self.close()
            return
        if self.mode != mode:
            self.close()
        if (not self.child or self.child.poll() is not None) and now >= self.retry:
            self.mode = mode
            self.retry = now + 15
            self.child = subprocess.Popen([sys.executable, "-B", __file__, self.machine, mode],
                                          stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                          stderr=subprocess.DEVNULL)

    def close(self):
        if self.child and self.child.poll() is None:
            self.child.terminate()
        self.child = self.mode = None
        self.retry = 0


if __name__ == "__main__":
    run(*sys.argv[1:])
