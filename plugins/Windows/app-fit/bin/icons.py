"""Load Plasma artwork for window overlays and drag previews."""
import configparser
import os
from pathlib import Path
import re
import sys
import tempfile


def icon_app():
    from PySide6.QtGui import QGuiApplication
    # Offscreen Qt has no desktop theme by default. Ask for the same icon
    # engine as Dolphin. Qt still supports plain themes without the KDE plugin.
    return QGuiApplication.instance() or QGuiApplication(["guesthouse-icons", "-platformtheme", "kde"])


def configure(*, fallback=False):
    from PySide6.QtGui import QColor, QGuiApplication, QIcon, QPalette
    from plasma import accent_color
    config = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config")
    cfg = configparser.RawConfigParser(strict=False)
    cfg.read([config / "kdedefaults/kdeglobals", config / "kdeglobals"], encoding="utf-8")
    name = cfg.get("Icons", "Theme", fallback=QIcon.themeName() or "breeze").strip()
    data = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share")
    dirs = (os.environ.get("XDG_DATA_DIRS") or "/usr/local/share:/usr/share").split(":")
    paths = [data / "icons", Path.home() / ".icons", *(Path(d) / "icons" for d in dirs if d)]
    if not re.fullmatch(r"[\w][\w. +()-]{0,127}", name) or not any(
            (p / name / "index.theme").is_file() for p in paths if p.is_absolute()):
        if not fallback:
            return False
        name = "breeze"
    accent = accent_color(cfg)
    if accent:
        palette = QGuiApplication.palette()
        palette.setColor(getattr(QPalette.ColorRole, "Accent", QPalette.ColorRole.Highlight), QColor(*accent))
        QGuiApplication.setPalette(palette)
    QIcon.setThemeSearchPaths([str(p) for p in paths if p.is_absolute()])
    QIcon.setFallbackThemeName("breeze" if fallback else "")
    # Even setting the current name explicitly replaces KDE's palette-aware
    # engine with Qt's generic loader. Only select a theme if Qt missed it.
    if QIcon.themeName() != name:
        QIcon.setThemeName(name)
    return True


def publish(path, data):
    if not data:
        path.unlink(missing_ok=True)
        return
    # Duplicate group notifications do not invalidate the frame cache.
    if path.is_file() and path.stat().st_size == len(data) and path.read_bytes() == data:
        return
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as file:
        file.write(data)
    try:
        os.replace(file.name, path)
    finally:
        Path(file.name).unlink(missing_ok=True)


def render(folder, *, configured=False):
    from PySide6.QtCore import Qt, QRect
    from PySide6.QtGui import QImage, QIcon, QPainter
    app = icon_app()
    if configured:
        # Keep the atlas palette for this whole update, including when
        # Plasma starts writing another scheme during the render.
        QIcon.setFallbackThemeName("breeze")
    else:
        configure(fallback=True)
    folder.mkdir(mode=0o700, parents=True, exist_ok=True)
    names = {"folder":"folder", "file":"text-x-generic", "image":"image-x-generic",
             "pdf":"application-pdf", "binary":"application-x-sharedlib", "movie":"video-x-generic"}
    for key, name in names.items():
        icon = QIcon.fromTheme(name)
        if icon.isNull() and key != "folder":
            icon = QIcon.fromTheme("text-x-generic")
        if icon.isNull():
            publish(folder / key, b"")
            continue
        image = QImage(144, 144, QImage.Format_RGBA8888_Premultiplied)
        image.fill(Qt.transparent)
        painter = QPainter(image)
        painter.setOpacity(.9)
        icon.paint(painter, QRect(26, 26, 108, 108))
        painter.end()
        publish(folder / key, bytes(image.constBits()))


if __name__ == "__main__":
    render(Path(sys.argv[1]))


def document(path):
    """Use the same MIME icon lookup as Plasma, without reading document contents."""
    from PySide6.QtCore import Qt, QRect, QMimeDatabase
    from PySide6.QtGui import QIcon, QImage, QPainter
    app = icon_app()
    configure(fallback=True)
    if path.is_dir():
        names = ["folder"]
    else:
        mime = QMimeDatabase().mimeTypeForFile(path.name, QMimeDatabase.MatchExtension)
        names = [mime.iconName(), mime.genericIconName(), "text-x-generic"]
    for name in names:
        if not name:
            continue
        icon = QIcon.fromTheme(name)
        if icon.isNull():
            continue
        image = QImage(144, 144, QImage.Format_RGBA8888_Premultiplied)
        image.fill(Qt.transparent)
        painter = QPainter(image)
        icon.paint(painter, QRect(18, 18, 116, 116))
        painter.end()
        data = bytes(image.constBits())
        if max(data[3::4]) > 100:
            return data
    return b""
