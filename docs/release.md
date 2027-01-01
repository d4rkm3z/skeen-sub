# Release guide

## Archives and checksums

The [Release artifacts workflow](../.github/workflows/release.yml) can be
started manually and also runs on `v*` tags. A tag must match the stable
version in `Cargo.toml`. Each run uploads the two archives and
`SHA256SUMS` to an Actions artifact named `skeen-sub-release-<attempt>`.
Publishing a GitHub Release is a separate operation.

| Archive for v0.1.0 | Platform |
|---|---|
| `skeen-sub-0.1.0-aarch64-unknown-linux-musl.tar.gz` | Linux ARM64, including the KN-1811 target |
| `skeen-sub-0.1.0-x86_64-unknown-linux-musl.tar.gz` | Linux x86-64 |

Download and unpack the Actions artifact into an empty directory. Keep both
archives and the manifest together for the checksum check. Use artifacts
and checksums from a trusted run.

```sh
sha256sum --strict -c SHA256SUMS
tar -xzf skeen-sub-0.1.0-aarch64-unknown-linux-musl.tar.gz
./skeen-sub-0.1.0-aarch64-unknown-linux-musl/skeen-sub --version
```

For x86-64, use the other archive and its corresponding directory. On
macOS, use `shasum -a 256 -c SHA256SUMS` to inspect the downloaded files.
The packaged programs run on Linux. Each archive contains one executable
and the MIT license.

To reproduce the release build from the repository root, use Rust 1.94.0
with its bundled linker, both musl targets, and Python 3.11 or newer.

```sh
rustup toolchain install 1.94.0 --profile minimal
rustup target add --toolchain 1.94.0 aarch64-unknown-linux-musl x86_64-unknown-linux-musl
RUSTUP_TOOLCHAIN=1.94.0 sh scripts/build_release.sh target/release-artifacts v0.1.0
```

Choose a new output directory for each packaging run. The workflow checks
the archives against the manifest and runs the packaged x86-64 binary.
The [KN-1811 lab notes](keenetic-kn-1811.md) cover the ARM64 environment.

The local v0.1.0 rebuild from source revision `34abd9a` used Rust 1.94.0.
Both archives passed `shasum -a 256 -c SHA256SUMS`. The executables extracted
from the archives matched the cross-build outputs byte-for-byte.

| Archive target | Bytes | SHA-256 |
| --- | ---: | --- |
| ARM64 musl | 413,047 | `77c9f71314a83fbad23208ad683160956960d4c9a4ae02e9b9d464cf7460b022` |
| x86-64 musl | 448,343 | `68e002e62d0ae3b667288d12a5e23e8ceb193d0a891ea11f9e6c13544afbb42e` |

The v0.1.0 archives were also verified in local Linux 4.9 guests. Both
packaged binaries reported the release version and generated candidates.
On ARM64, sing-box 1.13.3 validated the candidates and the ext4 smoke test
covered HTTPS refresh, stale-cache fallback, and rollback.
For `34abd9a`, the extracted x86-64 binary reported `skeen-sub 0.1.0` and
generated an offline candidate on QEMU 11.2.0 with Linux 4.9.320. The
[KN-1811 lab notes](keenetic-kn-1811.md) record the ARM64 smoke test for
the same rebuild.

## Generate and update

Use the binary on `PATH` or invoke it by its path. Run the following quick
check from the repository root using the synthetic inputs and a local
sing-box binary.

```sh
work=$(mktemp -d)
validator=$(command -v sing-box)
skeen-sub generate tests/fixtures/subscriptions/sing-box-template.json proxy \
  "$work/candidate.json" mock-a tests/fixtures/subscriptions/vless-plain.txt
"$validator" check -c "$work/candidate.json"
skeen-sub update "$work/state" "$validator" tests/fixtures/subscriptions/sing-box-template.json \
  proxy mock-a tests/fixtures/subscriptions/vless-plain.txt
skeen-sub status "$work/state"
```

Point `update` and `rollback` at a trusted sing-box binary. Keep local
secrets in a private directory and let `update` create its dedicated state
directory. A publication updates the accepted candidate inside that state.
Process management and traffic verification are separate operations.

For a remote source, add `--https SOURCE URL_FILE` after any local
`SOURCE FILE` pairs. Store one HTTPS URL per file with mode `600`. HTTPS
updates require TLS-enabled curl on `PATH` and use system trust by default.
Use `--ca-file CA_FILE` to supply a trusted CA for a private server.
The client uses direct requests with a 15-second deadline and a 1 MiB
response limit.

Use `--bind GROUP SOURCE` for explicit assignments to existing `selector`
or `urltest` groups. Include the primary group and assign every source at
least once. Keep the template separate from generated candidates.

## JSON results

`update`, `status`, and `rollback` print one JSON object on success.

| Field | Meaning |
|---|---|
| `result` | `published`, `unchanged`, `kept`, `status`, or `rolled_back` |
| `config` | Accepted configuration path relative to the state directory, or `null` before the first publication |
| `sources` | Object keyed by source ID. Each entry has `status` (`fresh` or `stale`), `accepted_at_unix`, and `age_seconds` |
| `sources.<id>.failure` | Optional failure category such as `https_tls`, `https_timeout`, or `invalid_feed` |
| `cleanup_pending` | Present and true when publication succeeded and cleanup needs a later retry |

A successful `kept` result means every requested source failed and the
current generation was retained. A snapshot can stay stale indefinitely.
If a failed source has no accepted snapshot, the command exits nonzero and
the current generation stays in place. `rollback STATE SING_BOX` checks
and restores the previous accepted generation and its snapshots together.

Supported feed shapes and URI parameters are represented by the
[synthetic fixtures](../tests/fixtures/subscriptions/). Compatibility with
provider-specific responses and operation on a physical KN-1811 remain
separate verification steps.
