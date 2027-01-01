# Build for Keenetic KN-1811

The Keenetic Titan KN-1811 uses a Cortex-A53 CPU and the AArch64 Entware
architecture. The Linux musl build is a static ARM64 executable.
[Keenetic hardware specifications](https://keenetic.com/en/keenetic-titan-kn-1811) ·
[Keenetic Entware instructions](https://support.keenetic.com/titan/kn-1811/en/18482.html)

## Cross-build

Run from the root of the repository with Rust installed through rustup.
The host build below uses the linker bundled with Rust.

```sh
rustup target add aarch64-unknown-linux-musl
host=$(rustc -vV | sed -n 's/^host: //p')
linker="$(rustc --print sysroot)/lib/rustlib/$host/bin/rust-lld"
test -x "$linker" &&
  CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER="$linker" \
  cargo build --locked --release --target aarch64-unknown-linux-musl
```

Inspect the result.

```sh
binary=target/aarch64-unknown-linux-musl/release/skeen-sub
file "$binary"
wc -c "$binary"
shasum -a 256 "$binary"
```

Expect an AArch64 ELF executable with static linkage. The commands
`update` and `rollback` use the supplied sing-box binary. HTTPS sources
also require curl with TLS support on `PATH`.

## Compatibility lab

The test ran on a Mac with QEMU 11.1.4 in TCG mode. The guest used two
emulated Cortex-A53 cores, 512 MiB of RAM, Debian Linux 4.9.320 for ARM64,
and an ext4 scratch disk. Its network was limited to guest loopback.
The validator was the official sing-box 1.13.3 ARM64 musl release. HTTPS
used Entware curl 8.15.0 and a local mock server with a synthetic CA.
[Debian kernel archive](https://archive.debian.org/debian-security/pool/updates/main/l/linux/) ·
[sing-box 1.13.3](https://github.com/SagerNet/sing-box/releases/tag/v1.13.3)

The old Debian kernel failed early when QEMU included its modern
`rng-seed` device-tree property. The lab booted with
`-machine virt,highmem=off,gic-version=2,dtb-randomness=off` and supplied
guest entropy through `virtio-rng-device`.
[QEMU ARM virt settings](https://www.qemu.org/docs/master/system/arm/virt.html)

Run the smoke test in the prepared Linux guest as shown below. Use a
fresh directory on the test filesystem and expose the cross-built
`skeen-sub`, BusyBox, and sing-box in the guest.

```sh
work=$(mktemp -d /work/skeen-sub.XXXXXXXX)
sh tests/kn1811-smoke.sh "$work" "$PWD/tests/fixtures/subscriptions" "$(command -v sing-box)"
```

For the HTTPS branch, append the path to a private HTTPS URL file and its
CA certificate. The mock URL should serve `vless-base64.txt` over TLS. Use
a test guest without external networking. Expect `KN1811_SMOKE_PASS` after
the benchmark rows.

## Measurements

The stripped `0.1.0-dev` binary built with Rust 1.94.0 occupies **772,048 bytes**
on disk, or **396,071 bytes** compressed with `gzip -n`. Its SHA-256 is
`39952c2106b0227a712d24a471fd7672e4f471bc273dff1ac1faa8265a7edd49`.
Use the [release checksums](release.md) for packaged binaries.

| Workload | RSS in KiB |
|---|---:|
| Offline generation, 4 nodes | 788–792 |
| Offline generation, 1,024 nodes | 3,016 |
| Standalone `sing-box check`, 4 nodes | 37,788–38,648 |
| Update with validation, 4 nodes | 37,160–38,348 |
| Update with validation, 1,024 synthetic nodes | 44,064–44,928 |
| HTTPS update with validation, 2 nodes | 37,040–38,252 |
| Sampled sum of updater and validator RSS, 4 nodes | 29,152 |
| Sampled sum of updater and validator RSS, 1,024 nodes | 43,704 |

BusyBox `time` reported the highest single-process RSS in each timed
workload over three runs. The last two rows sum simultaneous
`/proc/PID/status` samples from separate runs. Sampling can miss peaks.
These are emulator measurements for the listed synthetic workloads.
[Linux RSS accounting](https://man7.org/linux/man-pages/man2/getrusage.2.html)

Publication, stale cache fallback, and rollback passed on the ext4 test
disk. The lab uses a Debian kernel and the upstream musl sing-box build.

The v0.1.0 ARM64 binary extracted from the archive built at `34abd9a`
also passed the full smoke test on QEMU 11.2.0 with Linux 4.9.320 and
sing-box 1.13.3. The run covered generation and validation with 4 and
1,024 synthetic nodes, generation rollback, and HTTPS refresh and stale
fallback with a guest-loopback TLS server. Peak RSS for offline generation
was 812 KiB with 4 nodes and 3,676–3,680 KiB with 1,024 nodes.

## Physical device traffic check

The static ARM64 v0.1.0 build ran on KeeneticOS `5.02.C.2.0-1` with kernel
`4.9-ndm-6` and Entware `sing-box-go 1.13.3-2`. For each check, skeen-sub
generated and validated a candidate, then a separate sing-box process
served a loopback SOCKS port with a single VPS outbound.

| VPS profile | Verified result |
|---|---|
| VLESS over TCP with REALITY | HTTPS returned the expected VPS egress IP |
| VLESS over gRPC with TLS | HTTPS returned the expected VPS egress IP |
| Hysteria2 over QUIC with TLS on two VPSs | Both HTTPS requests returned the expected VPS egress IP |

Both VLESS profiles used the `firefox` uTLS fingerprint. The check used
private profiles from the operator's own VPSs. The running service retained
its PID, and the isolated processes and temporary directory were removed.
Provider subscription formats require separate verification.
