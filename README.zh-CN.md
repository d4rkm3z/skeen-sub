# skeen-sub

[English](README.md) · [Русский](README.ru.md) · **简体中文**

[![CI](https://github.com/d4rkm3z/skeen-sub/actions/workflows/ci.yml/badge.svg)](https://github.com/d4rkm3z/skeen-sub/actions/workflows/ci.yml)

用 Rust 编写的独立命令行工具，用于在路由器和 Linux 主机上管理 [sing-box](https://github.com/SagerNet/sing-box) 订阅。

## 版本 0.1.0

[发布与使用指南](docs/release.md) · [变更日志](CHANGELOG.md) ·
[Keenetic KN-1811](docs/keenetic-kn-1811.md)

`generate` 命令可从本地 URI 列表或 Base64 订阅离线生成 sing-box 配置。
它支持 VLESS 的 TCP/Reality、gRPC/TLS 和 WebSocket/TLS，以及使用 TLS 的 Hysteria2。
支持的参数限于[合成示例](tests/fixtures/subscriptions/)中的配置。
VLESS 支持 `chrome` 和 `firefox` uTLS 指纹。
TCP/REALITY 接受显式默认值 `headerType=none`。
同一来源中，连接设置相同的配置只生成一个出站。共享主机和端口的不同配置
具有各自的标签，订阅顺序变化时标签保持稳定。只有一个配置的地址保留原有的
`SOURCE@HOST:PORT` 标签。如果同一地址后来出现多个配置，为选择器显式设置
`default` 时请使用具体配置的生成标签。

```sh
cargo run --locked -- generate tests/fixtures/subscriptions/sing-box-template.json proxy \
  target/example-candidate.json mock-a tests/fixtures/subscriptions/vless-plain.txt \
  mock-b tests/fixtures/subscriptions/vless-base64.txt vps tests/fixtures/subscriptions/vps-mock.txt
sing-box check -c target/example-candidate.json
```

每次运行时请使用新的输出路径。命令将节点追加到指定的 `selector` 或 `urltest`，
保留其现有成员及模板中的路由和 DNS 设置。要将来源分配给多个组，请在来源文件之后
添加 `--bind GROUP SOURCE`。使用显式绑定时，必须包含主组，并让每个来源至少绑定到一组。
每条 URI 都需要指定端口和 `sni`。请将私有输入和生成结果
放在 Git 忽略的 `local/` 目录中。

### 本地状态

在 Unix 上，`update STATE SING_BOX TEMPLATE GROUP SOURCE FILE ... [--bind GROUP SOURCE ...]`
读取本地订阅并在通过 `sing-box check` 后发布配置。请使用独立且私有的状态目录
（如 `local/state`）以及可信的 sing-box 可执行文件。`status STATE` 输出 JSON，
包含相对于状态目录的当前配置路径及每个来源的数据年龄（秒）。
刷新失败时，已接受的快照会标为 `stale`，且不会自动过期。若失败的来源没有快照，
则阻止发布。若所有来源都失败，则保留当前配置。

对于 HTTPS 订阅，在本地来源参数（如果有）之后添加 `--https SOURCE URL_FILE`。
请在 `local/` 下权限为 `600` 的文件中保存单个 HTTPS URL。命令调用 `PATH`
中的 `curl`，验证 TLS，禁用重定向和代理，并将单次请求限制在 15 秒和 1 MiB。
私有 HTTPS 服务器可通过 `--ca-file CA_FILE` 指定受信任的 CA。
JSON 状态包含 `stale` 来源的失败类别。

构建后可用 Python 3、OpenSSL 和 curl 运行本地 HTTPS 测试。
添加 `--sing-box /path/to/sing-box` 可使用真实的 sing-box 验证候选配置。

```sh
python3 -EB tests/https_loopback.py ./target/release/skeen-sub
```

`rollback STATE SING_BOX` 检查上一个已接受的版本，并与当前版本互换。
索引同时切换配置和订阅快照。这些命令管理离线候选配置，配置激活与流量验证另行执行。

后续工作见[待办列表](BACKLOG.md)。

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
