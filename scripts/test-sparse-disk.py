#!/usr/bin/env python3
"""Exercise Linux Guesthouse's discard path on a new, disposable qcow2 image.

Supply a directory on the filesystem to check. This script takes no machine
name or disk path and never connects to a running VM. Requires qemu-img and
a QEMU system binary with the qemu-io monitor command.
"""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

MIB = 1 << 20
CAPACITY = 256 * MIB
CHUNK = 64 * MIB


def run(folder, *command, stdin=None):
    result = subprocess.run(command, cwd=folder, input=stdin, text=True,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=90)
    if result.returncode:
        raise RuntimeError(f"{command[0]} failed\n{result.stdout}")
    return result.stdout


def exercise(folder, qemu, operation, retain=False):
    # Match the system disk in linux/app-core/src/vm_args/disk_node.rs.
    # A fresh QEMU process exits before any offline snapshot or image check.
    node = {
        "driver": "qcow2", "node-name": "hd0", "discard": "unmap", "backing": None,
        "file": {"driver": "file", "filename": "test.qcow2",
                 "discard": "ignore" if retain else "unmap"},
        "cache": {"direct": False, "no-flush": False},
    }
    commands = [
        {"execute": "qmp_capabilities"},
        {"execute": "human-monitor-command",
         "arguments": {"command-line": f'qemu-io hd0 "{operation}"'}},
        {"execute": "quit"},
    ]
    reply = run(folder, qemu, "-nodefaults", "-display", "none", "-machine", "none",
                "-S", "-blockdev", json.dumps(node), "-qmp", "stdio",
                stdin="".join(json.dumps(c) + "\n" for c in commands))
    responses = [json.loads(line) for line in reply.splitlines() if line.startswith("{")]
    if any("error" in r or r.get("return") not in (None, "", {}) for r in responses) or sum(
            "return" in r for r in responses) != len(commands):
        raise RuntimeError(f"QEMU could not complete {operation}\n{reply}")


def compare(folder, expected):
    # Compare every logical byte, including both ends of the discarded range.
    run(folder, "qemu-img", "check", "-q", "-f", "qcow2", "test.qcow2")
    run(folder, "qemu-img", "compare", "-q", "-f", "raw", "-F", "qcow2", expected, "test.qcow2")
    info = json.loads(run(folder, "qemu-img", "info", "--output=json", "test.qcow2"))
    if info["virtual-size"] != CAPACITY:
        raise RuntimeError("The virtual capacity changed")
    return (folder / "test.qcow2").stat().st_blocks * 512


def snapshot(folder, action, name):
    run(folder, "qemu-img", "snapshot", action, name, "test.qcow2")


def check(folder, qemu, retain):
    # Random payloads keep transparent filesystem compression from making
    # large test writes look like a few KiB. Both outside guard blocks survive.
    with (folder / "base.raw").open("xb") as base:
        base.truncate(CAPACITY)
        for offset in (31, 160):
            base.seek(offset * MIB)
            base.write(os.urandom(MIB))
    run(folder, "qemu-img", "convert", "-f", "raw", "-O", "qcow2", "base.raw", "test.qcow2")
    compare(folder, "base.raw")
    snapshot(folder, "-c", "base")
    for name, offset, reference in (("saved", 32, "base"), ("active", 96, "saved")):
        with (folder / "chunk").open("wb") as payload:
            for _ in range(CHUNK // MIB):
                payload.write(os.urandom(MIB))
        raw = name + ".raw"
        with (folder / (reference + ".raw")).open("rb") as src, (folder / raw).open("xb") as dst:
            shutil.copyfileobj(src, dst)
            dst.seek(offset * MIB)
            with (folder / "chunk").open("rb") as payload:
                shutil.copyfileobj(payload, dst)
        exercise(folder, qemu, f"write -s chunk {offset}M 64M")
        before = compare(folder, raw)
        if name == "saved":
            snapshot(folder, "-c", "saved")

    # One request spans a chunk pinned by a snapshot and a private chunk.
    # Never delete a snapshot to force a particular allocation result.
    exercise(folder, qemu, "discard 32M 128M", retain)
    after = compare(folder, "base.raw")
    for name in ("saved", "base"):
        snapshot(folder, "-a", name)
        compare(folder, name + ".raw")
    print("Verified active data, both restored snapshots and unchanged 256 MiB capacity.")
    print(f"Image allocation before and after discard: {before / MIB:.2f} and {after / MIB:.2f} MiB.")
    if after >= before:
        print("No reduction observed. This filesystem may retain the image blocks.")
    else:
        print(f"Image allocation fell by {(before - after) / MIB:.2f} MiB. Shared extents may still occupy storage.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="existing writable directory for temporary files")
    parser.add_argument("--qemu", default="qemu-system-x86_64", help="path to a trusted QEMU executable")
    parser.add_argument("--retain-blocks", action="store_true",
                        help="let qcow2 discard data but simulate a host that retains its blocks")
    args = parser.parse_args()
    qemu = shutil.which(args.qemu)
    if not qemu or not shutil.which("qemu-img"):
        parser.error("Install qemu-img and specify the QEMU executable with --qemu.")
    if not args.directory.is_dir() or shutil.disk_usage(args.directory).free < 1536 * MIB:
        parser.error("Select a directory with at least 1.5 GiB free.")
    with tempfile.TemporaryDirectory(dir=args.directory, prefix="guesthouse-discard-") as temp:
        check(Path(temp), os.path.abspath(qemu), args.retain_blocks)


if __name__ == "__main__":
    main()
