# skeen-sub

**English** · [Русский](README.ru.md) · [简体中文](README.zh-CN.md)

[![CI](https://github.com/d4rkm3z/skeen-sub/actions/workflows/ci.yml/badge.svg)](https://github.com/d4rkm3z/skeen-sub/actions/workflows/ci.yml)

A standalone Rust CLI for managing [sing-box](https://github.com/SagerNet/sing-box) subscriptions on routers and Linux hosts.

## Development status

The current build supports `--help` and `--version`. Subscription processing is planned.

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
