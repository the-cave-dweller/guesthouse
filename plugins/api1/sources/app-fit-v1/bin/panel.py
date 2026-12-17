"""Hide this machine's pinned launchers offline and put them back at sign-in."""
import json
import os
from pathlib import Path
import re
import subprocess


# Use the live configuration. Writing the applet file while Plasma is running
# would lose changes the user made between our read and the next disk flush.
SCRIPT = """
var result = {};
panels().forEach(function(panel) {
    panel.widgets().forEach(function(w) {
        if (w.type !== 'org.kde.plasma.icontasks' && w.type !== 'org.kde.plasma.taskmanager') return;
        w.currentConfigGroup = ['General'];
        var key = panel.id + '/' + w.id;
        var before = String(w.readConfig('launchers', ''));
        var change = changes[key];
        if (change && change.before === before) {
            w.writeConfig('launchers', change.after ? change.after.split(',') : []);
            w.reloadConfig();
        }
        result[key] = String(w.readConfig('launchers', ''));
    });
});
print(JSON.stringify(result));
"""


def current(env, changes=None):
    # Launcher names are data, never interpolated as script expressions.
    data = json.dumps(json.dumps(changes or {}))
    script = "var changes = JSON.parse(" + data + ");\n" + SCRIPT
    raw = subprocess.check_output(["qdbus6", "org.kde.plasmashell", "/PlasmaShell",
                                   "org.kde.PlasmaShell.evaluateScript", script],
                                  timeout=2, env=env, text=True)
    result = json.loads(raw)
    if not isinstance(result, dict) or any(not isinstance(v, str) for v in result.values()):
        raise ValueError("Unexpected panel response")
    return {key: pins.split(",") if pins else [] for key, pins in result.items()}


class Panel:
    def __init__(self, machine, token, applications, env):
        self.machine = machine
        self.token = token
        self.applications = applications
        self.env = env
        self.state = Path(os.environ["GUESTHOUSE_PLUGIN_STATE"]) / ("panel-" + token + ".json")
        self.seen = set()
        self.after = 0
        self.active = False

    def owns(self, pin):
        # A matching program name or prefix isn't proof of ownership. In
        # particular, two machine IDs can differ by just a dash and a suffix.
        match = re.fullmatch(r"applications:([A-Za-z0-9_.-]+\.desktop)", pin)
        if not match:
            return False
        path = self.applications / match[1]
        try:
            if path.is_symlink() or not path.is_file() or path.stat().st_size > 65536:
                return False
            lines = path.read_text().partition("\n[")[0].splitlines()
        except (OSError, UnicodeError):
            return False
        return "[Desktop Entry]" in lines and any(marker in lines for marker in (
            "X-Guesthouse-Machine=" + self.machine, "X-Guesthouse-Panel-Machine=" + self.machine,
            "X-Guesthouse-Owner=" + self.token))

    def save(self, pending):
        if not pending:
            self.state.unlink(missing_ok=True)
            return
        from plasma import atomic
        atomic(self.state, json.dumps(pending))

    def sync(self, hide):
        pending = json.loads(self.state.read_text()) if self.state.is_file() else {}
        live = current(self.env)
        changes = {}
        for key, pins in live.items():
            # Save positions only for the apps we hide. Never copy a whole
            # panel over changes made while Windows was off.
            wanted = list(pins)
            for i, pin in enumerate(pins):
                if self.owns(pin):
                    self.seen.add(pin)
                if hide and pin in self.seen:
                    wanted.remove(pin)
                    pending.setdefault(key, {})[pin] = i
            if not hide:
                for pin, index in sorted(pending.get(key, {}).items(), key=lambda pair: pair[1]):
                    if pin not in wanted and self.owns(pin):
                        wanted.insert(index, pin)
            if wanted != pins:
                changes[key] = {"before": ",".join(pins), "after": ",".join(wanted)}
        if hide:
            # Journal before the D-Bus call. Even a timeout after a successful
            # write must leave enough information to recover at next sign-in.
            self.save(pending)
        if changes:
            live = current(self.env, changes)
        if not hide and pending:
            for key in list(pending):
                for pin in list(pending[key]):
                    if pin in live.get(key, []):
                        del pending[key][pin]
                if not pending[key]:
                    del pending[key]
            self.save(pending)
        return bool(pending)

    def tick(self, enabled, now):
        self.active = enabled
        if now < self.after or (not enabled and not self.state.exists()):
            return
        self.after = now + 10
        if self.sync(False):
            # The desktop catalogue can arrive after the sign-in event.
            self.after = now + 3

    def close(self, reason):
        if self.active and reason != "disabled":
            self.sync(True)
        self.active = False
        self.after = 0
        self.seen.clear()


def pin(env, desktop):
    """Append to a live task manager, preserving edits and existing pins."""
    if not re.fullmatch(r"[A-Za-z0-9_.-]+\.desktop", desktop):
        return False
    entry = "applications:" + desktop
    for _ in range(2):
        live = current(env)
        if not live:
            return False
        if any(entry in pins for pins in live.values()):
            return True
        key = next(iter(live))
        before = live[key]
        edit = {key: {"before": ",".join(before), "after": ",".join([*before, entry])}}
        if entry in current(env, edit).get(key, []):
            return True
    return False
