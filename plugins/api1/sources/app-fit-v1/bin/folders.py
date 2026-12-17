"""Live, per-machine views of user-selected directories in the existing drive."""
from contextlib import contextmanager
from pathlib import Path
import os
import re
import secrets
import shutil
import subprocess
import time
import unicodedata
import uuid

ROLES = ("DESKTOP", "DOCUMENTS", "DOWNLOAD", "PICTURES", "VIDEOS", "MUSIC")
OTHER = ("PUBLICSHARE", "TEMPLATES")


# A dropped Known Folder shortcut can point right back into the folder
# where Explorer created it, including after localization of that folder.
KNOWN = {
    "DESKTOP": "B4BFCC3A-DB2C-424C-B029-7FE99A87C641",
    "DOCUMENTS": "FDD39AD0-238F-46AF-ADB4-6C85480369C7",
    "DOWNLOAD": "374DE290-123F-4565-9164-39C4925E467B",
    "PICTURES": "33E28130-4E1E-4676-835A-98395C3BC3BB",
    "VIDEOS": "18989B1D-99B5-455B-841C-AB7C74E4DDFC",
    "MUSIC": "4BD8D571-6D19-48D3-BE97-422220080E43",
}


def shortcut_targets(key, label):
    if key not in KNOWN:
        return []
    return [uuid.UUID(KNOWN[key]).bytes_le.hex(),
            *((":\\" + name + "\0").encode("utf-16le").hex() for name in (key, label))]


def eligible(path, home, root):
    # Never turn the whole home, a private profile, or the share itself
    # into a recursive mount. Extra volumes may live outside HOME.
    return (path.is_absolute() and path.is_dir() and path.resolve() == path
            and not home.is_relative_to(path) and not root.is_relative_to(path)
            and not path.is_relative_to(root)
            and not any(p.startswith(".") for p in path.parts)
            and not re.search(r"[\x00-\x1f]", str(path)))


def target_for(root, key):
    if key not in ROLES + OTHER and not re.fullmatch(r"Extra-[a-f0-9]{10}", key):
        raise ValueError("Unexpected folder role")
    return root / key


def match_name(value):
    # Apply Windows-style name matching only to the share component.
    # Everything below it still belongs to the case-sensitive host mount.
    return unicodedata.normalize("NFC", value).casefold()


def labels(plan):
    """Use Plasma's directory names for the shell, keeping role IDs for pairing."""
    names = {key: target_for(Path(), key).name for key in plan["dirs"]}
    if not plan.get("localized"):
        return names
    # Reserve even the old spellings. A label may never take over a shortcut
    # belonging to a different role. The share is case sensitive, Explorer isn't.
    reserved = {key.casefold(): key for key in ROLES + OTHER}
    for key in ROLES + OTHER:
        if key not in names:
            continue
        name = unicodedata.normalize("NFC", Path(plan["dirs"][key]).name)
        folded = match_name(name)
        if (not name or len(name) > 64 or name.endswith(" ")
                or not name[0].isalnum()
                or any(ord(c) > 0xffff or not (c.isalpha() or c.isdecimal()
                       or unicodedata.category(c).startswith("M") or c in " _-") for c in name)
                or re.fullmatch(r"con|aux|nul|prn|(?:com|lpt)[0-9]", folded)
                or (folded in reserved and (reserved[folded] != key or plan.get("legacy_roles")))
                or folded.startswith("extra-")):
            continue
        names[key] = name
        reserved[folded] = key
    return names


def mount_names(plan):
    # Keep old absolute paths usable on upgraded profiles only.
    paths = {name: key for key, name in labels(plan).items()}
    for key in plan.get("legacy_roles", []):
        if key in plan["dirs"]:
            paths[key] = key
    return paths


def shared_path(plan, path):
    if not plan or plan.get("remove") or not plan.get("personal"):
        return None
    names = labels(plan)
    for key, source in plan["dirs"].items():
        if path.is_relative_to(source):
            relative = path.relative_to(source)
            dest = Path(plan["root"]) / names[key]
            if dest.is_mount() and (dest / relative).is_file():
                return str(Path(names[key]) / relative).replace("/", "\\")
    return None


@contextmanager
def challenge(root):
    """Bind the selected disk to this request, even after a drive letter changes."""
    request = secrets.token_hex(16)
    note = Path(root) / ("GH-" + request + ".txt")
    fd = os.open(note, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    try:
        with os.fdopen(fd, "w") as stream:
            stream.write(request)
        yield request, note
    finally:
        note.unlink(missing_ok=True)


def redirect(machine, plan, token, invoke, remove=False):
    with challenge(plan["root"]) as (request, note):
        keys = [k for k in ROLES if k in plan["dirs"]]
        names = labels(plan)
        invoke(machine, "personal", dict(token=token, machine=machine, keys=keys,
                                         names={k: names[k] for k in keys},
                                         request=request, remove=remove))
        for _ in range(100):
            time.sleep(.15)
            try:
                fd = os.open(note, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
                with os.fdopen(fd, "rb") as f:
                    reply = f.read(513).decode("ascii")
            except FileNotFoundError:
                continue
            if reply and reply != request:
                entries = set(reply.split(","))
                if all(key + ("=local" if remove else "=shared") in entries for key in keys):
                    return
                if len(entries) >= len(ROLES):
                    break
        raise ValueError("Windows could not verify every requested Known Folder")


class FolderSupportError(OSError):
    pass


def personal_command(components):
    """Prefer a working host library. Use the private copy only for this process."""
    new = components / "personal4/bin/personal4"
    old = components / "personal/bin/personal"
    private = components / "personal4/lib"
    commands = [[new], [old]]
    if (private / "libfuse3.so.4").is_file():
        commands.append(["/lib64/ld-linux-x86-64.so.2", "--library-path", private, new])
    for command in commands:
        try:
            probe = subprocess.run([*command, "--probe-fuse"], timeout=3,
                                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            if probe.returncode == 0:
                return command
        except (OSError, subprocess.TimeoutExpired):
            continue
    raise FolderSupportError("Personal folders need a working FUSE 3 library on Linux. "
                             "Check the plugin files or install your distribution’s FUSE 3 package.")


class Mounts:
    """Keep each mount tied to this plugin process, including abnormal exit."""
    def __init__(self, executable=None, env=None):
        self.env = env
        self.command = [executable] if executable else None
        self.running = {}
        self.identities = {}

    def stop(self, dest):
        self.identities.pop(dest, None)
        unit = self.running.pop(dest, None)
        if unit is None:
            return
        if isinstance(unit, subprocess.Popen):
            if unit.poll() is None:
                unit.terminate()
                unit.wait(timeout=5)
        else:
            subprocess.run(["systemctl", "--user", "stop", unit], timeout=8, env=self.env,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def close(self):
        for dest in list(self.running):
            self.stop(dest)

    def start(self, path, dest, expected, targets=()):
        st = path.stat()
        if [st.st_dev, st.st_ino] != expected:
            raise ValueError("Selected folder changed")
        if self.identities.get(dest) == tuple(expected) and dest in self.running and dest.is_mount():
            return
        self.stop(dest)
        dest.mkdir(mode=0o700, exist_ok=True)
        if dest.is_symlink() or dest.is_mount() or any(dest.iterdir()):
            raise ValueError("The mount point must be empty")
        if self.command is None:
            if not shutil.which("fusermount3") or not os.access("/dev/fuse", os.R_OK | os.W_OK):
                raise FolderSupportError("Personal folders need fusermount3 and access to /dev/fuse on Linux. "
                                         "Check the FUSE 3 package and device permissions.")
            self.command = personal_command(Path(__file__).resolve().parents[1] / "components")
        args = [*self.command, path, dest, str(st.st_dev), str(st.st_ino), str(os.getpid()), *targets]
        if shutil.which("systemd-run") and Path("/run/systemd/system").is_dir():
            unit = "guesthouse-personal-" + secrets.token_hex(12)
            subprocess.run(["systemd-run", "--user", "--quiet", "--collect", "--unit=" + unit,
                            "--", *args], check=True, timeout=6, env=self.env)
            self.running[dest] = unit
        else:
            self.running[dest] = subprocess.Popen(args, stdin=subprocess.DEVNULL,
                                                  stdout=subprocess.DEVNULL, close_fds=True)
        for _ in range(60):
            if dest.is_mount():
                self.identities[dest] = tuple(expected)
                return
            time.sleep(.05)
        self.stop(dest)
        raise OSError("Could not attach a personal folder")

    def attach(self, plan, home):
        root = Path(plan["root"])
        if not root.is_dir() or root.resolve() != root or root.stat().st_uid != os.getuid():
            raise ValueError("The shared folder changed")
        wanted = {}
        names = labels(plan)
        for name, key in mount_names(plan).items():
            path = Path(plan["dirs"][key])
            if not eligible(path, home, root):
                raise ValueError("Invalid personal folder")
            wanted[root / name] = (path, plan["folder_ids"][key], shortcut_targets(key, names[key]))
        for stale in set(self.running) - set(wanted):
            self.stop(stale)
        before = set(self.running)
        try:
            for dest, (source, expected, targets) in wanted.items():
                self.start(source, dest, expected, targets)
        except (OSError, ValueError, subprocess.SubprocessError):
            for dest in set(self.running) - before:
                self.stop(dest)
            raise


def large_drive(machine, plan, token, invoke):
    """Return the Windows letter after the session proves it saw this share."""
    if not plan:
        invoke(machine, "large", dict(token=token, remove=True))
        return None
    root = Path(plan["root"])
    roles = sorted(mount_names(plan))
    if (not plan.get("personal") or plan.get("remove") or not roles or len(plan["dirs"]) > 64
            or not all((root / role).is_mount() for role in roles)):
        raise ValueError("Shared folders unavailable")
    with challenge(root) as (request, note):
        invoke(machine, "large", dict(request=request, token=token, roles=roles, remove=False))
        for _ in range(64):
            time.sleep(.125)
            try:
                fd = os.open(note, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
                with os.fdopen(fd, "rb") as stream:
                    reply = stream.read(33)
            except FileNotFoundError:
                continue
            if re.fullmatch(rb"ready [D-Z]:", reply):
                return reply[6:].decode("ascii")
        raise ValueError("Windows could not mount the read-only drive")
