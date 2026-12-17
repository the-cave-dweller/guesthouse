"""Dolphin handlers, launcher entries and local document requests."""
import json
import os
from pathlib import Path
import re
import socket
import struct
import subprocess

from file_types import MEDIA, TYPES as SHARED_TYPES
from plasma_host import APP, HERE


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
