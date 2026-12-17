"""Resolve an Explorer selection through the current machine's filtered mounts."""
import base64
import json
import math
import os
from pathlib import Path
import re
import stat
import sys
import time

from folders import challenge, labels, match_name, mount_names
from plasma import desktop_env, invoke


def selection(root, machine, window):
    with challenge(root) as (request, note):
        invoke(machine, "drag", {"window": window, "request": request})
        for _ in range(100):
            time.sleep(.02)
            try:
                fd = os.open(note, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
                with os.fdopen(fd, "rb") as reply:
                    if not stat.S_ISREG(os.fstat(fd).st_mode):
                        return []
                    body = reply.read(65537)
                if len(body) > 65536:
                    return []
                if body.startswith((b"[", b"{")):
                    return json.loads(body)
            except (FileNotFoundError, json.JSONDecodeError):
                continue
        return []


def resolve(plan, names):
    if (not isinstance(names, list) or not 1 <= len(names) <= 128
            or not plan.get("personal") or plan.get("remove")):
        return []
    paths = []
    roles = {match_name(label): key for label, key in mount_names(plan).items()}
    canonical = labels(plan)
    for name in names:
        if not isinstance(name, str) or re.search(r"[\\:\x00-\x1f]", name):
            return []
        role, *parts = name.split("/")
        role = match_name(role)
        if (not parts or role not in roles
                or any(not s or s.startswith(".") for s in parts)):
            return []
        base = Path(plan["root"]) / canonical[roles[role]]
        path = base.joinpath(*parts)
        if not base.is_mount() or path.resolve(strict=True) != path:
            return []
        st = path.lstat()
        if (not (stat.S_ISDIR(st.st_mode) or stat.S_ISREG(st.st_mode))
                or st.st_dev != base.stat().st_dev or path in paths):
            return []
        paths.append(path)
    return paths


def thumbnail(path):
    if (path.suffix.lower() not in {".jpg", ".jpeg", ".png", ".bmp", ".webp", ".gif"}
            or not path.is_file() or path.stat().st_size > 32*1024*1024):
        return b""
    os.environ.update(desktop_env(), QT_QPA_PLATFORM="offscreen")
    from PySide6.QtCore import QSize, Qt
    from PySide6.QtGui import QImage, QImageReader, QPainter
    reader = QImageReader(str(path))
    if bytes(reader.format()) not in (b"jpeg", b"png", b"bmp", b"webp", b"gif"):
        return b""
    size = reader.size()
    if size.isEmpty() or size.width()*size.height() > 50000000:
        return b""
    reader.setAutoTransform(True)
    reader.setScaledSize(size.scaled(QSize(114, 114), Qt.KeepAspectRatio))
    picture = reader.read()
    if picture.isNull():
        return b""
    image = QImage(144, 144, QImage.Format_RGBA8888_Premultiplied)
    image.fill(Qt.transparent)
    painter = QPainter(image)
    painter.setOpacity(.94)
    painter.drawImage(22 + (114 - picture.width())//2, 22 + (114 - picture.height())//2, picture)
    painter.end()
    return bytes(image.constBits())


def shell_visual(encoded):
    """Accept one small premultiplied Windows shell bitmap, never a filename."""
    if not isinstance(encoded, str) or not 1 <= len(encoded) <= 49152:
        return b""
    try:
        pixels = base64.b64decode(encoded, validate=True)
    except ValueError:
        return b""
    size = math.isqrt(len(pixels)//4)
    if not 12 <= size <= 96 or len(pixels) != 4*size*size or max(pixels[3::4]) < 64:
        return b""
    if any(max(pixels[i:i+3]) > pixels[i+3] for i in range(0, len(pixels), 4)):
        return b""
    from PySide6.QtCore import QRect, Qt
    from PySide6.QtGui import QImage, QPainter
    src = QImage(pixels, size, size, 4*size, QImage.Format_ARGB32_Premultiplied)
    image = QImage(144, 144, QImage.Format_RGBA8888_Premultiplied)
    image.fill(Qt.transparent)
    painter = QPainter(image)
    painter.setRenderHint(QPainter.SmoothPixmapTransform)
    painter.setOpacity(.92)
    painter.drawImage(QRect(14, 14, 116, 116), src)
    painter.end()
    return bytes(image.constBits())


def folder_visual(marker):
    """Use the per-machine image published with the active Plasma palette."""
    size = 4 * 144 * 144
    try:
        fd = os.open(marker.with_suffix(".drag") / "folder", os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
        with os.fdopen(fd, "rb") as stream:
            if not stat.S_ISREG(os.fstat(fd).st_mode):
                return b""
            data = stream.read(size + 1)
    except OSError:
        return b""
    if len(data) != size or max(data[3::4]) < 96:
        return b""
    return data


def preview(path):
    try:
        data = thumbnail(path)
        if data and max(data[3::4]) > 64:
            return data
    except (OSError, ValueError, RuntimeError, ImportError):
        pass
    os.environ.update(desktop_env(), QT_QPA_PLATFORM="offscreen")
    from icons import document
    return document(path)


def themed_visual(path, folder):
    """Fallback when no matching row was visible at press time."""
    os.environ.update(desktop_env(), QT_QPA_PLATFORM="offscreen")
    from PySide6.QtCore import QRect, Qt, QMimeDatabase
    from PySide6.QtGui import QIcon, QImage, QPainter
    from icons import configure, icon_app
    app = icon_app()
    if not configure():
        return b""
    if folder or (path is not None and path.is_dir()):
        names = ["folder"]
    elif path is not None:
        mime = QMimeDatabase().mimeTypeForFile(path.name, QMimeDatabase.MatchExtension)
        names = [mime.iconName(), mime.genericIconName()]
    else:
        return b""
    for name in names:
        if not name or not QIcon.hasThemeIcon(name):
            continue
        icon = QIcon.fromTheme(name)
        if icon.isNull() or icon.name() != name:
            continue
        image = QImage(144, 144, QImage.Format_RGBA8888_Premultiplied)
        image.fill(Qt.transparent)
        painter = QPainter(image)
        painter.setOpacity(.92)
        icon.paint(painter, QRect(14, 14, 116, 116))
        painter.end()
        data = bytes(image.constBits())
        if max(data[3::4]) >= 96:
            return data
    return b""


def main(window):
    marker = Path(os.environ["GUESTHOUSE_APP_CURSOR_FILE"])
    if (not marker.is_absolute() or not re.fullmatch(r"[0-9]{1,20}", window)
            or not re.fullmatch(r"[A-Za-z0-9_-]{1,96}", marker.stem)):
        return
    plan = json.loads(marker.with_suffix(".folders.json").read_bytes())
    if not plan.get("personal") or plan.get("remove"):
        return
    root = Path(plan["root"])
    if not root.is_absolute() or root.resolve(strict=True) != root:
        return
    reply = selection(root, marker.stem, window)
    palette = marker.with_suffix(".places").is_file()
    visual = b""
    folder = isinstance(reply, dict) and reply.get("folder") is True
    if isinstance(reply, dict):
        if not (folder and palette):
            try:
                visual = shell_visual(reply.get("visual"))
            except (ImportError, RuntimeError, ValueError):
                pass
        reply = reply.get("paths")
    try:
        paths = resolve(plan, reply)
    except OSError:
        paths = []
    if palette and (folder or paths):
        path = paths[0] if paths else None
        if folder or (path is not None and path.is_dir()):
            # A failed theme read must not bring back the native yellow folder.
            visual = folder_visual(marker)
            folder = True
        if not folder or not visual:
            try:
                visual = themed_visual(path, folder) or visual
            except (ImportError, RuntimeError, ValueError, OSError):
                pass
    if not paths and not visual:
        return
    sys.stdout.buffer.write(json.dumps([str(p) for p in paths]).encode() + b"\n")
    sys.stdout.buffer.flush()
    if folder and not visual:
        return
    try:
        sys.stdout.buffer.write(visual or preview(paths[0]))
    except (OSError, ValueError, RuntimeError, ImportError):
        pass


if __name__ == "__main__":
    try:
        main(sys.argv[1])
    except (OSError, KeyError, ValueError, TypeError):
        sys.exit(1)
