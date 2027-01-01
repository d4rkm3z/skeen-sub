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
