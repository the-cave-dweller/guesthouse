"""Demand-driven capture for one private, full-duplex QEMU chardev."""

import os
from pathlib import Path
import re
import select
import socket
import subprocess
import sys
import threading
import time

import sources


FRAME = 640 * 480 * 2
START_TIMEOUT = 8.0
STALL_TIMEOUT = 3.0


def _command(kind, serial, output, encoding="raw"):
    # PipeWire object.serial is not the reusable global id. WirePlumber
    # must neither pick a default when the target disappears nor move a
    # running capture when the user's default changes.
    if (not isinstance(serial, str) or not re.fullmatch(r"[1-9][0-9]{0,19}", serial)
            or int(serial) >= 2**64):
        raise ValueError("Invalid PipeWire object serial")
    command = ["gst-launch-1.0", "-q", "pipewiresrc", "target-object=" + serial,
               "on-disconnect=error", "use-bufferpool=false", "resend-last=false",
               "stream-properties=props,node.dont-fallback=(string)true,"
               "node.dont-reconnect=(string)true,node.dont-move=(string)true,"
               "node.follow-default-target=(string)false,node.exclusive=(string)false"]
    if kind == "mic" and encoding == "raw":
        command += ["!", "audio/x-raw", "!", "audioconvert", "!", "audioresample",
                    "!", "audio/x-raw,format=S16LE,rate=48000,channels=1,layout=interleaved"]
    elif kind == "camera" and encoding in ("raw", "mjpg"):
        if encoding == "mjpg":
            command += ["!", "image/jpeg", "!", "jpegdec"]
        else:
            command += ["!", "video/x-raw"]
        command += ["!", "videorate", "skip-to-first=true", "max-duplication-time=200000000",
                    "!", "videoscale", "!", "videoconvert",
                    "!", "video/x-raw,format=YUY2,width=640,height=480,framerate=30/1,pixel-aspect-ratio=1/1"]
    else:
        raise ValueError("Unsupported capture type")
    # Do not retain shared PipeWire buffers or build up stale data behind
    # a slow guest. Drop only whole converted buffers, never a partial frame.
    bounds = (["max-size-buffers=1", "max-size-time=0"] if kind == "camera" else
              ["max-size-buffers=4", "max-size-time=40000000"])
    return command + ["!", "queue", "leaky=downstream", "max-size-bytes=0", *bounds,
                      "!", "fdsink", f"fd={output}", "sync=false"]


def _capture(source):
    # A dedicated pipe keeps logs out of the headerless PCM / YUY2 stream.
    reader, writer = os.pipe()
    try:
        guard = Path(__file__).with_name("capture_guard.py")
        command = _command(source.kind, source.target, writer, source.encoding)
        process = subprocess.Popen([sys.executable, "-IB", str(guard), str(os.getpid()), *command],
                                   pass_fds=(writer,), stdin=subprocess.DEVNULL,
                                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return process, reader
    except BaseException:
        os.close(reader)
        raise
    finally:
        os.close(writer)


def _release(capture):
    if capture:
        process, reader = capture
        os.close(reader)
        process.terminate()
        try:
            process.wait(timeout=0.4)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


class Stream:
    """Own the connected socket until stop(), a failed capture or a peer disconnect."""

    def __init__(self, sock, source):
        self.sock = sock
        self.source = source
        self.error = None
        self.active = False
        self._stop = threading.Event()
        self._thread = threading.Thread(target=self._run, name="virtual-usb-stream", daemon=True)

    def start(self):
        self._thread.start()

    def interrupt(self):
        self._stop.set()
        # The Guesthouse lease may still hold a duplicate descriptor. A
        # close alone would leave QEMU connected after a local capture error.
        try:
            self.sock.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass

    def stop(self):
        self.interrupt()
        if self._thread.is_alive():
            self._thread.join()
        self.sock.close()

    def _run(self):
        capture = None
        wanted = False
        pending = memoryview(b"")
        offset = 0
        sock = self.sock
        try:
            unit = FRAME if self.source.kind == "camera" else 2
            sock.setblocking(False)
            while not self._stop.is_set():
                if wanted and not capture and not pending:
                    source = sources.revalidate(self.source)
                    if source is None or source != self.source:
                        raise ValueError("Selected PipeWire source is no longer available")
                    # The guest may have cancelled while discovery was in flight.
                    if not self._stop.is_set() and not select.select([sock], [], [], 0)[0]:
                        capture = _capture(source)
                        self.active = True
                        deadline = time.monotonic() + START_TIMEOUT

                # Bound pending data to one read. Always process controls first,
                # including when QEMU is not draining the outgoing socket.
                inputs = [sock]
                if capture and not pending:
                    inputs.append(capture[1])
                reads, writes, _ = select.select(inputs, [sock] if pending else [], [],
                                                 0.2 if wanted else None)
                if self._stop.is_set():
                    return
                if sock in reads:
                    controls = sock.recv(4096)
                    if not controls:
                        raise ConnectionError("Virtual USB socket disconnected")
                    if controls.strip(b"01"):
                        raise ValueError("Invalid virtual USB stream request")
                    if b"0" in controls:
                        self.active = False
                        previous, capture = capture, None
                        _release(previous)
                        # The wire has no framing. Discard private bytes still
                        # queued here and finish any partial unit with silence.
                        pending = memoryview(bytes(-offset % unit))
                    if pending and (not wanted or b"0" in controls):
                        deadline = time.monotonic() + STALL_TIMEOUT
                    wanted = controls.endswith(b"1")
                    continue
                if wanted and time.monotonic() >= deadline:
                    raise TimeoutError("Virtual USB media stream stalled")
                if capture:
                    if capture[0].poll() is not None:
                        raise RuntimeError("PipeWire capture stopped or GStreamer could not start")
                    if capture[1] in reads:
                        data = os.read(capture[1], 65536)
                        if not data:
                            raise RuntimeError("PipeWire capture ended")
                        pending = memoryview(data)
                if writes:
                    try:
                        count = sock.send(pending)
                    except BlockingIOError:
                        continue
                    if count == 0:
                        raise ConnectionError("Virtual USB socket disconnected")
                    offset = (offset + count) % unit
                    pending = pending[count:]
                    deadline = time.monotonic() + STALL_TIMEOUT
        except Exception as exc:
            if not self._stop.is_set():
                self.error = str(exc) or type(exc).__name__
        finally:
            self.active = False
            self.interrupt()
            sock.close()
            _release(capture)
