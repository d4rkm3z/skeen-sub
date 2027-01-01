# skeen-sub

[English](README.md) · [Русский](README.ru.md) · **简体中文**

[![CI](https://github.com/d4rkm3z/skeen-sub/actions/workflows/ci.yml/badge.svg)](https://github.com/d4rkm3z/skeen-sub/actions/workflows/ci.yml)

用 Rust 编写的独立命令行工具，用于在路由器和 Linux 主机上管理 [sing-box](https://github.com/SagerNet/sing-box) 订阅。

## 开发进度

当前版本支持 `--help` 和 `--version`。订阅处理功能仍在规划中。

## 开发计划

- 从多个服务商导入代理链接和 Base64 编码的订阅。
- 生成 sing-box 出站组，保留本地路由规则和 DNS 设置。
- 某个服务商的订阅更新失败时，保留该服务商上一次可用的配置。
- 支持定时运行，并可在 Keenetic 路由器上与 [SKeen](https://github.com/jinndi/SKeen) 集成。

## 构建与检查

请使用稳定版 Rust，并安装 Cargo、rustfmt 和 Clippy。

```sh
cargo run --locked -- --help
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
```

请将个人配置保存在 Git 已忽略的 `local/` 目录中。在测试和议题中请使用虚构的链接和凭据。

## 许可证

[MIT](LICENSE)
