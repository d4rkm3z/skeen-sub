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
            [sys.executable, "-EB", "-W", "error::FutureWarning", self.script, "--output-dir", self.root / output,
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

    def test_build_driver_selects_bundled_linker_for_both_locked_targets(self):
        wrapper = SCRIPT.with_name("build_release.sh")
        installed = self.root / "scripts" / wrapper.name
        self.assertTrue(wrapper.is_file(), "release build driver should exist")
        shutil.copyfile(wrapper, installed)
        bin_dir = self.root / "bin"
        bin_dir.mkdir()
        sysroot = self.root / "tool chain"
        host = "x86_64-apple-darwin"
        linker = sysroot / "lib" / "rustlib" / host / "bin" / "rust-lld"
        linker.parent.mkdir(parents=True)
        linker.touch(mode=0o700)
        rustc = bin_dir / "rustc"
        rustc.write_text(
            "#!/bin/sh\n"
            f"[ \"$1\" != \"-vV\" ] || {{ printf '%s\\n' 'host: {host}'; exit; }}\n"
            "printf '%s\\n' \"$TEST_SYSROOT\"\n"
        )
        cargo = bin_dir / "cargo"
        cargo.write_text(
            "#!/bin/sh\n"
            'test "$CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER" = "$TEST_LINKER" || exit 1\n'
            'test "$CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER" = "$TEST_LINKER" || exit 1\n'
            'printf "%s\\n" "$*" >> "$TEST_CARGO_CALLS"\n'
        )
        for stub in (rustc, cargo):
            stub.chmod(0o700)
        calls = self.root / "cargo.log"
        env = os.environ | {
            "PATH": f"{bin_dir}:{os.environ['PATH']}",
            "TEST_SYSROOT": str(sysroot),
            "TEST_LINKER": str(linker),
            "TEST_CARGO_CALLS": str(calls),
        }
        result = subprocess.run(
            ["sh", installed, "target/artifacts", "v0.1.0"],
            cwd=self.root, env=env, capture_output=True, timeout=5,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(calls.read_text().splitlines(), [
            "build --locked --release --target-dir target --target aarch64-unknown-linux-musl",
            "build --locked --release --target-dir target --target x86_64-unknown-linux-musl",
        ])
        self.assertTrue((self.root / "target" / "artifacts" / "SHA256SUMS").is_file())


if __name__ == "__main__":
    unittest.main()
