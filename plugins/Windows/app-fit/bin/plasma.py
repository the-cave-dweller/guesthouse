"""Per-machine desktop options. The signed-in account owns all desktop changes."""
import configparser
import hashlib
import json
import os
from pathlib import Path
import pwd
import re
import socket
import struct
import subprocess
import sys
import tempfile
import time

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
TITLE = "Plasma Desktop Integration"
APP = HERE / "plasma_files"


def desktop_env():
    # A machine profile may put Guesthouse's data in a different HOME.
    env = dict(os.environ)
    home = pwd.getpwuid(os.getuid()).pw_dir
    if env.get("HOME") != home:
        env["HOME"] = home
        for k in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME"):
            env.pop(k, None)
        env["XDG_RUNTIME_DIR"] = f"/run/user/{os.getuid()}"
    return env


def desktop_path(kind):
    env = desktop_env()
    default = ".local/share" if kind == "DATA" else ".config"
    return Path(env.get(f"XDG_{kind}_HOME") or Path(env["HOME"]) / default)


def colors(path):
    cfg = configparser.RawConfigParser(strict=False)
    cfg.read(path, encoding="utf-8")

    def rgb(group, key):
        text = cfg.get(group, key, fallback="").strip()
        parts = text.split(",")
        if len(parts) in (3, 4) and all(s.isdecimal() and 0 <= int(s) <= 255 for s in parts):
            return tuple(map(int, parts[:3]))
        if re.fullmatch("#[0-9a-fA-F]{6}", text):
            return tuple(bytes.fromhex(text[1:]))
        return None

    bg = rgb("Colors:Window", "BackgroundNormal") or rgb("Colors:View", "BackgroundNormal")
    fg = rgb("Colors:Window", "ForegroundNormal")
    accent = rgb("General", "AccentColor") or rgb("Colors:Selection", "BackgroundNormal")
    if not bg or not accent:
        return None

    def luma(c):
        return sum(v * w for v, w in zip(c, (299, 587, 114)))

    return dict(light=int(luma(bg) > (luma(fg) if fg else 127500)), rgb=bytes(accent).hex())


def invoke(machine, operation, data):
    subprocess.run([APP, machine, operation], input=json.dumps(data).encode(),
                   timeout=120 if operation == "open" else 9, check=True)


def cli(*args):
    return subprocess.check_output([Path(os.environ["GUESTHOUSE_PROGRAM"]) / "guesthouse-vm", *args],
                                   stdin=subprocess.DEVNULL, timeout=8)


def dialog(*args):
    if args[0] == "--yesnocancel" and args[1] == "--yes-label":
        args = (*args[1:-1], args[0], args[-1])
    return subprocess.run(["kdialog", "--title", TITLE, *args], stdout=subprocess.PIPE,
                          env=desktop_env(), text=True)


def atomic(path, data, mode=0o600):
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as tmp:
        tmp.write(data.encode())
    try:
        os.chmod(tmp.name, mode)
        os.replace(tmp.name, path)
    finally:
        Path(tmp.name).unlink(missing_ok=True)


def identity(machine):
    return hashlib.sha256((str(HERE) + "/" + machine).encode()).hexdigest()[:20]


def pointer_file(machine):
    return Path(os.environ["GUESTHOUSE_PLUGIN_STATE"]) / (machine + ".guest-cursor")


class Appearance:
    def __init__(self, machine):
        self.machine = machine
        self.path = desktop_path("CONFIG") / "kdeglobals"
        self.last = self.candidate = None
        self.after = 0
        self.marker = Path(os.environ["GUESTHOUSE_PLUGIN_STATE"]) / (machine + ".colors")

    def update(self, enabled, now):
        if now < self.after:
            return
        self.after = now + .5
        if not enabled:
            self.restore()
            return
        try:
            current = colors(self.path)
        except (configparser.Error, UnicodeError):
            return
        # Plasma can write the palette and the accent in separate updates.
        # Require the same pair twice so Windows never sees an intermediate mix.
        if not current or current != self.candidate:
            self.candidate = current
            return
        if current == self.last:
            return
        # Leave a reminder to restore on reconnect if sign-out interrupts the request.
        self.after = now + 10
        atomic(self.marker, "pending\n")
        invoke(self.machine, "theme", current)
        self.last = current
        self.after = now + 1.5

    def restore(self):
        self.candidate = None
        if self.marker.is_file():
            self.after = time.monotonic() + 10
            invoke(self.machine, "theme", {"restore": True})
            self.marker.unlink(missing_ok=True)
        self.last = None


TYPES = {
    "txt": "text/plain", "log": "text/x-log", "md": "text/markdown", "json": "application/json",
    "csv": "text/csv", "png": "image/png", "jpg": "image/jpeg", "jpeg": "image/jpeg",
    "bmp": "image/bmp", "tif": "image/tiff", "tiff": "image/tiff", "gif": "image/gif",
    "pdf": "application/pdf", "html": "text/html", "htm": "text/html", "webp": "image/webp",
    "doc": "application/msword", "docx": "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    "rtf": "application/rtf", "odt": "application/vnd.oasis.opendocument.text", "xls": "application/vnd.ms-excel",
    "xlsx": "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    "ods": "application/vnd.oasis.opendocument.spreadsheet", "ppt": "application/vnd.ms-powerpoint",
    "pptx": "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    "odp": "application/vnd.oasis.opendocument.presentation", "mp4": "video/mp4", "mkv": "video/x-matroska",
    "avi": "video/x-msvideo", "mp3": "audio/mpeg", "wav": "audio/x-wav", "flac": "audio/flac",
    "ogg": "audio/ogg", "psd": "image/vnd.adobe.photoshop",
}
APPS = {
    "notepad": ("Notepad", "txt log md json csv"),
    "mspaint": ("Paint", "png jpg jpeg bmp gif tif tiff"),
    "msedge": ("Microsoft Edge", "pdf htm html webp png jpg jpeg gif"),
    "winword": ("Microsoft Word", "docx doc rtf odt"),
    "excel": ("Microsoft Excel", "xlsx xls csv ods"),
    "powerpnt": ("PowerPoint", "pptx ppt odp"),
    "acrord32": ("Acrobat Reader", "pdf"),
    "acrobat": ("Acrobat", "pdf"),
    "wmplayer": ("Windows Media Player", "mp4 avi mp3 wav"),
    "vlc": ("VLC", "mp4 mkv avi mp3 wav flac ogg"),
    "photoshop": ("Photoshop", "psd png jpg jpeg tif tiff"),
    "choose": ("Choose another Windows app…", " ".join(TYPES)),
}


def installed(machine):
    rows = json.loads(subprocess.check_output([APP, machine, "apps"], timeout=15))
    names = {str(r.get("target", "")).split("\\")[-1].casefold() for r in rows}
    # Windows inbox app aliases are not always in the desktop Start catalogue.
    return {k for k in APPS if k in ("notepad", "mspaint", "choose") or k + ".exe" in names}


def menu(machine, key, token, launcher=False):
    name, extensions = APPS[key]
    local = {"choose": "Elegir otra aplicación de Windows…", "notepad": "Bloc de notas",
             "wmplayer": "Reproductor de Windows Media"}.get(key, name)
    icon = {"notepad": "accessories-text-editor", "mspaint": "applications-graphics",
            "msedge": "internet-web-browser", "wmplayer": "multimedia-player",
            "choose": "application-x-executable"}.get(key, "computer")
    mimes = ";".join(sorted({TYPES[x] for x in extensions.split()}))
    program = str(HERE / "plasma.py")
    if any(c in program for c in '\n\r%\\\x00"$' + chr(96)):
        raise ValueError("Unsupported plugin folder name")
    if launcher:
        # Keep the ID stable when this machine returns. Plasma owns the ordering
        # of file handlers, including the Linux fallback while we are offline.
        return f"""[Desktop Entry]
Type=Application
Name={name} · Windows ({machine})
Name[es]={local} · Windows ({machine})
Icon={icon}
NoDisplay=true
Terminal=false
StartupNotify=false
InitialPreference=1
MimeType={mimes};
X-Guesthouse-Owner={token}
Exec=/usr/bin/python3 -B "{program}" request {token} {key} %f
"""
    return f"""[Desktop Entry]
Type=Service
MimeType={mimes};
Actions=windows;
X-KDE-Protocol=file
X-KDE-RequiredNumberOfUrls=1
X-KDE-Submenu=Open in Windows ({machine})
X-KDE-Submenu[es]=Abrir en Windows ({machine})
X-Guesthouse-Owner={token}

[Desktop Action windows]
Name={name}
Name[es]={local}
Icon={icon}
Exec=/usr/bin/python3 -B "{program}" request {token} {key} %f
"""


def valid_document(path, key):
    if key not in APPS or not path.is_absolute() or path.is_symlink() or not path.is_file():
        return False
    if re.search(r'[\x00-\x1f<>:"/\\|?*]', path.name) or path.name.startswith("."):
        return False
    if re.fullmatch(r"(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])", path.name.split(".")[0], re.I):
        return False
    return path.suffix[1:].lower() in APPS[key][1].split()


def address(token):
    return "\0guesthouse-plasma-" + str(os.getuid()) + "-" + token


def same_user(sock):
    creds = sock.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, struct.calcsize("3i"))
    return struct.unpack("3i", creds)[1] == os.getuid()


def native_once(path):
    # A stale action can still be clicked just after sign-out. Never recurse
    # through another Windows launcher or execute the selected file as a command.
    from gi.repository import Gio
    doc = Gio.File.new_for_path(path)
    mime = doc.query_info("standard::content-type", Gio.FileQueryInfoFlags.NONE, None).get_content_type()
    for app in Gio.AppInfo.get_all_for_type(mime):
        ident = app.get_id() or ""
        if not ident or ident.startswith(("guesthouse-", "ghlab-")) or not app.supports_files() and not app.supports_uris():
            continue
        if app.launch([doc], None):
            return
    raise ValueError("No Linux application")


def request(token, key, path):
    with socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET) as client:
        client.settimeout(3)
        try:
            client.connect(address(token))
        except (FileNotFoundError, ConnectionRefusedError):
            # A stale menu can outlive the session. Open once locally only
            # when delivery never started. Retrying after a lost reply could
            # open the same document in two editors.
            if valid_document(Path(path), key):
                return native_once(path)
            raise
        if not same_user(client):
            raise ValueError
        client.sendall(json.dumps([key, path]).encode())
        if client.recv(16) != b"ok":
            raise ValueError("The document cannot be opened")


class Menus:
    def __init__(self, machine):
        self.machine = machine
        self.token = identity(machine)
        self.folder = desktop_path("DATA") / "kio/servicemenus"
        self.server = None
        self.keys = set()
        self.tasks = []

    def apply(self, active):
        if active and self.server is None:
            self.keys = installed(self.machine)
            sock = socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET)
            sock.bind(address(self.token))
            sock.listen(8)
            sock.setblocking(False)
            self.server = sock
        if not active and self.server:
            self.server.close()
            self.server = None
            self.keys = set()
        for key in APPS:
            # Keep the desktop ID stable across sign-ins. Removing just our
            # entries while offline lets KDE choose a local handler without
            # rewriting the user's saved preference in mimeapps.list.
            filename = f"guesthouse-{self.token}-{key}.desktop"
            for folder, launcher in ((self.folder, False), (desktop_path("DATA") / "applications", True)):
                if key == "choose" and launcher:
                    continue
                path = folder / filename
                if path.is_symlink():
                    continue
                if path.exists() and f"X-Guesthouse-Owner={self.token}" not in path.read_text().splitlines():
                    continue
                if key in self.keys:
                    atomic(path, menu(self.machine, key, self.token, launcher), 0o700 if not launcher else 0o600)
                else:
                    path.unlink(missing_ok=True)

    def tick(self):
        self.tasks = [t for t in self.tasks if t.poll() is None]
        if not self.server:
            return
        try:
            peer, _ = self.server.accept()
        except BlockingIOError:
            return
        with peer:
            peer.settimeout(.5)
            if not same_user(peer):
                return
            key, path = json.loads(peer.recv(32768))
            if key not in self.keys or not valid_document(Path(path), key):
                return
            self.tasks.append(subprocess.Popen([sys.executable, "-B", __file__, "send", self.machine, key, path]))
            peer.sendall(b"ok")


FOLDERS = ("DESKTOP", "DOCUMENTS", "DOWNLOAD", "PICTURES", "VIDEOS", "MUSIC")


def known_dirs():
    env = desktop_env()
    home = Path(env["HOME"]).resolve()
    found = {}
    # Match roles, never translated names. An unset XDG role can resolve
    # to the home directory. Treat that as disabled instead of sharing home.
    for key in FOLDERS:
        raw = subprocess.check_output(["xdg-user-dir", key], env=env, text=True, timeout=3).rstrip("\n")
        path = Path(raw)
        if not path.is_absolute() or not path.is_dir() or re.search(r"[\x00-\x1f]", raw):
            continue
        path = path.resolve()
        if path == home or path in home.parents or path in found.values() or path == Path("/"):
            continue
        found[key] = path
    return found


def show(machine):
    info = json.loads(cli("show", machine, "--json"))
    if info.get("id") != machine:
        raise ValueError("Machine mismatch")
    return info


def config(machine):
    return Path(os.environ["GUESTHOUSE_PLUGIN_STATE"]) / (machine + ".folders.json")


def read_plan(machine):
    file = config(machine)
    return json.loads(file.read_text()) if file.exists() else None


# Dedicated shares leave existing content where it is. A link with the
# expected name alone is insufficient proof that we created it.
def linux_links(machine, plan, remove):
    if plan["direct"]:
        return
    root = Path(plan["root"])
    for key, place in plan["dirs"].items():
        path = Path(place) / ("Windows (" + machine + ")")
        target = root / key
        if remove:
            if path.is_symlink() and path.readlink() == target:
                path.unlink()
        elif target.is_dir() and not path.exists() and not path.is_symlink():
            path.symlink_to(target, target_is_directory=True)


def shortcuts(machine, plan, remove):
    invoke(machine, "links", dict(token=identity(machine), machine=machine, keys=list(plan["dirs"]),
                                  direct=plan["direct"], remove=remove))
    linux_links(machine, plan, remove)


def tr(english, spanish):
    env = desktop_env()
    lang = next((env[k] for k in ("LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG") if env.get(k)), "")
    return spanish if re.split(r"[:_.-]", lang.lower())[0] == "es" else english


def configure(machine):
    info = show(machine)
    existing = info.get("share")
    plan = read_plan(machine)
    if plan and existing == plan["root"]:
        choice = dialog("--yesnocancel", "--yes-label", tr("Unlink", "Desvincular"),
                        "--no-label", tr("Refresh shortcuts", "Actualizar accesos"),
                        tr("Windows can write to ", "Windows puede escribir en ") + existing +
                        tr("\nUnlink removes shortcuts now and disconnects the drive at shutdown. Files are kept.",
                           "\nSe quitarán los accesos y se desconectará la unidad al apagar Windows. "
                           "Se conservarán los archivos."))
        if choice.returncode not in (0, 1):
            return
        remove = choice.returncode == 0
        shortcuts(machine, plan, remove)
        plan["remove"] = remove
        atomic(config(machine), json.dumps(plan))
        return
    if existing != "none":
        dialog("--sorry", tr("This machine already shares a folder. It will be kept.",
                             "Esta máquina ya tiene una carpeta compartida. Se conservará sin cambios."))
        return
    if plan and not plan["remove"]:
        if dialog("--yesno", tr("Cancel the folder links scheduled for the next shutdown?",
                                "¿Cancelar la vinculación pendiente para el próximo apagado?")).returncode == 0:
            config(machine).unlink(missing_ok=True)
        return
    dirs = known_dirs()
    if not dirs:
        dialog("--sorry", tr("No available XDG folders.", "No se encontraron carpetas XDG disponibles."))
        return
    # The returned tags are stable roles, independent of path names and UI language.
    items = [part for key, path in dirs.items() for part in (key, str(path), "on")]
    whole = tr("Share the entire folder, including existing files (select one folder only)",
               "Compartir la carpeta completa con sus archivos actuales (elige solo una carpeta)")
    text = tr("Windows ({}) can read, edit and delete files in a new Windows ({}) subfolder "
              "in each selected location. The drive connects after shutting Windows down and starting it again.",
              "Windows ({}) podrá leer, modificar y borrar archivos en una nueva subcarpeta Windows ({}) "
              "de cada ubicación marcada. La unidad se conectará al apagar y volver a iniciar Windows.")
    selection = dialog("--separate-output", "--ok-label", tr("Share selection", "Compartir selección"),
                       "--checklist", text.format(machine, machine), *items, "DIRECT", whole, "off")
    if selection.returncode:
        return
    selected = set(selection.stdout.splitlines())
    direct = "DIRECT" in selected
    selected.discard("DIRECT")
    if not selected.issubset(dirs):
        return
    if direct and len(selected) != 1:
        dialog("--sorry", tr("To share existing files, select exactly one folder.",
                             "Para compartir archivos existentes elige solo una carpeta."))
        return
    keys = [key for key in dirs if key in selected]
    if not keys:
        return
    # Guesthouse refuses hidden home folders and paths inside its own data.
    home = Path(desktop_env()["HOME"]).resolve()
    root = dirs[keys[0]] if direct else home / "Guesthouse" / "Shared" / identity(machine)
    places = {key: str(dirs[key]) for key in keys}
    if not direct:
        for path in places.values():
            link = Path(path) / ("Windows (" + machine + ")")
            if link.exists() or link.is_symlink():
                dialog("--sorry", tr("This entry already exists ", "Ya existe una entrada en ") + str(link))
                return
        if root.exists() or root.is_symlink():
            # Never include data from a previous pairing in a new share.
            root = root.with_name(root.name + "-" + os.urandom(5).hex())
    if not direct:
        for parent in (root.parent.parent, root.parent):
            if parent.is_symlink() or parent.resolve() != parent:
                raise ValueError("Unexpected shared folder location")
            parent.mkdir(mode=0o700, exist_ok=True)
        root.mkdir(mode=0o700, exist_ok=False)
        for key in keys:
            (root / key).mkdir(mode=0o700)
    plan = dict(root=str(root), dirs=places, direct=direct, remove=False)
    atomic(config(machine), json.dumps(plan))


def apply_after_stop(machine):
    # Never edit a live VM or replace another share. A fresh invocation of
    # Guesthouse validates the directory again while the machine is off.
    for _ in range(90):
        state = json.loads(cli("status", machine, "--json"))
        if state.get("state") == "off":
            break
        time.sleep(2)
    else:
        return
    plan = read_plan(machine)
    if not plan:
        return
    existing = show(machine).get("share")
    if plan["remove"]:
        if existing == plan["root"]:
            cli("set", machine, "share", "none")
            if plan.get("restore_read_only"):
                cli("set", machine, "share-read-only", "on")
        config(machine).unlink(missing_ok=True)
    elif existing == "none":
        entries = json.loads(cli("plugins", "list", machine, "--json"))["plugins"]
        if not any(e["id"] == "app-fit" and e["machine"]["enabled"] and not e["machine"]["waits"] for e in entries):
            return
        root = Path(plan["root"])
        if root.is_dir() and root.resolve() == root and root not in Path(desktop_env()["HOME"]).resolve().parents:
            if root == Path(desktop_env()["HOME"]).resolve():
                return
            cli("set", machine, "share", str(root))
            # The CLI reports read-only only after the share is connected.
            if show(machine).get("share-read-only") == "on":
                plan["restore_read_only"] = True
                atomic(config(machine), json.dumps(plan))
                cli("set", machine, "share-read-only", "off")


def send_file(machine, key, path):
    if not valid_document(path, key):
        raise ValueError("Unexpected file")
    share = show(machine).get("share", "none")
    resolved = path.resolve(strict=True)
    if share != "none" and resolved.is_relative_to(Path(share).resolve()):
        data = dict(relative=str(resolved.relative_to(Path(share).resolve())).replace("/", "\\"))
    else:
        prompt = tr("Send a temporary copy of {} to Windows ({})? Use Save As to keep changes.",
                    "¿Enviar una copia temporal de {} a Windows ({})? Usa Guardar como para conservar los cambios.")
        if dialog("--yesno", prompt.format(path.name, machine)).returncode:
            return
        data = dict(local=str(resolved), name=path.name)
    invoke(machine, "open", dict(app=key + ".exe", **data))


class Desktop:
    def __init__(self, machine, options):
        self.machine = machine
        self.options = options
        self.theme = Appearance(machine)
        self.menus = Menus(machine)
        from panel import Panel
        self.panel = Panel(machine, identity(machine), desktop_path("DATA") / "applications", desktop_env())
        from monitor import Monitor
        self.monitor = Monitor(machine)
        self.monitor_after = 0
        from selection import Selection
        self.selection = Selection(machine)
        self.select_after = 0
        self.active = False
        self.enabled = None
        self.after = 0
        self.dialog = None
        self.linked = False
        self.set_pointer()

    def set_pointer(self):
        path = pointer_file(self.machine)
        if self.options.get("linux_cursor", True):
            path.unlink(missing_ok=True)
        else:
            atomic(path, "guest\n")

    def changed(self, options):
        old, self.options = self.options, options
        self.after = self.theme.after = 0
        self.set_pointer()
        if old.get("folders") != options.get("folders") and self.active:
            if not self.dialog or self.dialog.poll() is not None:
                self.dialog = subprocess.Popen([sys.executable, "-B", __file__, "folders", self.machine])

    def tick(self, signed, status, windows=True):
        now = time.monotonic()
        if not signed or now < self.after:
            return
        self.active = windows
        try:
            self.panel.tick(self.options.get("dynamic_pins") is True, now)
        except (OSError, ValueError, TypeError, subprocess.SubprocessError):
            status("warn", "Cannot refresh pinned apps. Check Plasma and qdbus6.")
        # A side query can start the App Windows helper. It rearranges the
        # entire desktop for capture, so never probe it in Show Screen.
        if not windows:
            # Restore the native binding when leaving App Windows. The
            # screen viewer cannot map a click to an individual guest app.
            if self.selection.enabled:
                self.selection.stop()
            if self.enabled:
                self.menus.apply(False)
                self.enabled = None
            if self.monitor.bus:
                self.monitor.stop(False)
            return
        if now >= self.select_after:
            try:
                self.selection.tick(self.options.get("close_selected") is True)
            except Exception:
                self.select_after = now + 20
                status("warn", "Check the default Meta+Ctrl+Esc shortcut and Python D-Bus support.")
        if now >= self.monitor_after:
            try:
                if self.options.get("monitor") is True:
                    self.monitor.tick()
                else:
                    self.monitor.stop(True)
            except Exception:
                self.monitor_after = now + 10
                status("warn", "Check the Windows selection, Plasma System Monitor and Python GObject.")
        try:
            self.theme.update(self.options.get("theme_sync") is True, now)
        except (OSError, ValueError, subprocess.SubprocessError):
            status("warn", "Could not synchronize Windows colors. Retrying.")
        try:
            desired = self.options.get("open_with") is True
            if desired != self.enabled:
                self.menus.apply(desired)
                self.enabled = desired
            self.menus.tick()
            if not self.linked:
                plan = read_plan(self.machine)
                if plan and not plan["remove"] and show(self.machine).get("share") == plan["root"]:
                    shortcuts(self.machine, plan, False)
                self.linked = True
            if self.dialog and self.dialog.poll() is not None:
                failed = self.dialog.returncode
                self.dialog = None
                if failed:
                    status("warn", "Could not update folder links. Check KDialog and the shared drive.")
        except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError):
            self.after = now + 8
            status("warn", "Desktop integration could not reach a requested feature. Retrying.")

    def close(self, reason):
        try:
            self.panel.close(reason)
        except (OSError, ValueError, TypeError, subprocess.SubprocessError):
            # Panel availability must not decide whether we release the
            # shortcut, file handlers or the viewer when a session ends.
            print("Could not synchronize Plasma launchers.", file=sys.stderr)
        if self.dialog and self.dialog.poll() is None:
            self.dialog.terminate()
        try:
            self.selection.stop()
        finally:
            self.monitor.stop(reason == "disabled")
        self.menus.apply(False)
        self.linked = False
        self.enabled = None
        if reason in ("stopping", "stopped") and config(self.machine).exists():
            subprocess.Popen([sys.executable, "-B", __file__, "apply", self.machine],
                             start_new_session=True, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                             stderr=subprocess.DEVNULL)
        if self.active and reason == "disabled":
            self.theme.restore()
        self.theme.last = None
        self.active = False


if __name__ == "__main__":
    try:
        command, machine, *args = sys.argv[1:]
        if not re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9_-]{0,95}", machine):
            raise ValueError
        if command == "request":
            request(machine, *args)
        elif command == "send":
            send_file(machine, args[0], Path(args[1]))
        elif command == "folders":
            configure(machine)
        elif command == "apply":
            apply_after_stop(machine)
    except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError):
        if command != "apply":
            dialog("--error", tr("The operation failed. Check the session and Plasma plugin.",
                                 "No se pudo completar la operación. Verifica la sesión y el plugin de Plasma."))
        raise SystemExit(1)
