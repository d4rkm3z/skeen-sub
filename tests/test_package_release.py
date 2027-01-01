"""Tests for the release packaging command using synthetic ELF headers."""

import hashlib
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tarfile
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "package_release.py"
TARGETS = {"aarch64-unknown-linux-musl": 183, "x86_64-unknown-linux-musl": 62}


def elf(machine, interpreter=False):
    identification = b"\x7fELF\x02\x01\x01" + bytes(9)
    ph_count = 2 if interpreter else 1
    header = struct.pack("<16sHHIQQQIHHHHHH", identification, 2, machine, 1, 0,
                         64, 0, 0, 64, 56, ph_count, 0, 0, 0)
    load = struct.pack("<II6Q", 1, 5, 0, 0, 0, 120, 120, 4096)
    extra = struct.pack("<II6Q", 3, 4, 176, 0, 0, 3, 3, 1) if interpreter else b""
    return header + load + extra + (b"ld\x00" if interpreter else b"")


class PackageTests(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        scripts = self.root / "scripts"
        scripts.mkdir()
        self.script = scripts / SCRIPT.name
        shutil.copyfile(SCRIPT, self.script)
        (self.root / "Cargo.toml").write_text('[package]\nversion = "0.1.0"\n')
        (self.root / "LICENSE").write_text("Synthetic license fixture\n")
        for target, machine in TARGETS.items():
            path = self.binary(target)
            path.parent.mkdir(parents=True)
            path.write_bytes(elf(machine))
        (self.root / "local").mkdir()
        (self.root / "local" / "private.url").write_text("SYNTHETIC_SECRET")

    def binary(self, target):
        return self.root / "target" / target / "release" / "skeen-sub"

    def package(self, output="dist", tag="v0.1.0"):
        return subprocess.run(
            [sys.executable, "-EB", self.script, "--output-dir", self.root / output,
             "--tag", tag],
            cwd=self.root, capture_output=True, timeout=5,
        )

    def test_builds_two_deterministic_archives_and_one_verified_manifest(self):
        self.assertEqual(self.package().returncode, 0)
        first = self.root / "dist"
        names = [
            "skeen-sub-0.1.0-aarch64-unknown-linux-musl.tar.gz",
            "skeen-sub-0.1.0-x86_64-unknown-linux-musl.tar.gz",
        ]
        self.assertEqual(sorted(path.name for path in first.iterdir()), ["SHA256SUMS", *names])
        expected = []
        for target, name in zip(TARGETS, names, strict=True):
            artifact = first / name
            expected.append(f"{hashlib.sha256(artifact.read_bytes()).hexdigest()}  {name}\n")
            with tarfile.open(artifact, "r:gz") as archive:
                root = name.removesuffix(".tar.gz")
                self.assertEqual(archive.getnames(), [f"{root}/skeen-sub", f"{root}/LICENSE"])
                binary = archive.getmember(f"{root}/skeen-sub")
                self.assertEqual(binary.mode, 0o755)
                self.assertEqual(archive.extractfile(binary).read(), self.binary(target).read_bytes())
        self.assertEqual((first / "SHA256SUMS").read_text(), "".join(expected))
        os.utime(self.binary(next(iter(TARGETS))), (9876543, 9876543))
        self.assertEqual(self.package(output="other").returncode, 0)
        for entry in first.iterdir():
            self.assertEqual(entry.read_bytes(), (self.root / "other" / entry.name).read_bytes())

    def test_refuses_bad_tag_wrong_architecture_dynamic_binary_and_existing_output(self):
        for output, tag in [
            ("wrong-tag", "v0.2.0"),
            ("malicious-tag", "v0.1.0/../../SYNTHETIC_SECRET"),
        ]:
            result = self.package(output, tag)
            self.assertNotEqual(result.returncode, 0)
            self.assertFalse((self.root / output).exists())
            self.assertNotIn(b"SYNTHETIC_SECRET", result.stderr)

        binary = self.binary("aarch64-unknown-linux-musl")
        for output, data in [("wrong-arch", elf(62)), ("dynamic", elf(183, interpreter=True))]:
            binary.write_bytes(data)
            result = self.package(output)
            self.assertNotEqual(result.returncode, 0)
            self.assertFalse((self.root / output).exists())

        binary.write_bytes(elf(183))
        self.assertEqual(self.package().returncode, 0)
        manifest = self.root / "dist" / "SHA256SUMS"
        old = manifest.read_bytes()
        self.assertNotEqual(self.package().returncode, 0)
        self.assertEqual(manifest.read_bytes(), old)


if __name__ == "__main__":
    unittest.main()
