# SPDX-License-Identifier: GPL-2.0-or-later
"""Read only the fields offered by Guesthouse's Linux CLI."""
import subprocess

FIELDS = {"id", "cores", "ram", "screen", "refresh", "display-driver", "sound",
          "app-windows", "share", "share-read-only"}


def rows(raw, permitted):
    seen = {}
    for line in raw.decode("utf-8").splitlines():
        fields = line.split(None, 1)
        if fields and fields[0] in permitted:
            if len(fields) != 2 or fields[0] in seen:
                raise ValueError("Ambiguous Guesthouse output")
            seen[fields[0]] = fields[1]
    return seen


def read(vm, machine, command="show"):
    if command not in ("show", "status") or not machine or machine.startswith("-"):
        raise ValueError("Invalid machine query")
    raw = subprocess.check_output([vm, command, machine], timeout=5, stdin=subprocess.DEVNULL)
    if command == "status":
        info = rows(raw, {"Id:", "State:"})
        if info.get("Id:") != machine:
            raise ValueError("Wrong machine")
        return {"state": "off" if info.get("State:") == "Off" else "unknown"}
    info = rows(raw, FIELDS)
    if info.get("id") != machine:
        raise ValueError("Wrong machine")
    return info
