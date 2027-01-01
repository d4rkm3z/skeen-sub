# skeen-sub

**English** · [Русский](README.ru.md) · [简体中文](README.zh-CN.md)

[![CI](https://github.com/d4rkm3z/skeen-sub/actions/workflows/ci.yml/badge.svg)](https://github.com/d4rkm3z/skeen-sub/actions/workflows/ci.yml)

A standalone Rust CLI for managing [sing-box](https://github.com/SagerNet/sing-box) subscriptions on routers and Linux hosts.

## Development status

The experimental `generate` command builds a sing-box candidate offline.
It reads local URI lists or Base64 feeds and supports VLESS with TCP/Reality,
gRPC/TLS or WebSocket/TLS, plus Hysteria2 with TLS. The supported URI parameters
are limited to the profiles in the [synthetic examples](tests/fixtures/subscriptions/).

```sh
cargo run --locked -- generate tests/fixtures/subscriptions/sing-box-template.json proxy \
  target/example-candidate.json mock-a tests/fixtures/subscriptions/vless-plain.txt \
  mock-b tests/fixtures/subscriptions/vless-base64.txt vps tests/fixtures/subscriptions/vps-mock.txt
sing-box check -c target/example-candidate.json
```

Use a new output path each time. The command appends nodes to the named
`selector` or `urltest` and preserves its existing members and the template's
routing and DNS. To distribute sources across several groups, append one or
more `--bind GROUP SOURCE` options after the source files. With bindings,
include the primary group and assign every source to at least one group.
Use an explicit port and `sni` in each URI. Keep private inputs and candidates
under ignored `local/`.

### Local state

On Unix, `update STATE SING_BOX TEMPLATE GROUP SOURCE FILE ... [--bind GROUP SOURCE ...]`
reads local feeds and publishes a generation only after `sing-box check`.
Use a dedicated private state directory, such as `local/state`, and the path
to the trusted sing-box binary. `status STATE` prints JSON with the current
configuration path relative to the state directory and each source's age in seconds.
On refresh failure an accepted feed is reported as `stale` with no expiry.
A failed source without an accepted feed blocks publication. If every source
fails, the current generation is kept.

For HTTPS, add `--https SOURCE URL_FILE` for each remote feed after the
local source pairs, if any. Store one HTTPS URL per file under `local/`
with permissions `600`. The update uses `curl` from `PATH`, checks TLS,
disables redirects and proxies, and limits each request to 15 seconds and
1 MiB. Use `--ca-file CA_FILE` with a trusted CA for a private HTTPS server.
The JSON status reports a failure category for a stale source.

Run the local HTTPS test with Python 3, OpenSSL and curl after building.
Add `--sing-box /path/to/sing-box` to validate the candidate with a real
sing-box binary during the test.

```sh
python3 -EB tests/https_loopback.py ./target/release/skeen-sub
```

`rollback STATE SING_BOX` checks the previous accepted generation and swaps
it with the current one. The index switches the configuration and feed snapshots
together. These commands manage offline candidates. Activating a candidate and
verifying traffic are separate operations.

## Roadmap

- Import proxy links and Base64 subscription feeds from multiple providers.
- Generate sing-box outbound groups while preserving local routing and DNS settings.
- Keep the last working data for each provider when a refresh fails.
- Support scheduled runs and optional integration with [SKeen](https://github.com/jinndi/SKeen) on Keenetic routers.

## Build and check

Use stable Rust with Cargo, rustfmt and Clippy.

```sh
cargo run --locked -- --help
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
```

Keep private configuration in the ignored `local/` directory. Use synthetic URLs and credentials in tests and issues.

## License

[MIT](LICENSE)
