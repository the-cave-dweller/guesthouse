#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Validate the plugin-only release before it receives a public download URL."""
import hashlib
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[2]
DOWNLOAD = "https://github.com/the-cave-dweller/guesthouse-plugins/releases/latest/download/"


def require(ok, reason):
    if not ok:
        raise SystemExit(reason)


def verify(path, target):
    legacy = path.stem.endswith("-legacy")
    plugin = path.stem.removesuffix("-legacy")
    with zipfile.ZipFile(path) as archive:
        require(archive.testzip() is None, f"Corrupt ZIP {path}")
        names = archive.namelist()
        require(len(names) == len(set(names)), f"Duplicate path in {path}")
        for name in names:
            require(name.startswith(plugin + "/") and ".." not in name.split("/"),
                    f"Unexpected entry in {path} at {name}")
        manifest = tomllib.loads(archive.read(plugin + "/plugin.toml").decode())
        require(manifest["api"] == 1 and manifest["id"] == plugin, f"Wrong identity in {path}")
        require(archive.read(plugin + "/LICENSE").strip(), f"Empty license in {path}")
        if legacy:
            require(target == "macos" and plugin in {"display-resolution", "mac-cores", "macos-plasma"},
                    f"Unknown preview package in {path}")
            require(manifest.get("macos") == 1 and "target" not in manifest
                    and "targets" not in manifest, f"Wrong preview host in {path}")
            if plugin != "mac-cores":
                require("run" not in manifest and manifest["capabilities"] == [] and manifest["setting"],
                        f"Expected a settings-only preview in {path}")
                return
            require("schedule-vcpus" in manifest["capabilities"], f"Missing priority control in {path}")
        else:
            require(manifest["targets"] == [target], f"Wrong guest in {path}")
        if plugin == "app-fit-v1":
            for helper in ("personal", "personal4"):
                program = archive.getinfo(f"{plugin}/components/{helper}/bin/{helper}")
                require((program.external_attr >> 16) & 0o100, f"Missing executable {helper}")
            component = plugin + "/components/personal4/"
            for item in ("lib/libfuse3.so.4", "lib/libfuse3.so.4.LICENSE", "libfuse-3.18.3-source.tar.gz"):
                require(archive.getinfo(component + item).file_size, f"Missing fallback file {item}")
        host = archive.getinfo(plugin + "/" + manifest["run"])
        require((host.external_attr >> 16) & 0o100, f"Missing execute bit in {path}")


def main(windows, macos, output):
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    links = re.findall(re.escape(DOWNLOAD) + r"([a-z0-9-]+\.zip)\)", (ROOT / "README.md").read_text())
    packages = {}
    for folder, target in ((windows, "windows"), (macos, "macos")):
        require((folder / "COMMIT").read_text().strip() == revision, "Mixed source revisions")
        subprocess.run(["sha256sum", "--strict", "-c", "SHA256SUMS"], cwd=folder, check=True)
        for path in folder.glob("*.zip"):
            require(path.name not in packages, f"Duplicate download {path.name}")
            verify(path, target)
            packages[path.name] = path
    require(packages and set(links) == set(packages),
            f"README and ZIPs differ: {sorted(set(links) ^ set(packages))}")
    output.mkdir(parents=True)
    (output / "COMMIT").write_text(revision + "\n")
    with (output / "SHA256SUMS").open("x") as sums:
        for name, path in sorted(packages.items()):
            dest = shutil.copyfile(path, output / name)
            with dest.open("rb") as stream:
                print(hashlib.file_digest(stream, "sha256").hexdigest(), name, sep="  ", file=sums)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
