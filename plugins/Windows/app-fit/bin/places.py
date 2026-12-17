"""Prepare a per-viewer palette of exact, premultiplied Plasma icons for Explorer."""
from pathlib import Path
import sys
from icons import configure, icon_app, publish, render

# These indices are also used by folder_icons.rs. The viewer can use the
# generic folder for absent place artwork, never for files or programs.
ROLES = (("folder",), ("user-desktop", "folder-desktop"),
         ("folder-download", "folder-downloads"), ("folder-documents",),
         ("folder-pictures",), ("folder-music",), ("folder-videos", "folder-video"),
         ("image-x-generic", "image-png"), ("application-zip", "application-x-archive", "package-x-generic"),
         ("text-plain", "text-x-generic"), ("application-x-config", "text-x-ini",
                                           "settings-configure", "preferences-system"))


# Map a Windows executable or a package family to an exact theme name.
# Only generic system tools have functional equivalents. For third-party
# apps the identity must match, even if another app handles the same MIME.
PROGRAMS = {
    "explorer": "system-file-manager org.kde.dolphin dolphin",
    "notepad microsoft.windowsnotepad wordpad": "accessories-text-editor org.kde.kwrite kwrite",
    "mspaint microsoft.paint microsoft.mspaint": "applications-graphics org.kde.kolourpaint kolourpaint",
    "systemsettings windows.immersivecontrolpanel control": "preferences-system systemsettings",
    "taskmgr": "utilities-system-monitor org.kde.plasma-systemmonitor ksysguard",
    "calc calculator microsoft.windowscalculator": "accessories-calculator org.kde.kcalc kcalc",
    "snippingtool microsoft.screensketch": "spectacle org.kde.spectacle camera-photo",
    "photos microsoft.windows.photos photoviewer": "image-viewer org.kde.gwenview gwenview",
    "wmplayer microsoft.zunemusic microsoft.zunevideo": "multimedia-player",
    "cmd powershell pwsh wt microsoft.windowsterminal": "utilities-terminal org.kde.konsole konsole",
    "charmap": "accessories-character-map org.kde.kcharselect",
    "magnify": "accessibility-zoom-in preferences-desktop-accessibility",
    "osk": "input-keyboard",
    "mstsc": "preferences-desktop-remote-desktop org.kde.krdc",
    "regedit": "preferences-system",
    "msinfo32": "hwinfo kinfocenter",
    "msedge": "microsoft-edge microsoft-edge-stable",
    "chrome": "google-chrome google-chrome-stable",
    "firefox": "firefox org.mozilla.firefox",
    "zen": "zen-browser app.zen_browser.zen zen",
    "brave": "brave-browser brave",
    "vivaldi": "vivaldi vivaldi-stable",
    "chromium": "chromium",
    "opera": "opera",
    "winword": "ms-word microsoft-word",
    "excel": "ms-excel microsoft-excel",
    "powerpnt": "ms-powerpoint microsoft-powerpoint",
    "outlook": "ms-outlook microsoft-outlook",
    "steam steamwebhelper": "steam com.valvesoftware.Steam",
    "telegram": "telegram telegram-desktop org.telegram.desktop",
    "code": "visual-studio-code code com.visualstudio.code",
    "7zfm": "7zip 7z",
    "soffice": "libreoffice-startcenter libreoffice",
    "acrord32 acrobat": "acroread",
    **{key: key for key in ("vlc", "obs", "discord", "inkscape", "gimp", "blender", "audacity",
                            "krita", "spotify", "thunderbird", "slack", "filezilla", "qbittorrent")},
}


def program_names(qicon):
    for programs, names in PROGRAMS.items():
        for name in names.split():
            if qicon.hasThemeIcon(name) and qicon.fromTheme(name).name() == name:
                for key in programs.split():
                    yield key, name
                break


class IconChanges:
    """Listen on the desktop bus only for the lifetime of the opt-in session."""
    def __init__(self):
        self.bus = None
        self.dirty = True
        self.receivers = []
        try:
            import dbus
            from dbus.mainloop.glib import DBusGMainLoop
            from gi.repository import GLib
            self.context = GLib.MainContext.default()
            self.bus = dbus.SessionBus(private=True, mainloop=DBusGMainLoop())
            self.bus.set_exit_on_disconnect(False)
            self.receivers.append(self.bus.add_signal_receiver(
                self.icons, signal_name="iconChanged", dbus_interface="org.kde.KIconLoader",
                path="/KIconLoader"))
            self.receivers.append(self.bus.add_signal_receiver(
                self.settings, signal_name="notifyChange", dbus_interface="org.kde.KGlobalSettings",
                path="/KGlobalSettings"))
            self.receivers.append(self.bus.add_signal_receiver(
                self.config, signal_name="ConfigChanged", dbus_interface="org.kde.kconfig.notify",
                path="/kdeglobals", byte_arrays=True))
        except (ImportError, OSError, RuntimeError):
            self.close()
        except dbus.DBusException:
            self.close()

    def icons(self, group):
        self.dirty = True

    def settings(self, kind, argument):
        # PaletteChanged, IconChanged. Symbolic icons can follow the accent.
        if kind in (0, 4):
            self.dirty = True

    def config(self, groups):
        # KConfig can notify a single changed key without a global palette
        # switch, notably when the accent follows the wallpaper.
        if not isinstance(groups, dict):
            return
        for group, keys in groups.items():
            if not isinstance(group, str) or not isinstance(keys, (list, tuple)):
                continue
            if (group.startswith("Colors:") or (group == "Icons" and b"Theme" in keys)
                    or (group == "General" and any(k in keys for k in
                        (b"AccentColor", b"accentColorFromWallpaper", b"ColorScheme")))):
                self.dirty = True
                return

    def changed(self):
        if self.bus:
            # Share the host event loop with the shortcut listener. A switch
            # can emit one signal per icon group. Render the final theme once.
            for _ in range(16):
                if not self.context.iteration(False):
                    break
        dirty, self.dirty = self.dirty, False
        return dirty

    def close(self):
        if self.bus:
            for receiver in self.receivers:
                receiver.remove()
            self.receivers.clear()
            self.bus.close()
            self.bus = None


def palette():
    from PySide6.QtCore import Qt
    from PySide6.QtGui import QIcon, QImage, QPainter
    app = icon_app()
    if not configure():
        return b""
    result = bytearray(b"GHP1")
    seen = set()
    for role, choices in enumerate(ROLES):
        for name in choices:
            icon = QIcon.fromTheme(name)
            if not QIcon.hasThemeIcon(name) or icon.isNull() or icon.name() != name:
                continue
            parts = []
            sizes = (12, 16, 20, 24, 28, 32, 40, 48)
            for size in sizes + ((64, 96) if role == 0 else ()):
                image = QImage(size, size, QImage.Format_ARGB32_Premultiplied)
                image.fill(Qt.transparent)
                painter = QPainter(image)
                icon.paint(painter, image.rect())
                painter.end()
                pixels = bytes(image.constBits())
                if max(pixels[3::4]) >= 96 and (size, pixels) not in seen:
                    parts.append(bytes([role, size]) + pixels)
                    seen.add((size, pixels))
            if parts:
                result.extend(b"".join(parts))
                break
    # Windows never supplies an icon path to the compositor. Resolve
    # the installed theme here and send only validated theme names.
    for key, name in program_names(QIcon):
        result.extend(bytes([255, len(key), len(name)]) + key.encode("ascii") + name.encode("ascii"))
    return bytes(result) if len(result) > 4 else b""


if __name__ == "__main__":
    path = Path(sys.argv[1])
    data = palette()
    # Refresh provisional drag images before the viewer sees the new atlas.
    # A missing drag cache must not disable the window overlays.
    try:
        render(path.with_suffix(".drag"), configured=bool(data))
    except OSError:
        pass
    publish(path, data)
