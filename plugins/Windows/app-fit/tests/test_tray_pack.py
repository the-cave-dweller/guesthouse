"""Check the exact helper inputs produced by the standard packer, offline."""
import base64
import gzip
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]


class TrayPack(unittest.TestCase):
    def setUp(self):
        self.out = Path(self.enterContext(tempfile.TemporaryDirectory()))
        subprocess.run(["bash", ROOT / "pack.sh", "--tray-sources", self.out], check=True)

    def test_deterministic_scripts_without_click_code_in_polls(self):
        source = (ROOT / "tray.ps1").read_bytes()
        self.assertEqual(gzip.decompress((self.out / "tray.ps1.gz").read_bytes()), source)
        listing = gzip.decompress((self.out / "tray-list.ps1.gz").read_bytes())
        self.assertIn(b"Add-Overflow", listing)
        self.assertIn(b"ConvertTo-Json", listing)
        self.assertNotIn(b"TrayActions", listing)
        for name in ("tray.ps1.gz", "tray-list.ps1.gz"):
            data = (self.out / name).read_bytes()
            self.assertEqual(data[4:8], bytes(4))  # No build timestamp.
            self.assertLess(len(data), len(source) // 2)

    @unittest.skipUnless(shutil.which("pwsh"), "PowerShell unavailable")
    def test_exact_encoded_command_preserves_script_and_json(self):
        # Validate the same encoded command including decompression and
        # parsing, replacing just its call into Windows with a byte echo.
        probe = (ROOT / "plasma_files.rs").read_text().split("$cmd = @'\n", 1)[1].split("\n'@", 1)[0].format()
        invoke = "$reply=& ([ScriptBlock]::Create($source))"
        self.assertIn(invoke, probe)
        command = probe.replace(invoke, """
        $null=[ScriptBlock]::Create($source)
        $reply=[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($source + $data.name))
        """)
        self.assertNotIn(invoke, command)
        name = "Simulación $demo ' á 漢字"
        encoded = base64.b64encode(command.encode("utf-16-le")).decode("ascii")
        args = base64.b64encode(json.dumps({"name": name}, ensure_ascii=False).encode())
        for file in ("tray.ps1.gz", "tray-list.ps1.gz", None):
            data = (self.out / file).read_bytes() if file else b"corrupt"
            result = subprocess.check_output(
                ["pwsh", "-NoLogo", "-NoProfile", "-NonInteractive", "-EncodedCommand", encoded],
                input=base64.b64encode(data) + b"\n" + args + b"\n", timeout=10,
                env={"PATH": os.environ["PATH"], "HOME": str(self.out), "POWERSHELL_TELEMETRY_OPTOUT": "1",
                     "POWERSHELL_UPDATECHECK": "Off"}).strip()
            if file:
                self.assertEqual(base64.b64decode(result, validate=True), gzip.decompress(data) + name.encode())
            else:
                self.assertEqual(result, b"tray-error:script")
