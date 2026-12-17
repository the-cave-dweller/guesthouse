"""One control icon per signed-in machine. Only the host owns the viewer."""
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import time

import plasma
from visibility import tr

TOGGLES = {
    "floating_title": ("Barra de título flotante", "Floating title bar"),
    "transparency": ("Transparencia y alto rendimiento", "Transparency and high performance"),
    "title_blur": ("Desenfoque de fondo", "Background blur"),
    "windows_buttons": ("Botones de Windows en la barra flotante", "Windows buttons on floating bar"),
    "theme_icons": ("Usar iconos de Plasma", "Use Plasma icons"),
    "linux_cursor": ("Cursor de Plasma", "Plasma cursor"),
}
MODES = ("screen", "apps", "restart", "close")


class Controls:
    def __init__(self, machine, name):
        self.machine = machine
        self.name = name or machine
        self.channel = self.child = self.saving = None
        self.last = None
        self.retry = 0

    def stop(self):
        if self.channel:
            self.channel.close()
            self.channel = None
        if self.child and self.child.poll() is None:
            self.child.terminate()
        self.last = None

    def start(self):
        with_socket, other = socket.socketpair(socket.AF_UNIX, socket.SOCK_SEQPACKET)
        try:
            with other:
                self.child = subprocess.Popen(
                    [sys.executable, "-B", __file__, str(other.fileno()), self.machine, self.name],
                    stdin=subprocess.DEVNULL, env=plasma.desktop_env(), pass_fds=(other.fileno(),))
        except OSError:
            with_socket.close()
            raise
        with_socket.setblocking(False)
        self.channel = with_socket

    def tick(self, signed, options, mode, busy, status):
        now = time.monotonic()
        if self.saving:
            if self.saving.poll() is not None:
                if self.saving.returncode:
                    status("warn", "Could not save the viewer setting.")
                self.saving = None
                self.last = None
            elif now - self.started > 10:
                self.saving.terminate()
        if not signed or not options.get("controls", True):
            self.stop()
            return
        try:
            if not self.channel:
                if now < self.retry or self.child and self.child.poll() is None:
                    return
                self.retry = now + 30
                self.start()
            state = dict(mode=mode, busy=busy or bool(self.saving),
                         **{k: options.get(k, k not in ("transparency", "floating_title", "theme_icons", "windows_buttons")) is True for k in TOGGLES})
            if self.last != state:
                self.channel.send(json.dumps(state).encode())
                self.last = state
            packet = self.channel.recv(128)
            if not packet:
                self.stop()
                return
            if state["busy"]:
                return
            key, _, value = packet.decode("ascii").partition(" ")
            if key == "choose-defaults" and mode == "apps":
                return key
            if key in MODES and mode != "external":
                return key
            if key == "windows_buttons":
                if state["floating_title"] and mode == "apps" and value in ("on", "off"):
                    return "buttons-" + value
                return
            if key == "theme_icons":
                if mode == "apps" and value in ("on", "off"):
                    return "icons-" + value
                return
            if key in TOGGLES and value in ("on", "off"):
                # Go through Guesthouse so its settings page and the next sign-in agree.
                self.started = now
                self.saving = subprocess.Popen(
                    [Path(os.environ["GUESTHOUSE_PROGRAM"]) / "guesthouse-vm", "plugins", "set",
                     self.machine, "app-fit-v1", key, value], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
        except BlockingIOError:
            pass
        except (OSError, ValueError):
            self.stop()
            self.retry = now + 30
            status("warn", "Plasma viewer controls are unavailable.")


def run(channel, machine, name):
    from PySide6.QtCore import Qt, QSocketNotifier, QRectF
    from PySide6.QtGui import QColor, QCursor, QIcon, QPainter, QPalette, QPen, QPixmap
    from PySide6.QtWidgets import QApplication, QMenu, QSystemTrayIcon

    app = QApplication([])
    app.setApplicationName("Guesthouse · " + machine)
    app.setQuitOnLastWindowClosed(False)
    tray = QSystemTrayIcon(app)
    menu = QMenu()
    heading = menu.addAction("Guesthouse · " + name.replace("&", "&&"))
    heading.setEnabled(False)
    menu.addSeparator()

    def icon(*_):
        ink = app.palette().color(QPalette.WindowText)
        ink = QColor("#ffffff" if ink.lightness() > 127 else "#151515")
        picture = QIcon()
        for size in (16, 22, 24, 32, 44, 48, 64):
            pixmap = QPixmap(size, size)
            pixmap.fill(Qt.transparent)
            p = QPainter(pixmap)
            p.setRenderHint(QPainter.Antialiasing)
            p.scale(size / 22, size / 22)
            p.setPen(QPen(ink, 1.6))
            p.drawRoundedRect(QRectF(2, 3.5, 18, 15), 2, 2)
            p.drawLine(2, 8, 20, 8)
            p.drawLine(8, 8, 8, 18)
            p.drawLine(15, 6, 17, 6)
            p.end()
            picture.addPixmap(pixmap)
        tray.setIcon(picture)

    def send(command):
        try:
            channel.send(command.encode("ascii"))
        except OSError:
            app.quit()

    def action(label, command):
        entry = menu.addAction(label)
        entry.triggered.connect(lambda checked=False: send(command))
        return entry

    screen = action(tr("Volver al modo ventana", "Show Windows in one window"), "screen")
    apps = action(tr("Integrar ventanas en Plasma", "Integrate windows into Plasma"), "apps")
    menu.addSeparator()
    defaults = action(tr("Elegir aplicaciones predeterminadas en Windows…",
                         "Choose default apps in Windows…"), "choose-defaults")
    switches = {}
    for key, labels in TOGGLES.items():
        entry = menu.addAction(tr(*labels))
        entry.setCheckable(True)
        entry.triggered.connect(lambda checked, k=key: send(k + (" on" if checked else " off")))
        switches[key] = entry
    menu.addSeparator()
    restart = action(tr("Reiniciar el visor", "Restart viewer"), "restart")
    close = action(tr("Cerrar visor y dejar Windows encendido", "Close viewer and keep Windows running"), "close")

    def update(*_):
        data = channel.recv(2048)
        if not data:
            app.quit()
            return
        state = json.loads(data)
        mode = state["mode"]
        available = not state["busy"] and mode != "external"
        defaults.setEnabled(available and mode == "apps")
        screen.setEnabled(available and mode != "screen")
        apps.setEnabled(available and mode != "apps")
        for k, toggle in switches.items():
            toggle.setChecked(state[k])
            toggle.setEnabled(available and mode == "apps"
                              and (k != "title_blur" or state["transparency"])
                              and (k != "windows_buttons" or state["floating_title"]))
        for entry in (restart, close):
            entry.setEnabled(available and mode in ("apps", "screen", "native"))
        label = {"apps": tr("Ventanas integradas", "Integrated windows"),
                 "native": tr("Visor de respaldo", "Fallback viewer"),
                 "screen": tr("Modo ventana", "Window mode"),
                 "external": tr("Otro visor activo", "Another viewer is open"),
                 "closed": tr("Visor cerrado", "Viewer closed")}[mode]
        tray.setToolTip("Guesthouse · " + name + "\n" + label)

    events = QSocketNotifier(channel.fileno(), QSocketNotifier.Read)
    events.activated.connect(update)
    app.paletteChanged.connect(icon)
    icon()
    tray.setContextMenu(menu)
    tray.activated.connect(lambda reason: menu.popup(QCursor.pos()) if reason == QSystemTrayIcon.Trigger else None)
    tray.show()
    app.exec()


def tile_script(pid, zone, geometry):
    if type(pid) is not int or pid <= 1:
        raise ValueError("Invalid tile owner")
    # Horizontal boundaries in sixths and vertical boundaries in halves.
    # Each shared edge is rounded once in the output's logical coordinates.
    zones = {
        "Left": (0, 3, 0, 2), "Right": (3, 6, 0, 2),
        "Top": (0, 6, 0, 1), "Bottom": (0, 6, 1, 2),
        "TopLeft": (0, 3, 0, 1), "TopRight": (3, 6, 0, 1),
        "BottomLeft": (0, 3, 1, 2), "BottomRight": (3, 6, 1, 2),
        "LeftThird": (0, 2, 0, 2), "MiddleThird": (2, 4, 0, 2),
        "RightThird": (4, 6, 0, 2), "WideLeft": (0, 4, 0, 2),
    }
    if zone not in zones:
        raise ValueError("Invalid tile")
    if len(geometry) != 7 or any(type(i) is not int or abs(i) > 2**31-1 for i in geometry):
        raise ValueError("Invalid tile geometry")
    # A native tile records the free rectangle and restores it under
    # the pointer when the user tears the window off. For thirds, keep
    # that move lifecycle and refine just this window's final bounds.
    base = {"LeftThird": "Left", "MiddleThird": "Left", "RightThird": "Right",
            "WideLeft": "Left"}.get(zone, zone)
    width, height, x, y, pw, ph, anchor = geometry
    if min(width, height, pw, ph) <= 0 or not 0 <= anchor < width:
        raise ValueError("Invalid tile owner")
    # A non-grabbing popup can extend beyond an inactive window. Find
    # the unique visible owner by its configured geometry and the actual
    # maximize anchor. Never focus a window on hover or guess on a tie.
    return """const p = workspace.cursorPos;
const owners = workspace.windowList().filter(w => {
    if (!(w.pid === %d && w.normalWindow && w.resizeable &&
          String(w).startsWith("KWin::XdgToplevelWindow(")) ||
          w.move || w.resize || w.fullScreen || w.minimized) return false;
    const r = w.frameGeometry;
    if (!(Math.abs(r.width - %d) < 1 && Math.abs(r.height - %d) < 1 &&
          p.x >= r.x + %d && p.x < r.x + %d && p.y >= r.y + %d && p.y < r.y + %d)) return false;
    const under = workspace.windowAt({x:r.x + %d, y:r.y + Math.min(8,r.height/2)},1);
    return under.length && under[0] === w;
});
if (owners.length === 1) {
    const w = owners[0];
    // Read the work area before releasing a previous tile. Restoring
    // the window can move it to the monitor it was originally on.
    const area = workspace.clientArea(KWin.MaximizeArea, w);
    const edge = (length, i, n) => i === n ? length : Math.round(length * i / n);
    const left = edge(area.width, %d, 6), right = edge(area.width, %d, 6);
    const top = edge(area.height, %d, 2), bottom = edge(area.height, %d, 2);
    const fits = (n,min,max) => n>0 && !(min>n || (max>0 && max<n));
    if (fits(right-left,w.minSize?.width,w.maxSize?.width) &&
        fits(bottom-top,w.minSize?.height,w.maxSize?.height)) {
        const target = {x:area.x + left, y:area.y + top, width:right-left, height:bottom-top};
        if (workspace.activeWindow !== w) workspace.activeWindow = w;
        if (workspace.activeWindow === w) {
            // These shortcuts combine with the requested tile, or move
            // to the next monitor when repeated. Release it synchronously
            // before asking for a specific edge. Let KWin retain its
            // pre-maximize bounds through the native transition.
            if (w.tile) {
                if (typeof w.tile.unmanage === "function") w.tile.unmanage(w);
                else w.tile = null;
            }
            if (!w.tile && workspace.activeWindow === w &&
                typeof workspace.slotWindowQuickTile%s === "function") {
                workspace.slotWindowQuickTile%s();
            }
            if (!w.tile && w.maximizeMode) w.setMaximize(false, false);
            if (workspace.activeWindow === w) w.frameGeometry = target;
        }
    }
}
""" % (pid, width, height, x, x + pw, y, y + ph, anchor, *zones[zone], base, base)



if __name__ == "__main__" and sys.argv[1] == "--tile":
    import dbus
    import selection
    selection.run_script(dbus.SessionBus(), tile_script(os.getppid(), sys.argv[2], [int(v) for v in sys.argv[3:]]))
elif __name__ == "__main__":
    with socket.socket(fileno=int(sys.argv[1])) as channel:
        run(channel, *sys.argv[2:])
