"""No live PipeWire session, guest, camera or microphone is needed."""
import os
from pathlib import Path
import select
import shutil
import socket
import sys
import tempfile
import threading
import time
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bin"))
import stream


def source(kind="mic", target="2345", key="selected", encoding="raw"):
    return SimpleNamespace(kind=kind, target=target, key=key, encoding=encoding)


class StreamTest(unittest.TestCase):
    def setUp(self):
        self.selected = source()
        self.host, self.guest = socket.socketpair()
        self.addCleanup(self.guest.close)
        self.addCleanup(self.host.close)
        self.guest.settimeout(2)
        self.validate = self.enterContext(patch.object(stream.sources, "revalidate"))
        self.validate.side_effect = lambda s: s
        self.capture = self.enterContext(patch.object(stream, "_capture", side_effect=self.synthetic))
        self.devices = []

    def synthetic(self, selected):
        read, write = os.pipe()
        self.addCleanup(os.close, write)
        process = Mock()
        process.poll.return_value = None
        self.devices.append((process, write))
        return process, read

    def begin(self, selected=None):
        self.stream = stream.Stream(self.host, selected or self.selected)
        self.addCleanup(self.stream.stop)
        self.stream.start()

    def wait(self, check):
        end = time.monotonic() + 2
        while not check():
            if time.monotonic() >= end:
                self.fail(f"Condition timed out, stream error {self.stream.error!r}")
            time.sleep(0.005)

    def receive(self, size):
        buf = bytearray()
        while len(buf) < size:
            data = self.guest.recv(size - len(buf))
            self.assertTrue(data)
            buf.extend(data)
        return bytes(buf)

    def test_command_uses_only_the_requested_serial_and_fixed_media_caps(self):
        for kind, caps in (("mic", "format=S16LE,rate=48000,channels=1"),
                           ("camera", "format=YUY2,width=640,height=480,framerate=30/1")):
            command = stream._command(kind, "8123904713", 12)
            self.assertIn("target-object=8123904713", command)
            self.assertIn("on-disconnect=error", command)
            self.assertIn("use-bufferpool=false", command)
            self.assertIn("resend-last=false", command)
            self.assertIn("node.exclusive=(string)false", " ".join(command))
            self.assertIn("leaky=downstream", command)
            self.assertIn("max-size-buffers=1" if kind == "camera" else "max-size-time=40000000", command)
            self.assertIn("fd=12", command)
            for prop in ("node.dont-move", "node.dont-reconnect", "node.dont-fallback"):
                self.assertIn(prop + "=(string)true", " ".join(command))
            self.assertIn("node.follow-default-target=(string)false", " ".join(command))
            self.assertIn(caps, " ".join(command))
        for serial in ("", "0", "01", "-1", "default", "123 ! fakesink", "２", str(2**64), None):
            with self.assertRaises(ValueError):
                stream._command("mic", serial, 12)
        with self.assertRaises(ValueError):
            stream._command("gamepad", "23", 12)

    def test_idle_and_cancelled_requests_leave_capture_closed(self):
        self.begin()
        self.guest.sendall(b"0100")
        self.assertFalse(select.select([self.guest], [], [], 0.05)[0])
        self.stream.stop()
        self.stream.stop()
        self.assertFalse(self.stream.active)
        self.assertIsNone(self.stream.error)
        self.validate.assert_not_called()
        self.capture.assert_not_called()
        self.assertEqual(self.guest.recv(1), b"")

    def test_pausing_does_not_reconnect_or_send_old_audio(self):
        self.begin()
        self.guest.sendall(b"11")
        self.wait(lambda: self.stream.active)
        first, fd = self.devices[0]
        os.write(fd, b"abc")
        self.assertEqual(self.receive(3), b"abc")
        self.guest.sendall(b"0")
        self.assertEqual(self.receive(1), b"\0")
        first.terminate.assert_called_once()
        self.assertFalse(self.stream.active)
        self.guest.sendall(b"1")
        self.wait(lambda: self.stream.active)
        os.write(self.devices[1][1], b"xy")
        self.assertEqual(self.receive(2), b"xy")
        self.assertEqual(self.validate.call_count, 2)
        self.assertEqual(self.capture.call_count, 2)
        self.assertIsNone(self.stream.error)

    def test_pause_preempts_a_blocked_camera_and_keeps_frame_alignment(self):
        self.host.setsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF, 1024)
        self.begin(source("camera"))
        self.guest.sendall(b"1")
        self.wait(lambda: self.stream.active)
        first, fd = self.devices[0]
        os.set_blocking(fd, False)
        count = os.write(fd, b"x" * 65536)
        self.assertEqual(self.receive(1), b"x")
        self.guest.sendall(b"01")
        self.wait(lambda: first.terminate.called)
        frame = b"x" + self.receive(stream.FRAME - 1)
        self.assertLessEqual(frame.count(b"x"), count)
        self.assertEqual(frame, frame.rstrip(b"\0").ljust(stream.FRAME, b"\0"))
        self.wait(lambda: len(self.devices) == 2)
        os.write(self.devices[1][1], b"fresh")
        self.assertEqual(self.receive(5), b"fresh")

    def test_withdrawal_during_validation_never_opens_a_device(self):
        waiting = threading.Event()
        resume = threading.Event()

        def check(s):
            waiting.set()
            resume.wait(timeout=2)
            return s
        self.validate.side_effect = check
        self.begin()
        self.guest.sendall(b"1")
        self.assertTrue(waiting.wait(timeout=1))
        self.guest.sendall(b"0")
        resume.set()
        self.assertFalse(select.select([self.guest], [], [], 0.05)[0])
        self.stream.stop()
        self.capture.assert_not_called()

    def test_serial_change_between_requests_does_not_follow_a_replacement(self):
        self.validate.side_effect = [self.selected, source(target="9999")]
        self.begin()
        self.guest.sendall(b"1")
        self.wait(lambda: self.stream.active)
        self.guest.sendall(b"01")
        self.assertEqual(self.guest.recv(1), b"")
        self.assertTrue(self.stream.error)
        self.capture.assert_called_once()

    def test_invalid_control_and_source_are_rejected(self):
        self.begin()
        self.guest.sendall(b"1\n")
        self.assertEqual(self.guest.recv(1), b"")
        self.assertTrue(self.stream.error)
        self.capture.assert_not_called()

    def test_peer_disconnect_reaps_capture(self):
        self.begin()
        self.guest.sendall(b"1")
        self.wait(lambda: self.stream.active)
        self.guest.close()
        self.wait(lambda: self.devices[0][0].wait.called)
        self.assertTrue(self.stream.error)
        self.assertFalse(self.stream.active)

    def test_capture_error_stops_without_opening_another_device(self):
        # Guesthouse holds a descriptor for revocation while the stream runs.
        lease = self.enterContext(self.host.dup())
        self.begin()
        self.guest.sendall(b"1")
        self.wait(lambda: self.stream.active)
        self.devices[0][0].poll.return_value = 1
        self.assertEqual(self.guest.recv(1), b"")
        self.assertGreaterEqual(lease.fileno(), 0)
        self.assertTrue(self.stream.error)
        self.capture.assert_called_once()

    def test_pause_reaps_capture_when_no_data_arrives(self):
        self.begin()
        self.guest.sendall(b"1")
        self.wait(lambda: self.stream.active)
        self.guest.sendall(b"0")
        self.wait(lambda: self.devices[0][0].wait.called)
        self.assertFalse(self.stream.active)
        self.assertIsNone(self.stream.error)

    def test_startup_timeout_reaps_an_unresponsive_process(self):
        with patch.object(stream, "START_TIMEOUT", 0.01):
            self.begin()
            self.guest.sendall(b"1")
            self.wait(lambda: self.stream.active)
            process, _ = self.devices[0]
            process.wait.side_effect = [stream.subprocess.TimeoutExpired("test", 0.4), 0]
            self.wait(lambda: process.kill.called)
            self.assertTrue(self.stream.error)


@unittest.skipUnless(shutil.which("gst-launch-1.0"), "GStreamer tools are not installed")
class ConversionTest(unittest.TestCase):
    def test_synthetic_media_is_converted_without_headers(self):
        with tempfile.TemporaryDirectory() as home:
            self.enterContext(patch.dict(os.environ, HOME=home, XDG_RUNTIME_DIR=home,
                                         PIPEWIRE_REMOTE="absent", GST_REGISTRY=home + "/registry"))
            command = stream._command

            def synthetic(kind, target, output, encoding):
                args = command(kind, target, output, encoding)
                if kind == "mic":
                    src = ["audiotestsrc", "wave=silence", "num-buffers=1", "samplesperbuffer=480",
                           "!", "audio/x-raw,format=F32LE,channels=2,rate=48000"]
                else:
                    src = ["videotestsrc", "pattern=black", "num-buffers=1",
                           "!", "video/x-raw,format=RGB,width=320,height=240,framerate=30/1"]
                    if encoding == "mjpg":
                        src += ["!", "videoconvert", "!", "video/x-raw,format=I420", "!", "jpegenc"]
                return args[:2] + src + args[args.index("!") + 2:]

            self.enterContext(patch.object(stream, "_command", side_effect=synthetic))
            for kind, size, encoding in (("mic", 960, "raw"), ("camera", stream.FRAME, "raw"),
                                         ("camera", stream.FRAME, "mjpg")):
                capture = stream._capture(source(kind, encoding=encoding))
                process, fd = capture
                try:
                    data = bytearray()
                    while select.select([fd], [], [], 5)[0]:
                        part = os.read(fd, 65536)
                        if not part:
                            break
                        data.extend(part)
                    self.assertEqual(process.wait(timeout=1), 0)
                    self.assertEqual(len(data), size)
                    if kind == "mic":
                        self.assertEqual(data, bytes(size))
                    else:
                        self.assertEqual(data[:4], b"\x10\x80\x10\x80")
                finally:
                    stream._release(capture)
