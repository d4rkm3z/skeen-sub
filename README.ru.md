# skeen-sub

[English](README.md) · **Русский** · [简体中文](README.zh-CN.md)

[![CI](https://github.com/d4rkm3z/skeen-sub/actions/workflows/ci.yml/badge.svg)](https://github.com/d4rkm3z/skeen-sub/actions/workflows/ci.yml)

Самостоятельная утилита на Rust для управления подписками [sing-box](https://github.com/SagerNet/sing-box) на роутерах и Linux-серверах.

## Состояние проекта

В текущей сборке работают `--help` и `--version`. Обработка подписок запланирована.

## Планы

- Импортировать ссылки на прокси и подписки в Base64 от нескольких провайдеров.
- Формировать группы выходов sing-box с сохранением локальных правил маршрутизации и DNS.
- При ошибке обновления сохранять последние рабочие данные каждого провайдера.
- Поддержать запуск по расписанию и опциональную интеграцию со [SKeen](https://github.com/jinndi/SKeen) на роутерах Keenetic.

## Сборка и проверка

Понадобится стабильная версия Rust с Cargo, rustfmt и Clippy.

```sh
cargo run --locked -- --help
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
```

Храни личные конфигурации в каталоге `local/`, который Git игнорирует. В тестах и обсуждениях используй вымышленные ссылки и учётные данные.

## Лицензия

[MIT](LICENSE)
