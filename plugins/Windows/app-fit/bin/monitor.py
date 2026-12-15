"""One optional System Monitor page per machine. No worker per window."""
import hashlib
import json
import re
import subprocess
import time

from plasma import HERE, atomic, cli, desktop_env, desktop_path, identity, invoke, tr

IFACE = "org.guesthouse.Windows"
OBJECT = "/org/guesthouse/Windows"
XML = f"""<node><interface name="{IFACE}">
<method name="List"><arg type="s" direction="out"/></method>
<method name="Request"><arg type="s" direction="in"/><arg type="s" direction="in"/>
<arg type="b" direction="out"/></method></interface></node>"""
PROTECTED = set(("system smss csrss wininit winlogon lsass services svchost dwm explorer sihost "
                 "applicationframehost shellexperiencehost startmenuexperiencehost "
                 "runtimebroker conhost logonui").split())


def applications(cells):
    # A menu also has a window handle. Group only top-level windows by
    # process so opening a submenu cannot add a second process row.
    rows = {}
    for c in cells:
        pid, exe, window = c.get("pid"), c.get("exe"), c.get("id")
        if (c.get("popup") is not False or type(pid) is not int or not 0 < pid <= 0xffffffff
                or not isinstance(window, str) or not re.fullmatch(r"[1-9][0-9]{0,19}", window)
                or not isinstance(exe, str) or not re.fullmatch(r'[^/\\:*?"<>|\x00-\x1f]{1,240}\.exe', exe, re.I)):
            continue
        base = exe[:-4].casefold()
        if base.startswith("guesthouse") or base in {"shellexperiencehost", "startmenuexperiencehost"}:
            continue
        row = rows.setdefault(pid, dict(pid=pid, exe=exe, windows=[], canEnd=base not in PROTECTED))
        if row["exe"] != exe or window in row["windows"]:
            continue
        row["windows"].append(window)
    result = {}
    for row in sorted(rows.values(), key=lambda r: (r["exe"].casefold(), r["pid"])):
        row["windows"].sort()
        tag = hashlib.sha256(json.dumps(row).encode()).hexdigest()
        result[tag] = row
    return result


def snapshot(machine):
    return applications(json.loads(cli("windows", machine, "--json"))["cells"])


class Monitor:
    def __init__(self, machine):
        self.machine = machine
        self.token = identity(machine)
        self.service = IFACE + ".m" + self.token
        self.face = "org.guesthouse.windows." + self.token
        self.root = desktop_path("DATA") / "ksysguard/sensorfaces" / self.face
        self.page = desktop_path("DATA") / "plasma-systemmonitor" / ("guesthouse-" + self.token + ".page")
        self.bus = self.pending = None
        self.rows = {}
        self.next_read = 0
        self.published = False

    def files(self):
        face = "Face-" + str(int(self.token[:12], 16))
        name = "Windows (" + self.machine + ")"
        meta = {"KPackageStructure": "KSysguard/SensorFace", "X-KDE-ParentApp": "org.kde.plasmashell",
                "KPlugin": {"Id": self.face, "Icon": "computer", "License": "GPL-2.0-or-later",
                            "Version": "1.0", "Name": name}}
        contents = self.root / "contents"
        return {
            self.root / "metadata.json": json.dumps(meta),
            contents / "faceproperties": "[Config]\nSupportsSensors=false\nSupportsSensorsColors=false\n"
                                         "SupportsTotalSensors=false\nSupportsLowPrioritySensors=false\n",
            contents / "ui/FullRepresentation.qml": (HERE / "Windows.qml").read_text().replace("@BUS@", self.service),
            contents / "ui/CompactRepresentation.qml": "import org.kde.ksysguard.faces as Faces\nFaces.SensorFace {}\n",
            self.page: f"""[{face}][Appearance]
chartFace={self.face}
showTitle=false

[page]
icon=computer
margin=0
version=1
Title={name}
actionsFace={face}

[page][row-0]
isTitle=false
name=row-0
heightMode=balanced

[page][row-0][column-0]
name=column-0
showBackground=false
noMargins=true

[page][row-0][column-0][section-0]
face={face}
isSeparator=false
name=section-0
"""}

    def publish(self):
        # Only maintain our namespaced files. Never replace a stock process page.
        if self.root.is_symlink() or self.page.is_symlink():
            raise ValueError("Unexpected monitor path")
        if self.page.exists() and ("chartFace=" + self.face) not in self.page.read_text().splitlines():
            raise ValueError("Unrelated monitor page")
        for path, data in self.files().items():
            if path.is_symlink() or not path.resolve().is_relative_to(desktop_path("DATA").resolve()):
                raise ValueError("Unexpected monitor file")
            if not path.exists() or (path != self.page and path.read_text() != data):
                atomic(path, data)
        self.published = True

    def remove(self):
        if self.root.is_symlink() or self.page.is_symlink():
            return
        for path, data in reversed(list(self.files().items())):
            if path.is_symlink() or not path.is_file() or not path.resolve().is_relative_to(desktop_path("DATA").resolve()):
                continue
            if path.read_text() == data or (path == self.page and "chartFace=" + self.face in path.read_text().splitlines()):
                path.unlink()
        for path in (self.root / "contents/ui", self.root / "contents", self.root):
            try:
                path.rmdir()
            except OSError:
                pass
        self.published = False

    def ask(self, tag, action):
        row = self.rows.get(tag)
        if (not row or self.pending or action not in ("end", "close")
                or (action == "end" and not row["canEnd"])):
            return False
        title = f'{row["exe"]} · PID {row["pid"]} · {self.machine}'
        text = (tr("Force this Windows process to quit? Unsaved changes in all its windows will be lost.",
                   "¿Forzar el cierre de este proceso de Windows? Se perderán los cambios sin guardar de todas sus ventanas.")
                if action == "end" else tr("Close one window in Windows?", "¿Cerrar una ventana en Windows?"))
        prompt = subprocess.Popen(["kdialog", "--title", title, "--warningyesno", text],
                                  stdin=subprocess.DEVNULL, env=desktop_env())
        self.pending = (prompt, tag, action)
        return True

    def check_answer(self):
        if not self.pending or self.pending[0].poll() is None:
            return
        prompt, tag, action = self.pending
        self.pending = None
        if prompt.returncode:
            return
        # While the confirmation was open, a process could have exited or
        # replaced a window. Recompute the tag from a fresh list before acting.
        row = snapshot(self.machine).get(tag)
        if not row or (action == "end" and not row["canEnd"]):
            raise ValueError("The selected process changed")
        invoke(self.machine, action, row)
        self.next_read = 0

    def handle(self, bus, sender, path, iface, member, params, call):
        from gi.repository import GLib
        try:
            if member == "List":
                now = time.monotonic()
                if now >= self.next_read:
                    self.rows = snapshot(self.machine)
                    self.next_read = now + .8
                data = [dict(tag=t, exe=r["exe"], pid=r["pid"], count=len(r["windows"]), canEnd=r["canEnd"])
                        for t, r in self.rows.items()]
                call.return_value(GLib.Variant("(s)", (json.dumps(data),)))
            elif member == "Request":
                call.return_value(GLib.Variant("(b)", (self.ask(*params.unpack()),)))
        except (KeyError, ValueError, TypeError, OSError, subprocess.SubprocessError):
            self.rows = {}
            call.return_dbus_error(IFACE + ".Unavailable", "Windows session unavailable")

    def tick(self):
        from gi.repository import Gio, GLib
        if not self.bus:
            bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
            info = Gio.DBusNodeInfo.new_for_xml(XML).interfaces[0]
            self.publish()
            self.registration = bus.register_object(OBJECT, info, self.handle, None, None)
            self.owner = Gio.bus_own_name_on_connection(bus, self.service, Gio.BusNameOwnerFlags.DO_NOT_QUEUE, None, None)
            self.bus = bus
        context = GLib.MainContext.default()
        for _ in range(12):
            if not context.iteration(False):
                break
        self.check_answer()

    def stop(self, remove):
        if self.pending:
            if self.pending[0].poll() is None:
                self.pending[0].terminate()
            self.pending = None
        if self.bus:
            from gi.repository import Gio
            self.bus.unregister_object(self.registration)
            Gio.bus_unown_name(self.owner)
            self.bus = None
        self.rows = {}
        self.next_read = 0
        if remove and (self.published or self.page.exists() or self.root.exists()):
            self.remove()
