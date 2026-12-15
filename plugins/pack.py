#!/usr/bin/env python3
"""Create a standard ZIP from a ready-to-install folder. Requires Python 3.11+."""
import argparse
import hashlib
from pathlib import Path
import re
import tomllib
import zipfile


def pack(src, destination):
    if src.is_symlink() or not src.is_dir():
        raise ValueError("Choose an unpacked plugin folder.")
    files = []
    total = 0
    for item in sorted(src.rglob("*")):
        rel = item.relative_to(src)
        if item.is_symlink() or not (item.is_file() or item.is_dir()):
            raise ValueError(f"Remove links and special files: {rel}")
        if any(s.startswith(".") or s == "__pycache__" for s in rel.parts):
            raise ValueError(f"Use a clean folder without hidden or temporary files: {rel}")
        if item.is_file():
            total += item.stat().st_size
            files.append(item)
        if len(files) > 4096 or total > 512 * 1024 ** 2:
            raise ValueError("The plugin exceeds 4096 files or 512 MiB.")
    manifest = tomllib.loads((src / "plugin.toml").read_text(encoding="utf-8"))
    ident = manifest["id"]
    if not re.fullmatch("[a-z][a-z0-9-]{1,39}", ident) or src.name != ident or manifest["api"] != 1:
        raise ValueError("The folder must match the plugin ID and use API 1.")
    if manifest.get("run", "external") != "external" and src / manifest["run"] not in files:
        raise ValueError("The program named by run is missing.")
    hashes = manifest.get("guest", {}).get("windows", {}).get("sha256", {})
    payload = src / "guest/windows"
    actual = {}
    for item in files:
        if item.is_relative_to(payload):
            with item.open("rb") as stream:
                actual[item.relative_to(payload).as_posix()] = hashlib.file_digest(stream, "sha256").hexdigest()
    if actual != hashes:
        raise ValueError("Check the Windows file list and hashes in guest.windows.sha256.")
    if destination.resolve().is_relative_to(src.resolve()):
        raise ValueError("Choose an output path outside the plugin.")
    with destination.open("xb") as stream:
        try:
            with zipfile.ZipFile(stream, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
                for item in files:
                    archive.write(item, item.relative_to(src.parent))
        except Exception:
            destination.unlink(missing_ok=True)
            raise


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("output", nargs="?", type=Path)
    args = parser.parse_args()
    output = args.output or Path(args.folder.name + ".zip")
    try:
        pack(args.folder, output)
    except (KeyError, TypeError, ValueError, OSError) as error:
        parser.error(str(error))
    print(output)
