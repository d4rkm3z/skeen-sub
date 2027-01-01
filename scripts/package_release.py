"""Package static Linux binaries and write their SHA-256 manifest."""

import argparse
import gzip
import hashlib
import io
from pathlib import Path
import re
import struct
import tarfile
import tomllib


ROOT = Path(__file__).resolve().parents[1]
TARGETS = {"aarch64-unknown-linux-musl": 183, "x86_64-unknown-linux-musl": 62}
ELF_HEADER = struct.Struct("<16sHHIQQQIHHHHHH")
PROGRAM_HEADER = struct.Struct("<II6Q")
DYNAMIC_ENTRY = struct.Struct("<qQ")


def release_version(tag):
    with (ROOT / "Cargo.toml").open("rb") as manifest:
        version = tomllib.load(manifest)["package"]["version"]
    if not isinstance(version, str) or not re.fullmatch(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}", version):
        raise ValueError("Cargo.toml must contain a stable release version.")
    if tag is not None and tag != f"v{version}":
        raise ValueError("The tag must match the Cargo package version.")
    return version


def static_elf(path, machine):
    if path.is_symlink() or not path.is_file():
        raise ValueError("Expected a regular release binary.")
    payload = path.read_bytes()
    if len(payload) < ELF_HEADER.size:
        raise ValueError("Truncated release binary.")
    ident, kind, arch, version, _, offset, _, _, size, entry_size, count, *_ = ELF_HEADER.unpack_from(payload)
    if (ident[:7] != b"\x7fELF\x02\x01\x01" or kind not in {2, 3} or arch != machine
            or version != 1 or size != ELF_HEADER.size or entry_size != PROGRAM_HEADER.size
            or count == 0 or offset < size or offset + count * entry_size > len(payload)):
        raise ValueError("Release binary has an invalid ELF header or the wrong architecture.")

    has_load = False
    for (segment, _, start, _, _, length, _, _) in PROGRAM_HEADER.iter_unpack(
        payload[offset:offset + count * entry_size]
    ):
        if start + length > len(payload):
            raise ValueError("Truncated ELF program segment.")
        if segment == 1:  # PT_LOAD
            has_load = True
        elif segment == 3:  # PT_INTERP
            raise ValueError("Release binary requires an ELF interpreter.")
        elif segment == 2:  # PT_DYNAMIC, permitted for static PIE without DT_NEEDED
            if length % DYNAMIC_ENTRY.size != 0:
                raise ValueError("Invalid ELF dynamic table.")
            if any(tag == 1 for tag, _ in DYNAMIC_ENTRY.iter_unpack(payload[start:start + length])):
                raise ValueError("Release binary requires a shared library.")
    if not has_load:
        raise ValueError("Release binary has no loadable segment.")
    return payload


def archive(path, prefix, binary, license_text):
    with path.open("xb") as output, gzip.GzipFile(filename="", mode="wb", fileobj=output, mtime=0) as compressed:
        with tarfile.open(fileobj=compressed, mode="w", format=tarfile.USTAR_FORMAT) as tar:
            for name, data, mode in (("skeen-sub", binary, 0o755), ("LICENSE", license_text, 0o644)):
                entry = tarfile.TarInfo(f"{prefix}/{name}")
                entry.size = len(data)
                entry.mode = mode
                tar.addfile(entry, io.BytesIO(data))


def package(output, tag):
    version = release_version(tag)
    binaries = {
        target: static_elf(ROOT / "target" / target / "release" / "skeen-sub", machine)
        for target, machine in TARGETS.items()
    }
    license_text = (ROOT / "LICENSE").read_bytes()
    output.mkdir()
    checksums = []
    for target, binary in binaries.items():
        prefix = f"skeen-sub-{version}-{target}"
        path = output / f"{prefix}.tar.gz"
        archive(path, prefix, binary, license_text)
        with path.open("rb") as artifact:
            digest = hashlib.file_digest(artifact, "sha256").hexdigest()
        checksums.append(f"{digest}  {path.name}\n")
    (output / "SHA256SUMS").write_bytes("".join(checksums).encode("ascii"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output-dir", type=Path, required=True, help="new directory for release files")
    parser.add_argument("--tag", help="optional tag that must match the package version")
    args = parser.parse_args()
    try:
        package(args.output_dir, args.tag)
    except ValueError as error:
        parser.exit(1, f"{error}\n")
    except (OSError, KeyError):
        parser.exit(1, "Could not read release inputs or create a new output directory.\n")


if __name__ == "__main__":
    main()
