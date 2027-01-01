#!/bin/sh
set -eu

if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
    printf '%s\n' 'Usage: sh scripts/build_release.sh OUTPUT_DIR [TAG]' >&2
    exit 2
fi

root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root"

host=$(rustc -vV | sed -n 's/^host: //p')
linker="$(rustc --print sysroot)/lib/rustlib/$host/bin/rust-lld"
if [ -z "$host" ] || [ ! -x "$linker" ]; then
    printf '%s\n' 'The selected Rust toolchain does not provide rust-lld.' >&2
    exit 1
fi

export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER="$linker"
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER="$linker"
cargo build --locked --release --target-dir target --target aarch64-unknown-linux-musl
cargo build --locked --release --target-dir target --target x86_64-unknown-linux-musl

output_dir=$1
shift
if [ "$#" -eq 1 ]; then
    set -- --tag "$1"
fi
python3 -EB scripts/package_release.py --output-dir "$output_dir" "$@"
