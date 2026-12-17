"""Linux account paths, per-machine state and Guesthouse helper calls."""
import hashlib
import json
import os
from pathlib import Path
import pwd
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
APP = HERE.parent / "components/plasma_files/bin/plasma_files"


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


def invoke(machine, operation, data):
    subprocess.run([APP, machine, operation], input=json.dumps(data).encode(),
                   timeout=120 if operation == "open" else (14 if operation == "defaults" else 9), check=True)


def cli(*args):
    return subprocess.check_output([Path(os.environ["GUESTHOUSE_PROGRAM"]) / "guesthouse-vm", *args],
                                   stdin=subprocess.DEVNULL, timeout=8)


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
