"""Exercise the capture guard using a short-lived synthetic executable."""
import os
from pathlib import Path
import select
import subprocess
import sys
import tempfile
import unittest

GUARD = str(Path(__file__).resolve().parents[1] / "bin/capture_guard.py")


@unittest.skipUnless(sys.platform.startswith("linux"), "Linux parent death signal")
class CaptureLifetime(unittest.TestCase):
    def setUp(self):
        folder = self.enterContext(tempfile.TemporaryDirectory())
        fake = Path(folder) / "gst-launch-1.0"
        fake.write_text(f"#!{sys.executable} -I\nimport os, time\nos.write(1, b'OK')\ntime.sleep(5)\n")
        fake.chmod(0o700)
        self.env = {"PATH": folder}

    def test_parent_lost_before_signal_setup_never_executes_capture(self):
        result = subprocess.run([sys.executable, "-IB", GUARD, "-1", "gst-launch-1.0"],
                                env=self.env, stdout=subprocess.PIPE, timeout=2)
        self.assertEqual((result.returncode, result.stdout), (1, b""))

    def test_synthetic_capture_dies_if_plugin_is_killed(self):
        code = ("import os,subprocess,sys,time\n"
                "child = subprocess.Popen([sys.executable, '-IB', sys.argv[1], str(os.getpid()),"
                " 'gst-launch-1.0'])\ntime.sleep(5)\n")
        with subprocess.Popen([sys.executable, "-IB", "-c", code, GUARD], env=self.env,
                              stdout=subprocess.PIPE) as plugin:
            try:
                self.assertTrue(select.select([plugin.stdout], [], [], 2)[0])
                self.assertEqual(plugin.stdout.read(2), b"OK")
            finally:
                plugin.kill()
                plugin.wait(timeout=2)
            self.assertTrue(select.select([plugin.stdout], [], [], 2)[0])
            self.assertEqual(plugin.stdout.read(), b"")
