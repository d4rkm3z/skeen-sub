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
