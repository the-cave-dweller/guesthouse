"""Session-only consent and descriptor handling for the Guesthouse link."""
import array
from concurrent.futures import ThreadPoolExecutor
import json
import os
import re
import socket
import time

import sources
from stream import Stream

PLUGIN = "virtual-usb"
KINDS = ("mic", "camera")
CHECK_INTERVAL = 2.0


class SessionEnded(ConnectionError):
    """The host closed this session or withdrew its grant."""


def _button(msg):
    settings = msg.get("settings")
    if not isinstance(settings, dict) or type(settings.get("devices")) is not bool:
        raise ValueError("Invalid device button state")
    return settings["devices"]


def receive(link):
    fds = array.array("i")
    data, ancillary, flags, _ = link.recvmsg(65536, socket.CMSG_SPACE(fds.itemsize), socket.MSG_CMSG_CLOEXEC)
    try:
        for level, kind, raw in ancillary:
            if level == socket.SOL_SOCKET and kind == socket.SCM_RIGHTS:
                fds.frombytes(raw)
        if not data:
            raise SessionEnded("Guesthouse link closed")
        if flags & (socket.MSG_TRUNC | socket.MSG_CTRUNC) or len(fds) > 1:
            raise ConnectionError("Invalid Guesthouse packet")
        msg = json.loads(data)
        if (not isinstance(msg, dict) or type(msg.get("fds", 0)) is not int
                or msg.get("fds", 0) != len(fds)):
            raise ValueError("Malformed descriptor count")
        if not fds:
            return msg, None
        if msg.get("t") != "answer" or msg.get("ok") is not True:
            raise ValueError("Unexpected media channel")
        sock = socket.socket(fileno=fds[0])
        fds.pop()
        if sock.family != socket.AF_UNIX or sock.type != socket.SOCK_STREAM:
            sock.close()
            raise ValueError("Invalid media channel")
        try:
            sock.getpeername()
        except OSError:
            sock.close()
            raise
        return msg, sock
    finally:
        for fd in fds:
            os.close(fd)


class Bridge:
    def __init__(self, link, machine):
        self.link = link
        self.machine = machine
        self.pending = {}
        self.streams = {}
        self.states = {}
        self.counter = 0
        self.status = None
        self.panel = None
        self.button = None
        self.watcher = ThreadPoolExecutor(max_workers=1, thread_name_prefix="media-check")
        self.probe = None
        self.next_probe = time.monotonic() + CHECK_INTERVAL

    def send(self, t, **fields):
        packet = json.dumps(dict(t=t, **fields), ensure_ascii=False).encode()
        if self.link.send(packet) != len(packet):
            raise ConnectionError("Incomplete control message")

    def hello(self):
        self.send("hello", plugin=PLUGIN, v=1)
        msg, sock = receive(self.link)
        if sock:
            sock.close()
            raise ValueError("Unexpected channel at hello")
        vm = msg.get("machine")
        grants = msg.get("granted")
        if (msg.get("t") != "hello" or type(msg.get("v")) is not int or msg["v"] != 1
                or msg.get("plugin") != PLUGIN or not isinstance(vm, dict)
                or vm.get("os") != "windows" or vm.get("id") != self.machine
                or grants != ["virtual-media"]):
            raise PermissionError("Missing Guesthouse virtual media grant")
        self.button = _button(msg)
        return vm["name"] if isinstance(vm.get("name"), str) else self.machine

    def state(self, kind, state, source=None, message=""):
        value = (source, state, message)
        if self.states.get(kind) != value:
            self.states[kind] = value
            self.panel.update_state(kind, *value)

    def request(self, action, source, **fields):
        self.counter += 1
        self.send(action, id=self.counter, kind=source.kind, **fields)
        self.pending[self.counter] = (action, source, time.monotonic() + 12)

    def connect_source(self, source):
        if (not isinstance(source, sources.Source) or not source._binding
                or not re.fullmatch(r"[0-9a-f]{32}", source.key)):
            return
        kind = source.kind
        if (self.button is None or kind not in KINDS or kind in self.streams
                or any(s.kind == kind for _, s, _ in self.pending.values())):
            return
        # Only the opaque stable per-source key is exported. Never USB IDs, paths or serials.
        name = " ".join(source.name.split())[:63] or kind
        self.request("media-open", source, name=name, serial="GH" + kind + source.key)
        self.state(kind, "connecting", source)

    def disconnect_source(self, kind, error=""):
        stream = self.streams.pop(kind, None)
        if stream:
            stream.stop()
            self.request("media-close", stream.source)
        # A cancellation before the fd arrives must never arm a late stream.
        for n, (action, source, deadline) in list(self.pending.items()):
            if action == "media-open" and source.kind == kind:
                self.pending[n] = ("cancelled", source, deadline)
        self.state(kind, "error" if error else "idle", message=error)

    def read(self):
        try:
            msg, sock = receive(self.link)
        except BlockingIOError:
            # Qt may deliver a stale read notification. A failed send below
            # must still end the session rather than lose an open or close.
            return
        try:
            if msg.get("t") == "settings":
                button = _button(msg)
                if button != self.button:
                    self.button = button
                    self.panel.show_picker()
                return
            if msg.get("t") == "revoked":
                raise SessionEnded("Guesthouse revoked the grant")
            if (msg.get("t") != "answer" or type(msg.get("id")) is not int
                    or msg["id"] not in self.pending or type(msg.get("ok")) is not bool):
                raise ValueError("Unexpected Guesthouse answer")
            action, source, deadline = self.pending.pop(msg["id"])
            if time.monotonic() > deadline:
                raise TimeoutError("Late Guesthouse answer")
            kind = source.kind
            if not msg.get("ok"):
                if action == "media-close":
                    raise ConnectionError("Could not detach virtual media")
                if action != "cancelled":
                    self.state(kind, "error", message=str(msg.get("error") or "Virtual USB unavailable"))
                return
            if action == "media-close":
                if sock:
                    raise ConnectionError("Unexpected close descriptor")
                return
            if not sock:
                raise ConnectionError("Missing virtual media channel")
            if action == "cancelled":
                self.request("media-close", source)
                return
            stream = Stream(sock, source)
            self.streams[kind] = stream
            stream.start()
            sock = None
            self.state(kind, "ready", source)
        finally:
            if sock:
                sock.close()

    def check_sources(self):
        # One snapshot covers both endpoints, including idle selections.
        # Keep pw-dump off the Qt loop and the threads handling USB stop.
        if self.probe:
            future, streams = self.probe
            if not future.done():
                return
            self.probe = None
            found = future.result()
            for kind, stream in streams.items():
                if self.streams.get(kind) is stream and stream.source not in found:
                    self.disconnect_source(kind, "Selected PipeWire source is no longer available")
            self.next_probe = time.monotonic() + CHECK_INTERVAL
        if self.streams and time.monotonic() >= self.next_probe:
            self.probe = (self.watcher.submit(sources.discover), self.streams.copy())

    def check(self):
        if any(time.monotonic() > expiry for _, _, expiry in self.pending.values()):
            raise TimeoutError("Guesthouse media request timed out")
        self.check_sources()
        for kind, stream in list(self.streams.items()):
            if stream.error:
                self.disconnect_source(kind, stream.error)
            else:
                self.state(kind, "active" if stream.active else "ready", stream.source)
        failed = any(state == "error" for _, state, _ in self.states.values())
        text = ", ".join(k + " " + s for k, (_, s, _) in self.states.items() if s != "idle")
        status = ("warn" if failed else "ok", text or "No sources shared. Open the device picker to connect.")
        if status != self.status:
            self.send("status", level=status[0], text=status[1])
            self.status = status

    def stop(self):
        self.button = None
        self.link.close()
        self.watcher.shutdown(wait=False, cancel_futures=True)
        self.probe = None
        for stream in self.streams.values():
            stream.interrupt()
        for stream in self.streams.values():
            stream.stop()
        self.streams.clear()
        self.pending.clear()
        self.states.clear()
