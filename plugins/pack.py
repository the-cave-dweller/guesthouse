#!/usr/bin/env python3
"""Create a standard ZIP from a ready-to-install folder. Requires Python 3.11+."""
import argparse
import hashlib
from pathlib import Path
import re
import tomllib
import zipfile


def valid_id(name):
    return re.fullmatch("[a-z][a-z0-9-]{1,39}", name) and not name.endswith("-")


def pack(src, destination, components=(), windows_components=()):
    """Map ready-built files into private directories without modifying the source trees."""
    if src.is_symlink() or not src.is_dir():
        raise ValueError("Choose an unpacked plugin folder.")
    files = {}
    total = 0
    output = destination.resolve()

    def include(root, prefix):
        nonlocal total
        if root.is_symlink() or not (root.is_file() or root.is_dir()):
            raise ValueError(f"Expected a regular file or directory: {root}")
        if output.is_relative_to(root.resolve()):
            raise ValueError("Choose an output path outside the plugin and its components.")
        count = len(files)
        single = root.is_file()
        for item in [root] if single else root.rglob("*"):
            rel = prefix / (item.name if single else item.relative_to(root))
            if item.is_symlink() or not (item.is_file() or item.is_dir()):
                raise ValueError(f"Remove links and special files: {rel}")
            if any(s.startswith(".") or s == "__pycache__" or s.endswith((" ", "."))
                   or any(c in ":\\" or not c.isprintable() for c in s) for s in rel.parts):
                raise ValueError(f"Remove unsafe, hidden or temporary files: {rel}")
            if len(rel.parts) > 16 or len((src.name + "/" + rel.as_posix()).encode()) > 1024:
                raise ValueError(f"Path exceeds the ZIP reader's limits: {rel}")
            if item.is_file():
                if rel in files or (rel.name == "plugin.toml" and rel.parent != Path(".")):
                    raise ValueError(f"Duplicate entry or nested plugin: {rel}")
                total += item.stat().st_size
                files[rel] = item
                if len(files) > 4096 or total > 512 * 1024 ** 2:
                    raise ValueError("The plugin exceeds 4096 files or 512 MiB.")
        if len(files) == count:
            raise ValueError(f"No files found in {root}.")

    include(src, Path("."))
    payload = Path("guest/windows")
    for base, specs in [(Path("components"), components), (payload / "components", windows_components)]:
        used = set()
        for spec in specs:
            name, _, location = spec.partition("=")
            if not valid_id(name) or not location:
                raise ValueError("Each component needs NAME=PATH using a plugin-style name.")
            if name in used or (src / base / name).exists() or base in files:
                raise ValueError(f"Component already supplied: {base / name}")
            used.add(name)
            include(Path(location), base / name)

    manifest = tomllib.loads((src / "plugin.toml").read_text(encoding="utf-8"))
    ident = manifest["id"]
    if not valid_id(ident) or src.name != ident or manifest["api"] != 1:
        raise ValueError("The folder must match the plugin ID and use API 1.")
    if manifest.get("run", "external") != "external" and Path(manifest["run"]) not in files:
        raise ValueError("The program named by run is missing.")
    hashes = manifest.get("guest", {}).get("windows", {}).get("sha256", {})
    actual = {}
    for rel, item in files.items():
        if rel.is_relative_to(payload):
            with item.open("rb") as stream:
                actual[rel.relative_to(payload).as_posix()] = hashlib.file_digest(stream, "sha256").hexdigest()
    if actual != hashes:
        raise ValueError("Check the Windows file list and hashes in guest.windows.sha256.")
    with destination.open("xb") as stream:
        try:
            with zipfile.ZipFile(stream, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
                for rel, item in sorted(files.items()):
                    archive.write(item, (Path(ident) / rel).as_posix())
        except Exception:
            destination.unlink(missing_ok=True)
            raise


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("output", nargs="?", type=Path)
    parser.add_argument("--component", action="append", metavar="NAME=PATH", default=[],
                        help="Include a private Linux helper, library or directory. Repeat for each component.")
    parser.add_argument("--windows-component", action="append", metavar="NAME=PATH", default=[],
                        help="Include a declared Windows dependency under guest/windows/components/NAME/.")
    args = parser.parse_args()
    output = args.output or Path(args.folder.name + ".zip")
    try:
        pack(args.folder, output, args.component, args.windows_component)
    except (KeyError, TypeError, ValueError, OSError) as error:
        parser.error(str(error))
    print(output)
