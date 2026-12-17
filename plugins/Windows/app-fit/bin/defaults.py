"""Offer the desktop user's current handlers to the signed-in Windows user."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import re
import secrets
import stat
import subprocess
import sys
import time
import unicodedata
from urllib.parse import urlsplit

from file_types import TYPES as FILES

TYPES = {
    "http": "x-scheme-handler/http", "https": "x-scheme-handler/https",
    "mailto": "x-scheme-handler/mailto", **{"." + ext: mime for ext, mime in FILES.items()},
}
REQUEST = re.compile(r"[a-f0-9]{32}\.txt")
LIMIT = 8192


def native(app):
    if not app or not app.get_id():
        return False
    # Guesthouse launchers can be installed by other profiles too.
    return (not app.get_id().lower().startswith(("guesthouse-", "ghlab-"))
            and hasattr(app, "has_key")
            and not any(app.has_key("X-Guesthouse-" + k) for k in ("Owner", "Machine", "Panel"))
            and "guesthouse" not in (app.get_executable() or "").lower())


def handler(kind):
    try:
        from gi.repository.GioUnix import DesktopAppInfo
    except ImportError:
        from gi.repository.Gio import DesktopAppInfo
    # Use the desktop's effective choice. GIO alone may select a fallback
    # application even for an extension with no Plasma association.
    desktop = subprocess.check_output(["xdg-mime", "query", "default", TYPES[kind]],
                                      text=True, timeout=2).strip()
    if not desktop.endswith(".desktop") or "/" in desktop:
        return None
    app = DesktopAppInfo.new(desktop)
    if native(app) and (kind.startswith(".") or app.supports_uris()):
        return app
    return None


def clean(value):
    return value and not any(unicodedata.category(c).startswith("C") for c in value)


def alternatives(mime, preferred=None):
    """Use desktop IDs for selection. A translated name is only a label."""
    from gi.repository import Gio
    apps = {}
    for app in (preferred, *Gio.AppInfo.get_all_for_type(mime)):
        if (native(app) and (app.supports_files() or app.supports_uris())
                and clean(app.get_display_name())):
            apps.setdefault(app.get_id(), app)
    return apps


def app_id(desktop):
    return hashlib.sha256(desktop.encode()).hexdigest()[:20]


def catalog(with_choices=False):
    apps, by_mime, choices = {}, {}, {}
    for kind, mime in TYPES.items():
        if mime not in by_mime:
            app = handler(kind)
            local = alternatives(mime, app) if kind.startswith(".") else {}
            label = (app.get_display_name()[:64] if app and clean(app.get_display_name()) else
                     [a.get_display_name()[:48] for a in list(local.values())[:3]])
            by_mime[mime] = label, local
        label, local = by_mime[mime]
        if label:
            apps[kind] = label
        if with_choices:
            for desktop, app in local.items():
                # Group by desktop identity to send each translated name just once.
                row = choices.setdefault(app_id(desktop), [app.get_display_name()[:64], []])
                row[1].append(kind)
    return {"apps": apps, "choices": choices} if with_choices else apps


def selected_handler(kind, selected):
    preferred = handler(kind)
    if selected is None:
        return preferred
    for desktop, app in alternatives(TYPES[kind], preferred).items():
        if app_id(desktop) == selected:
            return app
    return None


def resolve(root, value, *, transfer=False):
    if not clean(value) or len(value.encode()) > LIMIT or "\\" in value:
        raise ValueError
    if value.startswith("file/"):
        path = root
        for part in value[5:].split("/"):
            if not part or part.startswith(".") or ":" in part:
                raise ValueError
            path = path / part
            if path.is_symlink():
                raise ValueError
        kind = path.suffix.lower()
        if (not transfer and kind not in TYPES) or path.resolve(strict=True) != path:
            raise ValueError
        meta = path.stat()
        if not stat.S_ISREG(meta.st_mode) or meta.st_nlink != 1:
            raise ValueError
        return kind, str(path), (meta.st_dev, meta.st_ino, meta.st_mtime_ns, meta.st_size)
    if re.search(r'\s|["<>]|%(?:00|0a|0d)', value, re.I):
        raise ValueError
    uri = urlsplit(value)
    if uri.scheme in ("http", "https"):
        if not uri.hostname or uri.username is not None or "%" in uri.netloc or uri.port == 0:
            raise ValueError
    elif uri.scheme != "mailto" or uri.netloc or not uri.path:
        raise ValueError
    return uri.scheme, value, None


def transfer_file(root, item, operation):
    # The guest supplies only a source on its verified share. The user
    # chooses the destination on Plasma. KIO handles conflicts and moves.
    from picker import labels
    if operation not in ("copy", "move") or not item.startswith("file/"):
        raise ValueError
    before = resolve(root, item, transfer=True)
    source = Path(before[1])
    es = labels()[0] == "Abrir con"
    action = {"copy": "Copiar" if es else "Copy", "move": "Mover" if es else "Move"}[operation]
    title = f"{action} «{source.name}» " + ("a…" if es else "to…")
    result = subprocess.run(["kdialog", "--title", title, "--getexistingdirectory", str(Path.home())],
                            text=True, stdout=subprocess.PIPE)
    if result.returncode:
        return
    dest = Path(result.stdout.removesuffix("\n"))
    if not dest.is_absolute() or not dest.is_dir() or resolve(root, item, transfer=True) != before:
        raise ValueError
    subprocess.run(["kioclient", operation, source.as_uri(), dest.as_uri() + "/"], check=True)


def dispatch(machine, root, value, windows=()):
    from gi.repository import Gio
    if value.startswith(("move/", "copy/")):
        if "choose" not in windows:
            raise ValueError
        return transfer_file(root, value[5:], value[:4])
    if value.startswith("browse/"):
        item = value[7:]
        if not item.startswith("file/") or "choose" not in windows:
            raise ValueError
        before = resolve(root, item)
        from picker import browse
        return browse(machine, Path(before[1]), windows, lambda: resolve(root, item) == before)
    selected = None
    if value.startswith("app/"):
        match = re.fullmatch(r"app/([a-f0-9]{20})/(file/.+)", value)
        if not match or "choose" not in windows:
            raise ValueError
        selected, value = match.groups()
    kind, target, snapshot = resolve(root, value)
    app = selected_handler(kind, selected)
    if not app:
        raise ValueError
    # Revalidate both sides immediately before handing the request to GIO.
    current = selected_handler(kind, selected)
    if not current or not app.equal(current) or resolve(root, value) != (kind, target, snapshot):
        raise ValueError
    if snapshot is None:
        return app.launch_uris([target], None)
    return app.launch([Gio.File.new_for_path(target)], None)


class Inbox:
    """Read only bounded regular requests from this session's shared folder."""

    def __init__(self, root):
        if not root.is_absolute() or root.resolve(strict=True) != root:
            raise ValueError
        self.path = root / ("GH-Plasma-" + secrets.token_hex(16))
        self.path.mkdir(mode=0o700)
        self.fd = os.open(self.path, os.O_DIRECTORY | os.O_NOFOLLOW)

    def current(self):
        try:
            return os.path.samestat(self.path.lstat(), os.fstat(self.fd))
        except FileNotFoundError:
            return False

    def receive(self):
        with os.scandir(self.fd) as entries:
            for entry in entries:
                if not REQUEST.fullmatch(entry.name):
                    continue
                try:
                    fd = os.open(entry.name, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW, dir_fd=self.fd)
                    try:
                        meta = os.fstat(fd)
                        if (stat.S_ISREG(meta.st_mode) and meta.st_nlink == 1 and 0 < meta.st_size <= LIMIT
                                and abs(time.time() - meta.st_mtime) < 90):
                            data = os.read(fd, LIMIT + 1)
                            if len(data) == meta.st_size:
                                return data.decode()
                    finally:
                        os.close(fd)
                finally:
                    os.unlink(entry.name, dir_fd=self.fd)

    def close(self):
        try:
            if self.current():
                with os.scandir(self.fd) as entries:
                    for entry in entries:
                        if REQUEST.fullmatch(entry.name) and entry.is_file(follow_symlinks=False):
                            os.unlink(entry.name, dir_fd=self.fd)
                self.path.rmdir()
        finally:
            os.close(self.fd)


def versions(env):
    home = Path(env["HOME"])
    config = Path(env.get("XDG_CONFIG_HOME") or home / ".config")
    data = Path(env.get("XDG_DATA_HOME") or home / ".local/share") / "applications"
    dirs = [config, data, *(Path(d) / "applications" for d in
                           (env.get("XDG_DATA_DIRS") or "/usr/local/share:/usr/share").split(":") if d)]
    for directory in dirs:
        for name in ("mimeapps.list", "kde-mimeapps.list", "mimeinfo.cache", ""):
            if directory == config and not name:
                continue
            try:
                yield (directory / name).stat().st_mtime_ns
            except FileNotFoundError:
                yield None


class Defaults:
    def __init__(self, machine, token, env, marker, show, invoke):
        self.machine, self.token = machine, token
        self.env = {k: v for k, v in env.items() if not k.startswith("GUESTHOUSE_")}
        self.marker, self.show, self.invoke = marker, show, invoke
        self.box = self.worker = self.apps = None
        self.windows = ()
        self.browsing = False
        self.choose = False
        self.refresh = self.next_request = self.check = 0
        self.pool = ThreadPoolExecutor(max_workers=1)
        self.job = self.version = None

    def stop(self):
        if self.job:
            self.job.cancel()
            self.job = None
        if self.worker:
            self.worker.terminate()
            self.worker.wait(timeout=2)
            self.worker = None
        self.apps = None
        self.refresh = 0
        if self.box:
            box, self.box = self.box, None
            box.close()

    def unregister(self):
        if self.marker.exists():
            self.invoke(self.machine, "defaults", dict(token=self.token, remove=True))
            self.marker.unlink(missing_ok=True)

    def lookup(self):
        return json.loads(subprocess.check_output(
            [sys.executable, "-B", __file__, "list"], env=self.env, timeout=10))

    def sync(self, apps, choices=None):
        info = self.show(self.machine)
        if not info.get("share") or info.get("share-read-only") != "off":
            self.stop()
            self.unregister()
            raise ValueError
        root = Path(info["share"])
        if self.box and (self.box.path.parent != root or not self.box.current()):
            self.stop()
        browsing = "choose" in self.windows
        choices = choices if browsing and choices else {}
        if not browsing:
            apps = {k: v for k, v in apps.items() if isinstance(v, str)}
        if not apps:
            self.stop()
            self.unregister()
            self.choose = False
            return
        if not self.box:
            self.box = Inbox(root)
        if self.apps != apps or getattr(self, "choices", {}) != choices or self.choose or self.browsing != browsing:
            self.marker.touch(mode=0o600)
            self.invoke(self.machine, "defaults", dict(token=self.token, channel=self.box.path.name,
                                                       apps=apps, choices=choices, choose=self.choose, browse=browsing))
            self.choices = choices
            self.browsing = browsing
            self.apps = apps
            self.choose = False

    def tick(self, active, enabled, now, status, windows=()):
        if ("choose" in windows) != ("choose" in self.windows):
            self.refresh = self.check = 0
        self.windows = tuple(sorted(windows))
        try:
            if not active or not enabled:
                if self.box or self.job:
                    self.stop()
                if active and now >= self.refresh and self.marker.exists():
                    self.refresh = now + 15
                    self.unregister()
                if self.choose:
                    self.choose = False
                    status("warn", "Enable Plasma default apps in App Windows first.")
                return
            if self.job and self.job.done():
                job, self.job = self.job, None
                self.sync(**job.result())
                self.refresh = now + 600
            if not self.job and (now >= self.check or self.choose):
                self.check = now + 1
                current = tuple(versions(self.env))
                if current != self.version or now >= self.refresh or self.choose:
                    self.version = current
                    self.job = self.pool.submit(self.lookup)
            if self.worker:
                if self.worker.poll() is None:
                    return
                if self.worker.returncode:
                    status("warn", "Could not open the request. Check the Plasma app and shared file.")
                self.worker = None
            if self.apps and now >= self.next_request:
                if not self.box.current():
                    self.stop()
                    return
                value = self.box.receive()
                if value:
                    self.next_request = now + 1
                    self.worker = subprocess.Popen([sys.executable, "-B", __file__, "open", self.machine],
                                                   stdin=subprocess.PIPE, env=self.env)
                    with self.worker.stdin as stream:
                        stream.write(json.dumps([str(self.box.path.parent), value, self.windows]).encode())
        except (OSError, ValueError, subprocess.SubprocessError):
            self.choose = False
            self.refresh = now + 15
            status("warn", "Check Plasma default apps, Python GObject and the writable Guesthouse share.")


if __name__ == "__main__":
    try:
        if sys.argv[1:] == ["list"]:
            print(json.dumps(catalog(True), ensure_ascii=False))
        elif len(sys.argv) == 3 and sys.argv[1] == "open":
            directory, item, windows = json.load(sys.stdin)
            dispatch(sys.argv[2], Path(directory), item, windows)
    except Exception:
        # A request may contain private paths or URL parameters.
        sys.exit(1)
