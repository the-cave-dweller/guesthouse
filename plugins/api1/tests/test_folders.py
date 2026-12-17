# SPDX-License-Identifier: GPL-2.0-or-later
"""Test library selection without requiring FUSE privileges or a running guest."""
from pathlib import Path
import runpy
import subprocess
import tempfile
import unittest
from unittest.mock import patch


folders = runpy.run_path(str(Path(__file__).resolve().parents[1] / "sources/app-fit-v1/bin/folders.py"))


class FolderHelpers(unittest.TestCase):
    def test_preference_and_fallback(self):
        with tempfile.TemporaryDirectory() as temp:
            modules = Path(temp)
            private = modules / "personal4/lib"
            private.mkdir(parents=True)
            (private / "libfuse3.so.4").touch()
            for name in ("personal4", "personal", "private", "missing"):
                with self.subTest(name=name), patch("subprocess.run") as run:
                    def probe(args, **kwargs):
                        self.assertEqual(args[-1], "--probe-fuse")
                        candidate = "private" if "--library-path" in args else args[0].name
                        return subprocess.CompletedProcess(args, 0 if candidate == name else 127)

                    run.side_effect = probe
                    if name == "missing":
                        with self.assertRaises(folders["FolderSupportError"]):
                            folders["personal_command"](modules)
                        continue
                    command = folders["personal_command"](modules)
                    self.assertEqual(command, run.call_args.args[0][:-1])
                    self.assertEqual(run.call_count, {"personal4": 1, "personal": 2, "private": 3}[name])
                    if name == "private":
                        self.assertEqual(command[2], private)
