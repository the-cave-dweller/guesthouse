"""Render exact Plasma icon names into multi-resolution Windows icons."""
import base64
import configparser
import json
import os
from pathlib import Path
import pwd
import re
import struct

# The first match for a role wins. Never substitute the generic folder or
# a generic application icon for a missing place, device or action.
NAMES = {
    "folder": ("folder",),
    "open": ("folder-open",),
    "desktop": ("user-desktop", "folder-desktop"),
    "home": ("user-home", "folder-home"),
    "documents": ("folder-documents",),
    "downloads": ("folder-download", "folder-downloads"),
    "pictures": ("folder-pictures",),
    "music": ("folder-music",),
    "videos": ("folder-videos", "folder-video"),
    "computer": ("computer",),
    "network": ("network-workgroup",),
    "trash": ("user-trash",),
    "full": ("user-trash-full",),
    "disk": ("drive-harddisk",),
    "optical": ("drive-optical",),
    "settings": ("preferences-system",),
    "printers": ("printer",),
    "favorites": ("folder-favorites",),
    "recent": ("folder-recent",),
    "fonts": ("preferences-desktop-font", "folder-font"),
}
SIZES = (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)


def desktop():
    # A machine profile may point HOME and the XDG directories at an
    # isolated Guesthouse configuration instead of the actual desktop.
    home = Path(pwd.getpwuid(os.getuid()).pw_dir)
    env = os.environ if os.environ.get("HOME") == str(home) else {}
    config = Path(env.get("XDG_CONFIG_HOME") or home / ".config")
    data = Path(env.get("XDG_DATA_HOME") or home / ".local/share")
    system = (env.get("XDG_DATA_DIRS") or "/usr/local/share:/usr/share").split(":")
    paths = [data / "icons", home / ".icons", *(Path(s) / "icons" for s in system)]
    return config / "kdeglobals", [str(p) for p in paths if p.is_absolute()]


def active_theme(config):
    cfg = configparser.RawConfigParser(strict=False)
    cfg.read(config, encoding="utf-8")
    name = cfg.get("Icons", "Theme", fallback="breeze").strip()
    return name if re.fullmatch(r"[\w][\w. +()-]{0,127}", name) else ""


def ico(parts):
    offset = 6 + 16 * len(parts)
    entries = []
    for size, png in parts:
        entries.append(struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(png), offset))
        offset += len(png)
    return struct.pack("<HHH", 0, 1, len(parts)) + b"".join(entries + [png for _, png in parts])


def render(icon):
    from PySide6.QtCore import QBuffer, QIODevice, Qt
    from PySide6.QtGui import QImage, QPainter
    parts = []
    for size in SIZES:
        image = QImage(size, size, QImage.Format_RGBA8888_Premultiplied)
        image.fill(Qt.transparent)
        painter = QPainter(image)
        icon.paint(painter, image.rect())
        painter.end()
        if max(bytes(image.constBits())[3::4]) < 64:
            continue
        buf = QBuffer()
        if buf.open(QIODevice.WriteOnly) and image.save(buf, "PNG"):
            parts.append((size, bytes(buf.data())))
    return ico(parts) if parts else b""


def collect(name, paths):
    from PySide6.QtGui import QGuiApplication, QIcon
    if not name or not any((Path(p) / name / "index.theme").is_file() for p in paths):
        return {}
    app = QGuiApplication.instance() or QGuiApplication([])
    QIcon.setThemeSearchPaths(paths)
    QIcon.setFallbackThemeName("")
    QIcon.setThemeName(name)
    result = {}
    for role, options in NAMES.items():
        for key in options:
            # Qt also accepts progressively shorter names when looking up
            # "folder-foo". Such a match would flatten every special folder.
            icon = QIcon.fromTheme(key)
            if icon.isNull() or icon.name() != key or not QIcon.hasThemeIcon(key):
                continue
            data = render(icon)
            if data and len(data) <= 180000 and data not in result.values():
                result[role] = data
                break
    return result


def encode(icons):
    # Never replace an unrelated icon to fill a hole in an incomplete theme.
    # Keep under the session helper's line limit after both Base64 encodings.
    size = 0
    payload = {}
    for name, data in icons.items():
        value = base64.b64encode(data).decode("ascii")
        size += len(value) + len(name) + 6
        if size >= 1999000:
            break
        payload[name] = value
    return json.dumps(payload, separators=(",", ":")).encode("ascii")


if __name__ == "__main__":
    import sys
    config, paths = desktop()
    sys.stdout.buffer.write(encode(collect(active_theme(config), paths)))
