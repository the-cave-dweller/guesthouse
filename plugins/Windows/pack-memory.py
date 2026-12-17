#!/usr/bin/env python3
"""Build the experimental PC Workspace variant with its own explicit permission."""
import argparse
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def build(output):
    root = Path(__file__).resolve().parent
    with tempfile.TemporaryDirectory() as temp:
        folder = Path(temp) / "shared-cpu"
        shutil.copytree(root / folder.name, folder, symlinks=True)
        manifest = folder / "plugin.toml"
        source = manifest.read_text(encoding="utf-8")
        for old, new in [
            ('version = "0.2.9"', 'version = "0.3.14"'),
            ('capabilities = ["events", "move-vcpus"]',
             'capabilities = ["events", "move-vcpus", "adjust-memory"]'),
        ]:
            if source.count(old) != 1:
                raise ValueError("Check the base version and permissions before packaging.")
            source = source.replace(old, new)
        # Keep the package ID so the user can replace the standard build
        # without duplicating CPU controllers or losing game and alias choices.
        manifest.write_text(source + """
[[setting]]
key = "dynamic_memory"
kind = "toggle"
label = "Dynamic RAM Handler (cold start)"
default = false

[[setting]]
key = "memory_ceiling"
kind = "choice"
label = "Dynamic RAM ceiling at next start"
choices = ["Automatic", "32 GiB", "48 GiB", "Host budget"]
default = "Automatic"

[[setting]]
key = "startup_memory"
kind = "choice"
label = "Windows startup RAM (incremental growth)"
choices = ["Automatic", "8 GiB", "16 GiB", "Full ceiling"]
default = "Automatic"

[[setting]]
key = "prepare_ram"
kind = "button"
label = "Prepare up to 8 GiB more for launch"
default = false
""", encoding="utf-8")
        subprocess.run([sys.executable, "-B", root.parent / "pack.py", folder, output], check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    build(parser.parse_args().output)
