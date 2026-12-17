"""Private components remain ordinary reviewed ZIP entries."""
import hashlib
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
import zipfile

PACK = Path(__file__).resolve().parents[1] / "pack.py"


class Components(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.plugin = self.root / "sample"
        self.plugin.mkdir()
        self.manifest = self.plugin / "plugin.toml"
        self.manifest.write_text("api=1\nid='sample'\nname='Sample'\nversion='1.0.0'\nrun='bin/host'\n")
        (self.plugin / "bin").mkdir()
        (self.plugin / "bin/host").write_text("#!/bin/sh\nexit 0\n")
        self.library = self.root / "codec.so"
        self.library.write_bytes(b"version 1")
        self.output = self.root / "sample.zip"

    def pack(self, *args, success=True):
        result = subprocess.run([sys.executable, "-B", PACK, self.plugin, self.output, *args],
                                capture_output=True, text=True)
        self.assertEqual(result.returncode == 0, success, result.stderr)
        self.assertEqual(self.output.exists(), success)

    def test_private_packages_and_executable_permissions(self):
        other = self.root / "another build"
        other.mkdir()
        (other / "codec.so").write_bytes(b"version 2")
        (other / "tool").write_bytes(b"tool")
        (other / "tool").chmod(0o755)
        self.pack("--component", f"first={self.library}", "--component", f"second={other}")
        with zipfile.ZipFile(self.output) as archive:
            self.assertEqual(archive.read("sample/components/first/codec.so"), b"version 1")
            self.assertEqual(archive.read("sample/components/second/codec.so"), b"version 2")
            self.assertTrue((archive.getinfo("sample/components/second/tool").external_attr >> 16) & 0o111)
        self.assertFalse((self.plugin / "components").exists())

    def test_does_not_merge_or_follow_paths(self):
        link = self.root / "link"
        link.symlink_to(self.library)
        for spec in ("../out", "bad/name", "bad-", "missing", f"bad={link}", "empty="):
            self.pack("--component", spec, success=False)
        arg = f"helpers={self.library}"
        self.pack("--component", arg, "--component", arg, success=False)
        (self.plugin / "components/helpers").mkdir(parents=True)
        self.pack("--component", arg, success=False)

    def test_guest_dependencies_must_match_the_declared_hash(self):
        dll = self.root / "codec.dll"
        dll.write_bytes(b"library")
        args = ("--windows-component", f"graphics={dll}")
        self.pack(*args, success=False)
        service = self.plugin / "guest/windows/service.exe"
        service.parent.mkdir(parents=True)
        service.write_bytes(b"service")
        service_hash = hashlib.sha256(service.read_bytes()).hexdigest()
        digest = hashlib.sha256(dll.read_bytes()).hexdigest()
        with self.manifest.open("a") as out:
            out.write("capabilities=['guest-install']\n[guest.windows]\nversion='1.0.0'\nservice='service.exe'\n")
            out.write(f"[guest.windows.sha256]\n'service.exe'='{service_hash}'\n'components/graphics/codec.dll'='{digest}'\n")
        self.pack(*args)
        with zipfile.ZipFile(self.output) as archive:
            self.assertEqual(archive.read("sample/guest/windows/components/graphics/codec.dll"), b"library")
        self.output.unlink()
        dll.write_bytes(b"updated")
        self.pack(*args, success=False)

    @unittest.skipUnless(sys.platform.startswith("linux") and shutil.which("cc"), "needs a Linux C compiler")
    def test_private_runpaths_can_load_different_libraries_with_one_name(self):
        for name, value in (("left", 7), ("right", 9)):
            directory = self.root / name
            (directory / "bin").mkdir(parents=True)
            (directory / "lib").mkdir()
            subprocess.run(["cc", "-shared", "-fPIC", "-x", "c", "-", "-o", "lib/libexample.so"],
                           cwd=directory, input=f"int sample(void){{return {value};}}", text=True, check=True)
            subprocess.run(["cc", "-x", "c", "-", "-Llib", "-lexample", "-Wl,-rpath,$ORIGIN/../lib",
                            "-o", "bin/test"], cwd=directory, text=True, check=True,
                           input="int sample(void); int main(void){return sample();}")
        self.pack("--component", f"left={self.root / 'left'}", "--component", f"right={self.root / 'right'}")
        with zipfile.ZipFile(self.output) as archive:
            archive.extractall(self.root / "installed")
        for name, value in (("left", 7), ("right", 9)):
            helper = self.root / f"installed/sample/components/{name}/bin/test"
            helper.chmod(0o700)
            self.assertEqual(subprocess.run([helper], cwd=self.root, env={}).returncode, value)


if __name__ == "__main__":
    unittest.main()
