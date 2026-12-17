"""Per-machine desktop options. The signed-in account owns all desktop changes."""
import configparser
from concurrent.futures import ThreadPoolExecutor
import html
import hashlib
import json
import os
from pathlib import Path
import pwd
import re
import socket
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import folders
from file_types import MEDIA, TYPES as SHARED_TYPES

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
TITLE = "Windows to Plasma Translation Layer"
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


def rgb(cfg, group, key):
    text = cfg.get(group, key, fallback="").strip()
    parts = [s.strip() for s in text.split(",")]
    if len(parts) in (3, 4) and all(re.fullmatch(r"[0-9]{1,3}", s) and int(s) <= 255 for s in parts):
        # A transparent accent asks Plasma to use the scheme's own color.
        if key == "AccentColor" and len(parts) == 4 and int(parts[3]) == 0:
            return None
        return tuple(map(int, parts[:3]))
    if re.fullmatch("#[0-9a-fA-F]{6}", text):
        return tuple(bytes.fromhex(text[1:]))
    return None


def accent_color(cfg):
    return rgb(cfg, "General", "AccentColor") or rgb(cfg, "Colors:Selection", "BackgroundNormal")


def colors(path):
    cfg = configparser.RawConfigParser(strict=False)
    cfg.read(path, encoding="utf-8")
    bg = rgb(cfg, "Colors:Window", "BackgroundNormal") or rgb(cfg, "Colors:View", "BackgroundNormal")
    fg = rgb(cfg, "Colors:Window", "ForegroundNormal")
    accent = accent_color(cfg)
    if not bg or not accent:
        return None

    def luma(c):
        return sum(v * w for v, w in zip(c, (299, 587, 114)))

    return dict(light=int(luma(bg) > (luma(fg) if fg else 127500)), rgb=bytes(accent).hex())


def invoke(machine, operation, data):
    subprocess.run([APP, machine, operation], input=json.dumps(data).encode(),
                   timeout=120 if operation == "open" else (14 if operation == "defaults" else 9), check=True)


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

# Dolphin offers INI documents as plain text. Keep the Windows defaults
# catalog unchanged when opening them explicitly with Notepad.
TYPES = {**SHARED_TYPES, "ini": "text/plain"}
APPS = {
    "notepad": ("Notepad", "txt ini log md json csv"),
    "mspaint": ("Paint", "png jpg jpeg bmp gif tif tiff"),
    "msedge": ("Microsoft Edge", "pdf htm html webp png jpg jpeg gif"),
    "winword": ("Microsoft Word", "docx doc rtf odt"),
    "excel": ("Microsoft Excel", "xlsx xls csv ods"),
    "powerpnt": ("PowerPoint", "pptx ppt odp"),
    "acrord32": ("Acrobat Reader", "pdf"),
    "acrobat": ("Acrobat", "pdf"),
    "photos": ("Photo Viewer", "png jpg jpeg bmp gif tif tiff webp avif heic heif ico jfif jpe jxl"),
    "snippingtool": ("Snipping Tool", "png jpg jpeg bmp gif tif tiff ico jfif jpe"),
    "mediaplayer": ("Media Player", " ".join(MEDIA)),
    "wmplayer": ("Windows Media Player Legacy", "mp4 avi mp3 wav"),
    "vlc": ("VLC", " ".join(MEDIA)),
    "photoshop": ("Photoshop", "psd png jpg jpeg tif tiff"),
    "choose": ("Choose another Windows app…", " ".join(TYPES)),
    "run": ("Run in Windows", "exe"),
}


# Match the filename separately. The normal PE MIME type is shared
# with libraries and screen savers, which must keep their Linux handlers.
PROGRAM = "application/x-guesthouse-windows-program"
PROGRAM_XML = f"""<?xml version="1.0" encoding="UTF-8"?>
<mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">
  <mime-type type="{PROGRAM}">
    <comment>Windows executable</comment>
    <sub-class-of type="application/vnd.microsoft.portable-executable"/>
    <icon name="application-x-executable"/>
    <glob pattern="*.exe" weight="90"/>
  </mime-type>
</mime-info>
"""


def program_type(token, active):
    root = desktop_path("DATA") / "mime"
    path = root / "packages" / f"guesthouse-{token}-exe.xml"
    if path.is_symlink() or path.exists() and path.read_text() != PROGRAM_XML:
        raise ValueError("Unexpected MIME definition")
    if active == path.exists():
        return False
    if active:
        atomic(path, PROGRAM_XML, 0o644)
    else:
        path.unlink()
    try:
        subprocess.run(["update-mime-database", root], check=True, env=desktop_env(), timeout=10)
    except (OSError, subprocess.SubprocessError):
        if active:
            path.unlink(missing_ok=True)
        else:
            atomic(path, PROGRAM_XML, 0o644)
        raise
    return True


def installed(machine):
    rows = json.loads(subprocess.check_output([APP, machine, "apps"], timeout=15))
    names = {str(r.get("target", "")).split("\\")[-1].casefold() for r in rows}
    # Windows inbox app aliases are not always in the desktop Start catalogue.
    return {k for k in APPS if k != "run" and (k in ("notepad", "mspaint", "choose") or k + ".exe" in names)}


def app_icon(key):
    return {"notepad": "accessories-text-editor", "mspaint": "applications-graphics",
            "msedge": "internet-web-browser", "wmplayer": "multimedia-player",
            "photos": "image-viewer", "snippingtool": "spectacle",
            "mediaplayer": "multimedia-player", "run": "application-x-executable",
            "vlc": "vlc", "choose": "system-run"}.get(key, "computer")


def menu(machine, key, token, launcher=False):
    name, extensions = APPS[key]
    icon = app_icon(key)
    translated = {"photos": "Visor de fotos", "snippingtool": "Recortes",
                  "mediaplayer": "Reproductor multimedia"}.get(key, name)
    localized = f"Name[es]={translated}" if translated != name else ""
    mimes = PROGRAM if key == "run" else ";".join(sorted({TYPES[x] for x in extensions.split()}))
    program = str(HERE / "plasma.py")
    if any(c in program for c in '\n\r%\\\x00"$' + chr(96)):
        raise ValueError("Unsupported plugin folder name")
    if launcher:
        # Keep the ID stable when this machine returns. Plasma owns the ordering
        # of file handlers, including the Linux fallback while we are offline.
        return f"""[Desktop Entry]
Type=Application
Name={name} · Windows ({machine})
{localized + " · Windows (" + machine + ")" if localized else ""}
Icon={icon}
NoDisplay={"true" if key == "run" else "false"}
Categories=Utility;
GenericName=Open a supported document in Windows
Terminal=false
StartupNotify=false
InitialPreference={100 if key == "run" else 1}
MimeType={mimes};
X-Guesthouse-Owner={token}
Exec=/usr/bin/python3 -B "{program}" request {token} {key} %f
"""
    if key == "choose":
        return f"""[Desktop Entry]
Type=Service
MimeType={mimes};
Actions=browse;
X-KDE-Protocol=file
X-KDE-RequiredNumberOfUrls=1
X-Guesthouse-Owner={token}

[Desktop Action browse]
Name=Explore more… (Plasma + Windows · {machine})
Name[es]=Explorar más… (Plasma + Windows · {machine})
Icon=system-run
Exec=/usr/bin/python3 -B "{program}" browse {token} %f
"""
    return f"""[Desktop Entry]
Type=Service
MimeType={mimes};
Actions=windows;
X-KDE-Protocol=file
X-KDE-RequiredNumberOfUrls=1
X-KDE-Submenu=Open in Windows ({machine})
X-Guesthouse-Owner={token}

[Desktop Action windows]
Name={name}
{localized}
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


def can_launch(key):
    return key in APPS and key not in ("choose", "run")


def launch_app(machine, key):
    if not can_launch(key):
        raise ValueError("Expected an application")
    invoke(machine, "open", {"app": key + ".exe", "launch": True})


def request(token, key, path=None, *, browse=False, prefer=None, fallback=True):
    # The same desktop entry may be chosen in File Associations or
    # invoked from KRunner without a file. Never guess a user document.
    if key not in APPS or (key == "run" and not path):
        raise ValueError("Unknown handler")
    if path is None and (browse or prefer):
        raise ValueError("Missing document")
    if path is None and key == "choose":
        suffixes = " ".join("*." + ext for ext in APPS[key][1].split())
        chosen = dialog("--getopenfilename", str(Path(desktop_env()["HOME"])), suffixes)
        if chosen.returncode or not chosen.stdout.rstrip("\n"):
            return
        path = chosen.stdout.rstrip("\n")
    if path is not None and not valid_document(Path(path), key):
        raise ValueError("Unexpected file")

    with socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET) as client:
        client.settimeout(3)
        try:
            client.connect(address(token))
        except (FileNotFoundError, ConnectionRefusedError):
            # A stale menu can outlive the session. Open once locally only
            # when delivery never started. Retrying after a lost reply could
            # open the same document in two editors.
            if fallback and path is not None and key != "run" and valid_document(Path(path), key):
                return native_once(path)
            raise
        if not same_user(client):
            raise ValueError
        action = "prefer:" + prefer if prefer else ("browse" if browse else key)
        client.sendall(json.dumps([action, path]).encode())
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

    def apply(self, active, run_exe=False):
        self.keys = installed(self.machine) if active else set()
        if run_exe:
            self.keys.add("run")
        if self.keys and self.server is None:
            sock = socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET)
            sock.bind(address(self.token))
            sock.listen(8)
            sock.setblocking(False)
            self.server = sock
        if not self.keys and self.server:
            self.server.close()
            self.server = None
            self.keys = set()
        changed = program_type(self.token, run_exe)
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
                    content = menu(self.machine, key, self.token, launcher)
                    if path.is_file() and path.read_text() == content and os.access(path, os.X_OK):
                        continue
                    atomic(path, content, 0o700)
                elif path.exists():
                    path.unlink()
                else:
                    continue
                changed = True
        # Refresh once per batch. Plasma can otherwise keep offering a
        # disconnected guest until the next unrelated desktop file change.
        if changed:
            self.refresh()

    @staticmethod
    def refresh():
        if shutil.which("update-desktop-database"):
            try:
                subprocess.run(["update-desktop-database", desktop_path("DATA") / "applications"],
                               env=desktop_env(), timeout=6, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            except (OSError, subprocess.SubprocessError):
                pass
        try:
            subprocess.Popen(["kbuildsycoca6"], env=desktop_env(), stdout=subprocess.DEVNULL,
                             stderr=subprocess.DEVNULL)
        except OSError:
            pass

    def tick(self, large=False, direct=False):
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
            packet = json.loads(peer.recv(32768))
            if not isinstance(packet, list) or len(packet) != 2 or not isinstance(packet[0], str):
                return
            key, path = packet
            browse = key == "browse"
            prefer = re.fullmatch(r"prefer:([0-9a-f]{20})", key)
            if browse or prefer:
                key = "choose"
            if key not in self.keys:
                return
            if path is None and can_launch(key):
                # No %f means the app itself. Do not enter the file transfer
                # path, pick a document, or change any stored associations.
                self.tasks.append(subprocess.Popen([sys.executable, "-B", __file__, "launch", self.machine, key]))
            elif not isinstance(path, str) or not valid_document(Path(path), key):
                return
            elif prefer:
                args = [sys.executable, "-B", __file__, "prefer", self.machine, prefer[1],
                        Path(path).suffix.lower()]
                self.tasks.append(subprocess.Popen(args))
            elif browse:
                args = [sys.executable, "-B", HERE / "picker.py", self.machine, path, *sorted(self.keys)]
                env = {k: v for k, v in desktop_env().items() if not k.startswith("GUESTHOUSE_")}
                self.tasks.append(subprocess.Popen(args, env=env))
            else:
                args = [sys.executable, "-B", __file__, "send", self.machine, key, path]
                if large:
                    args.append("large")
                if direct:
                    args.append("direct")
                self.tasks.append(subprocess.Popen(args))
            peer.sendall(b"ok")


FOLDERS = ("DESKTOP", "DOCUMENTS", "DOWNLOAD", "PICTURES", "VIDEOS", "MUSIC")


def known_dirs():
    env = desktop_env()
    home = Path(env["HOME"]).resolve()
    found = {}
    # Match roles, never translated names. An unset XDG role can resolve
    # to the home directory. Treat that as disabled instead of sharing home.
    for key in FOLDERS:
        try:
            raw = subprocess.check_output(["xdg-user-dir", key], env=env, text=True,
                                          encoding="utf-8", timeout=3).rstrip("\n")
        except (UnicodeError, subprocess.SubprocessError):
            continue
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


def reset_request(machine):
    return config(machine).with_name(machine + ".reset.json")


def read_plan(machine):
    file = config(machine)
    return json.loads(file.read_bytes()) if file.exists() else None


# Dedicated shares leave existing content where it is. A link with the
# expected name alone is insufficient proof that we created it.
def linux_links(machine, plan, remove):
    if plan["direct"]:
        return
    root = Path(plan["root"])
    for key, place in plan["dirs"].items():
        expected = plan.get("folder_ids", {}).get(key)
        if expected and folder_ids({key: place}).get(key) != expected:
            continue
        path = Path(place) / ("Windows (" + machine + ")")
        target = root / key
        if remove:
            if path.is_symlink() and path.readlink() == target:
                path.unlink()
        elif target.is_dir() and not path.exists() and not path.is_symlink():
            path.symlink_to(target, target_is_directory=True)


def folder_ids(dirs):
    # A translated label is not an identity. Bind a role to the directory the
    # user chose so an unrelated directory at the same name is never picked up.
    result = {}
    for key, name in dirs.items():
        try:
            st = Path(name).stat()
            result[key] = [st.st_dev, st.st_ino]
        except OSError:
            continue
    return result


def follow_renames(machine, plan):
    # The guest drive of a direct share has a saved absolute path. Only the
    # user may reselect it. Dedicated shares keep the same private root.
    saved = plan.get("folder_ids", {})
    if plan["direct"] or not saved:
        return
    current = known_dirs()
    found = folder_ids(current)
    changed = False
    for key, identity in saved.items():
        if key in plan["dirs"] and found.get(key) == identity and str(current[key]) != plan["dirs"][key]:
            plan["dirs"][key] = str(current[key])
            changed = True
    if changed:
        atomic(config(machine), json.dumps(plan, ensure_ascii=False))


def shortcuts(machine, plan, remove):
    follow_renames(machine, plan)
    data = dict(token=identity(machine), machine=machine, keys=list(plan["dirs"]),
                direct=plan["direct"], remove=remove)
    if remove:
        invoke(machine, "links", data)
    else:
        with folders.challenge(plan["root"]) as (request, _):
            invoke(machine, "links", dict(data, request=request))
    linux_links(machine, plan, remove)


def personal_plan(machine, dirs, root, previous=None):
    home = Path(desktop_env()["HOME"]).resolve()
    places = {k: str(p) for k, p in dirs.items() if folders.eligible(Path(p), home, root)}
    if not places or len(set(places.values())) != len(places):
        raise ValueError("No distinct personal folders")
    ids = folder_ids(places)
    if set(ids) != set(places):
        raise ValueError("A folder is unavailable")
    plan = dict(root=str(root), dirs=places, folder_ids=ids, direct=False, personal=True, remove=False)
    plan["localized"] = True
    if previous and previous.get("restore_read_only"):
        plan["restore_read_only"] = True
    return plan


def configure(machine):
    info = show(machine)
    existing = info.get("share")
    plan = read_plan(machine)
    if existing != "none" and (not plan or existing != plan["root"]):
        dialog("--sorry", "This machine already shares another folder. Its settings will stay in place.")
        return
    home = Path(desktop_env()["HOME"]).resolve()
    if plan and not plan.get("remove"):
        root = Path(plan["root"])
        # An existing whole-directory share has no safe child mount points.
        # Preserve it until its owner explicitly disconnects it.
        if plan["direct"]:
            if dialog("--yesno", "Disconnect this folder after shutdown? Files are kept.").returncode == 0:
                if existing != "none":
                    shortcuts(machine, plan, True)
                plan["remove"] = True
                atomic(config(machine), json.dumps(plan))
            return
        if plan.get("personal"):
            names = folders.labels(plan)
            lines = [f"{names[key]}   {value}" for key, value in plan["dirs"].items()]
            choice = dialog("--yesnocancel", "--yes-label", "Add folder", "--no-label", "Disconnect",
                            "Shared with Windows (" + machine + ")\n\n" + "\n".join(lines))
            if choice.returncode == 0:
                pick = dialog("--getexistingdirectory", str(home))
                if pick.returncode:
                    return
                raw = pick.stdout.rstrip("\n")
                extra = Path(raw)
                if not folders.eligible(extra, home, root) or any(
                        extra.is_relative_to(p) or Path(p).is_relative_to(extra) for p in plan["dirs"].values()):
                    dialog("--sorry", "Choose a separate, visible folder outside the shared drive.")
                    return
                if dialog("--yesno", f"Allow Windows ({machine}) to read, change and delete files in {extra}?").returncode:
                    return
                key = "Extra-" + os.urandom(5).hex()
                plan["dirs"][key] = str(extra)
                plan["folder_ids"].update(folder_ids({key: extra}))
                atomic(config(machine), json.dumps(plan))
            elif choice.returncode == 1 and dialog("--yesno", "Restore Windows folders and disconnect the drive? Files are kept.").returncode == 0:
                if existing == str(root):
                    folders.redirect(machine, plan, identity(machine), invoke, remove=True)
                plan["remove"] = True
                atomic(config(machine), json.dumps(plan))
            return
        choice = dialog("--yesnocancel", "--yes-label", "Use personal folders",
                        "--no-label", "Disconnect old links", "Replace the old folder links?")
        if choice.returncode == 1:
            if existing == str(root):
                shortcuts(machine, plan, True)
            plan["remove"] = True
            atomic(config(machine), json.dumps(plan))
            return
        if choice.returncode:
            return
    elif existing == "none":
        root = home / "Guesthouse" / "Shared" / identity(machine)
        if root.exists() or root.is_symlink():
            root = root.with_name(root.name + "-" + os.urandom(5).hex())
    else:
        dialog("--sorry", "Finish disconnecting this drive by shutting down Windows.")
        return

    dirs = known_dirs()
    for key in folders.OTHER:
        p = Path(subprocess.check_output(["xdg-user-dir", key], env=desktop_env(), text=True).rstrip("\n"))
        if p not in dirs.values() and folders.eligible(p, home, root):
            dirs[key] = p
    new = personal_plan(machine, dirs, root, plan)
    warning = (f"Windows ({machine}) can read, change and delete files in these folders. "
               "Local Windows files stay in their original locations.\n\n" + "\n".join(new["dirs"].values()))
    if existing == "none":
        warning += "\n\nShut down Windows and start it again to connect the drive."
    if dialog("--yesno", "--yes-label", "Share personal folders", warning).returncode:
        return
    if existing == "none" and not plan:
        for parent in (root.parent.parent, root.parent):
            if parent.is_symlink() or parent.resolve() != parent:
                raise ValueError("Unexpected shared folder location")
            parent.mkdir(mode=0o700, exist_ok=True)
        root.mkdir(mode=0o700)
    if any(dest.is_symlink() or (dest.exists() and (not dest.is_dir() or any(dest.iterdir())))
           for dest in (root / name for name in folders.mount_names(new))):
        dialog("--sorry", "A shared subfolder contains files. Keep them safe by moving them out before switching.")
        return
    atomic(config(machine), json.dumps(new))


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
        if plan["direct"] and plan.get("folder_ids") and folder_ids(plan["dirs"]) != plan["folder_ids"]:
            return
        if root.is_dir() and root.resolve() == root and root not in Path(desktop_env()["HOME"]).resolve().parents:
            if root == Path(desktop_env()["HOME"]).resolve():
                return
            cli("set", machine, "share", str(root))
            # The CLI reports read-only only after the share is connected.
            if show(machine).get("share-read-only") == "on":
                plan["restore_read_only"] = True
                atomic(config(machine), json.dumps(plan))
                cli("set", machine, "share-read-only", "off")


def send_file(machine, key, path, large=False, direct=False):
    if not valid_document(path, key):
        raise ValueError("Unexpected file")
    selected = path.stat()
    resolved = path.resolve(strict=True)
    share = show(machine).get("share", "none")
    plan = read_plan(machine)
    mapped = folders.shared_path(plan, resolved) if plan and share == plan["root"] else None
    run = key == "run"
    shared = share != "none" and resolved.is_relative_to(Path(share).resolve())
    if run and not direct:
        operation = "Use the shared file in" if mapped or shared else "Send a temporary copy to"
        prompt = (f"<b>Run this program in Windows ({html.escape(machine)})?</b><br>"
                  f"{html.escape(str(resolved))}<br><br>{operation} Windows. "
                  "The program can access your shared folders. Only run programs you trust.")
        if dialog("--yesno", prompt).returncode:
            return
    # A mounted media drive avoids passing network paths to viewers.
    # Editors need the writable share so Save still updates the original.
    mounted = large and (key == "photos" or selected.st_size > 0xffffffff)
    if mapped:
        data = dict(relative=mapped)
        if mounted:
            data["large"] = identity(machine)
    elif shared:
        relative = resolved.relative_to(Path(share).resolve())
        data = dict(relative=str(relative).replace("/", "\\"))
        if (mounted and plan and plan.get("personal")
                and not plan.get("remove") and share == plan["root"] and len(relative.parts) > 1
                and relative.parts[0] in folders.mount_names(plan) and (Path(share) / relative.parts[0]).is_mount()):
            data["large"] = identity(machine)
    else:
        prompt = "Send a temporary copy of {} to Windows ({})? Use Save As to keep changes."
        if not run and not direct and dialog("--yesno", prompt.format(path.name, machine)).returncode:
            return
        data = dict(local=str(resolved), name=path.name)
    if run:
        if "relative" in data and any(c in str(resolved) for c in ("\\", ":")):
            raise ValueError("Invalid Windows path")
        data["run"] = True
    current = path.stat()
    if (not valid_document(path, key) or path.resolve(strict=True) != resolved
            or not os.path.samestat(current, selected) or current.st_size != selected.st_size
            or current.st_mtime_ns != selected.st_mtime_ns or current.st_ctime_ns != selected.st_ctime_ns):
        raise ValueError("The selected file changed")
    data["app"] = key + ".exe"
    if "relative" in data and plan and share == plan["root"] and not plan.get("remove"):
        with folders.challenge(share) as (request, _):
            invoke(machine, "open", dict(data, request=request))
    else:
        invoke(machine, "open", data)


class Desktop:
    def __init__(self, machine, options):
        self.machine = machine
        self.options = options
        self.theme = Appearance(machine)
        self.menus = Menus(machine)
        from defaults import Defaults
        self.defaults = Defaults(machine, identity(machine), desktop_env(),
                                 pointer_file(machine).with_suffix(".defaults"), show, invoke)
        from visibility import Visibility
        self.visibility = Visibility(machine)
        from notices import Notices
        self.notices = Notices(machine)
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
        self.mounts = folders.Mounts(env=desktop_env())
        self.folder_version = None
        self.folder_check = 0
        self.drive_check = 0
        self.drive_pool = ThreadPoolExecutor(max_workers=1)
        self.drive_job = None
        self.gpu_job = None
        self.gpu_state = None
        self.gpu_after = 0
        self.drive_wanted = False
        self.places = pointer_file(machine).with_suffix(".places")
        self.place_changes = None
        self.places.unlink(missing_ok=True)
        self.icons_ready = False
        self.set_pointer()

    def folder_icons(self, windows):
        if not windows or not self.visibility.themed:
            if self.place_changes:
                self.place_changes.close()
                self.place_changes = None
                self.places.unlink(missing_ok=True)
            return
        if not self.place_changes:
            from places import IconChanges
            self.place_changes = IconChanges()
        if not self.place_changes.changed():
            return
        try:
            # A fresh Qt loader also invalidates pixmaps cached under the
            # same theme name. No desktop settings are read between events.
            subprocess.run([sys.executable, "-B", HERE / "places.py", self.places],
                           env=dict(desktop_env(), QT_QPA_PLATFORM="offscreen", QT_SCALE_FACTOR="1"),
                           stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                           stderr=subprocess.DEVNULL, timeout=3, check=True)
            self.icons_ready = True
        except (OSError, subprocess.SubprocessError):
            self.places.unlink(missing_ok=True)

    def update_bar(self):
        marker = pointer_file(self.machine).with_suffix(".floating")
        if self.options.get("floating_title") is True:
            windows = getattr(getattr(self, "visibility", None), "windows_buttons", False)
            atomic(marker, "windows\n" if windows else "1\n")
        else:
            marker.unlink(missing_ok=True)

    def set_pointer(self):
        path = pointer_file(self.machine)
        # Only a local preference. Coverage travels on the App Windows
        # connection, even when the machine has no shared folders.
        marker = path.with_suffix(".coverage")
        self.update_bar()
        if self.options.get("transparency") is True:
            atomic(marker, "1\n")
        else:
            marker.unlink(missing_ok=True)
        plain = path.with_suffix(".no-blur")
        if self.options.get("title_blur", True):
            plain.unlink(missing_ok=True)
        else:
            atomic(plain, "1\n")
        if self.options.get("linux_cursor", True):
            path.unlink(missing_ok=True)
        else:
            atomic(path, "guest\n")

    def changed(self, options):
        old, self.options = self.options, options
        resetting = reset_request(self.machine).is_file()
        if not resetting and self.active and old.get("plasma_visibility", False) != options.get("plasma_visibility", False):
            self.visibility.choose()
        if old.get("plasma_defaults") != options.get("plasma_defaults"):
            self.defaults.refresh = 0
        if self.high_performance(old) != self.high_performance(options):
            self.gpu_after = 0
        if old.get("large_files") != options.get("large_files"):
            self.drive_check = 0
        self.after = self.theme.after = 0
        self.set_pointer()
        if not resetting and old.get("folders") != options.get("folders") and self.active:
            if not self.dialog or self.dialog.poll() is not None:
                self.dialog = subprocess.Popen([sys.executable, "-B", __file__, "folders", self.machine])

    def restore_folders(self, request):
        # The GUI can request a reset while Windows is off. First restore
        # the signed-in account's Known Folders using its original journal.
        plan = read_plan(self.machine)
        if plan and not plan.get("remove"):
            if show(self.machine).get("share") == plan["root"]:
                if plan.get("personal"):
                    folders.redirect(self.machine, plan, identity(self.machine), invoke, remove=True)
                else:
                    shortcuts(self.machine, plan, True)
                plan["remove"] = True
                atomic(config(self.machine), json.dumps(plan, ensure_ascii=False))
            else:
                config(self.machine).unlink(missing_ok=True)
        self.mounts.close()
        self.linked = False
        self.folder_check = self.drive_check = 0
        from visibility import preferences
        self.visibility.close()
        preferences(self.machine).unlink(missing_ok=True)
        self.visibility.load_style()
        self.update_bar()
        self.folder_icons(False)
        request.unlink(missing_ok=True)

    @staticmethod
    def high_performance(options):
        return options.get("transparency") is True

    def sync_gpu(self, wanted, previous):
        if not wanted:
            invoke(self.machine, "gpu", {"enable": False})
            return False, frozenset()
        # Only a cheap layout read on steady-state checks. PowerShell runs
        # on sign-in, or when a new program appears outside the catalogue.
        cells = json.loads(cli("windows", self.machine, "--json"))["cells"]
        apps = frozenset((c["pid"], c["exe"]) for c in cells if not c["popup"])
        first = not previous or not previous[0]
        if first or not apps.issubset(previous[1]):
            invoke(self.machine, "gpu", {"enable": True, "catalogue": first})
        return True, apps

    def gpu_tick(self, now, status):
        if self.gpu_job:
            if not self.gpu_job.done():
                return
            try:
                self.gpu_state = self.gpu_job.result()
            except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
                status("warn", "Could not synchronize graphics preferences. Will retry.")
                self.gpu_after = now + 60
                self.gpu_state = None
            self.gpu_job = None
        choice = self.high_performance(self.options)
        if self.gpu_state and choice != self.gpu_state[0]:
            self.gpu_after = 0
        if now >= self.gpu_after and (choice or self.gpu_state is None or self.gpu_state[0]):
            self.gpu_after = now + 45
            self.gpu_job = self.drive_pool.submit(self.sync_gpu, choice, self.gpu_state)

    def tick(self, signed, status, windows=True):
        now = time.monotonic()
        self.folder_icons(signed and windows)
        self.notices.tick(signed and windows, self.options, now)
        self.defaults.tick(signed and windows, self.options.get("plasma_defaults") is True, now, status,
                           self.menus.keys if self.options.get("open_with") is True else ())
        if not signed or now < self.after:
            return
        self.active = windows
        request = reset_request(self.machine)
        if windows and request.is_file():
            try:
                self.restore_folders(request)
            except (OSError, ValueError, subprocess.SubprocessError):
                self.after = now + 15
                status("warn", "Could not restore the Windows folders. Retrying after sign-in.")
                return
        try:
            old_buttons = self.visibility.windows_buttons
            self.visibility.tick(windows and self.options.get("plasma_tray") is True, now,
                                 windows and self.options.get("classify_apps", True) is True)
            if old_buttons != self.visibility.windows_buttons:
                self.update_bar()
        except (OSError, ValueError, subprocess.SubprocessError):
            status("warn", "Could not update Plasma visibility preferences.")
        if windows and not self.icons_ready:
            self.icons_ready = True
            try:
                subprocess.run([sys.executable, "-B", HERE / "icons.py", pointer_file(self.machine).with_suffix(".drag")],
                               env=dict(desktop_env(), QT_QPA_PLATFORM="offscreen"), stdin=subprocess.DEVNULL,
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=3)
            except (OSError, subprocess.SubprocessError):
                pass  # A built-in icon is available without Qt.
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
        self.gpu_tick(now, status)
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
            desired = (self.options.get("open_with") is True, self.options.get("run_exe") is True)
            if desired != (self.enabled or (False, False)):
                self.menus.apply(*desired)
                self.enabled = desired if any(desired) else None
            self.menus.tick(self.options.get("large_files") is True, self.options.get("direct_open") is True)
            if now >= self.folder_check:
                self.folder_check = now + 2
                path = config(self.machine)
                xdg = desktop_path("CONFIG") / "user-dirs.dirs"
                dirs_version = xdg.stat().st_mtime_ns if xdg.is_file() and path.is_file() else None
                version = (path.stat().st_mtime_ns, dirs_version) if path.is_file() else None
                if (not self.linked or version != self.folder_version
                        or any(not dest.is_mount() for dest in self.mounts.running)):
                    plan = read_plan(self.machine)
                    if plan and not plan["remove"] and show(self.machine).get("share") == plan["root"]:
                        if plan.get("personal"):
                            follow_renames(self.machine, plan)
                            if not plan.get("localized"):
                                plan.update(localized=True, legacy_roles=list(plan["dirs"]))
                                atomic(path, json.dumps(plan, ensure_ascii=False))
                            version = (path.stat().st_mtime_ns, dirs_version)
                            self.mounts.attach(plan, Path(desktop_env()["HOME"]).resolve())
                            folders.redirect(self.machine, plan, identity(self.machine), invoke)
                            linux_links(self.machine, plan, True)
                            status("ok", "Personal folders are connected to Windows.")
                        else:
                            shortcuts(self.machine, plan, False)
                    else:
                        self.mounts.close()
                    self.folder_version = version
                    self.linked = True
                    self.drive_check = 0
            self.update_drive(now, status)
            if self.dialog and self.dialog.poll() is not None:
                failed = self.dialog.returncode
                self.dialog = None
                if failed:
                    status("warn", "Could not update folder links. Check KDialog and the shared drive.")
        except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError):
            self.after = now + 8
            status("warn", "Desktop integration could not reach a requested feature. Retrying.")

    def update_drive(self, now, status):
        if self.drive_job:
            if not self.drive_job.done():
                return
            task, self.drive_job = self.drive_job, None
            try:
                letter = task.result()
                self.drive_wanted = bool(letter)
                if letter:
                    status("ok", f"Read-only Linux folders are available on {letter}")
            except (OSError, ValueError, subprocess.SubprocessError):
                status("warn", "Check shared folders, WinFsp and rclone for the read-only Linux folders drive.")
        active = self.options.get("large_files") is True
        if now < self.drive_check or not (active or self.drive_wanted):
            return
        self.drive_check = now + 60
        plan = read_plan(self.machine) if active else None
        if not (plan and plan.get("personal") and not plan.get("remove")
                and show(self.machine).get("share") == plan["root"]):
            plan = None
        if not plan and not self.drive_wanted:
            if active:
                status("warn", "Share personal folders before enabling the read-only Linux folders drive.")
            return
        self.drive_wanted = True
        self.drive_job = self.drive_pool.submit(folders.large_drive, self.machine, plan,
                                               identity(self.machine), invoke)

    def close(self, reason):
        self.folder_icons(False)
        pointer_file(self.machine).with_suffix(".floating").unlink(missing_ok=True)
        self.gpu_after = 0
        self.gpu_state = None
        self.notices.close()
        self.visibility.close()
        if reason == "disabled":
            try:
                self.visibility.restore_categories()
            except (OSError, ValueError):
                print("Could not restore launcher categories.", file=sys.stderr)
        try:
            self.defaults.stop()
            if self.active and reason in ("disabled", "stopping"):
                self.defaults.unregister()
        except (OSError, ValueError, subprocess.SubprocessError):
            print("Could not remove Plasma app choices in Windows.", file=sys.stderr)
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
        try:
            self.menus.apply(False)
        except (OSError, ValueError, subprocess.SubprocessError):
            print("Could not refresh the desktop menu.", file=sys.stderr)
        if self.drive_wanted and reason in ("disabled", "stopping"):
            try:
                self.drive_pool.submit(folders.large_drive, self.machine, None,
                                       identity(self.machine), invoke).result(timeout=10)
            except (OSError, ValueError, subprocess.SubprocessError):
                print("Could not release the read-only Windows drive.", file=sys.stderr)
        self.drive_wanted = False
        self.drive_check = 0
        if reason == "disabled" and self.mounts.running:
            try:
                plan = read_plan(self.machine)
                if plan and plan.get("personal"):
                    folders.redirect(self.machine, plan, identity(self.machine), invoke, remove=True)
            except (OSError, ValueError, subprocess.SubprocessError):
                print("Could not restore Windows folders before disconnecting.", file=sys.stderr)
        self.mounts.close()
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
        elif command == "browse":
            request(machine, "choose", args[0], browse=True, fallback=False)
        elif command == "prefer":
            if len(args) != 2 or not re.fullmatch("[a-f0-9]{20}", args[0]) or args[1][1:] not in SHARED_TYPES:
                raise ValueError
            invoke(machine, "prefer", dict(token=identity(machine), tag=args[0], ext=args[1]))
        elif command == "launch" and len(args) == 1:
            launch_app(machine, args[0])
        elif command == "send":
            send_file(machine, args[0], Path(args[1]), "large" in args[2:], "direct" in args[2:])
        elif command == "folders":
            configure(machine)
        elif command == "apply":
            apply_after_stop(machine)
    except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError):
        if command != "apply":
            dialog("--error", "The operation failed. Check the session and Plasma plugin.")
        raise SystemExit(1)
