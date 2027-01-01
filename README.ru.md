# skeen-sub

[English](README.md) · **Русский** · [简体中文](README.zh-CN.md)

[![CI](https://github.com/d4rkm3z/skeen-sub/actions/workflows/ci.yml/badge.svg)](https://github.com/d4rkm3z/skeen-sub/actions/workflows/ci.yml)

Самостоятельная утилита на Rust для управления подписками [sing-box](https://github.com/SagerNet/sing-box) на роутерах и Linux-серверах.

## Версия 0.1.0

[Сборка релиза и работа с CLI](docs/release.md) · [Список изменений](CHANGELOG.md) ·
[Keenetic KN-1811](docs/keenetic-kn-1811.md)

Команда `generate` собирает конфигурацию sing-box офлайн
из локальных списков URI и Base64. Поддерживаются VLESS с TCP/Reality,
gRPC/TLS и WebSocket/TLS, а также Hysteria2 с TLS. Набор параметров ограничен
профилями из [синтетических примеров](tests/fixtures/subscriptions/).
Для VLESS поддерживаются отпечатки uTLS `chrome` и `firefox`.
TCP/REALITY принимает явное значение по умолчанию `headerType=none`.
В рамках одного источника одинаковые настройки соединения дают один выход.
Разные профили с одним хостом и портом получают отдельные теги, устойчивые
к смене порядка в подписке. Адрес с одним уникальным профилем сохраняет
прежний тег `SOURCE@HOST:PORT`. Если профилей по адресу становится несколько,
для явно заданного `default` в селекторе укажи тег конкретного профиля.

```sh
cargo run --locked -- generate tests/fixtures/subscriptions/sing-box-template.json proxy \
  target/example-candidate.json mock-a tests/fixtures/subscriptions/vless-plain.txt \
  mock-b tests/fixtures/subscriptions/vless-base64.txt vps tests/fixtures/subscriptions/vps-mock.txt
sing-box check -c target/example-candidate.json
```

Каждый раз указывай новый путь для результата. Команда добавляет узлы в
указанный `selector` или `urltest`, сохраняя существующие выходы,
маршрутизацию и DNS из шаблона. Чтобы распределить источники по группам,
после файлов добавь параметры `--bind GROUP SOURCE`. При явных привязках
укажи основную группу и привяжи каждый источник хотя бы к одной группе.
В каждом URI указывай порт и `sni`. Личные исходные файлы и
результаты храни в игнорируемом `local/`.

### Локальное состояние

На Unix команда `update STATE SING_BOX TEMPLATE GROUP SOURCE FILE ... [--bind GROUP SOURCE ...]`
читает локальные подписки и публикует поколение после `sing-box check`.
Укажи отдельный закрытый каталог состояния, например `local/state`, и путь
к доверенному бинарнику sing-box. `status STATE` выводит JSON с путём к
текущему конфигу относительно каталога состояния и возрастом данных в секундах.
При сбое обновления принятый снимок помечается `stale` без срока годности.
Если у недоступного источника нет снимка, публикация блокируется.
Если все источники недоступны, текущее поколение сохраняется.

Для HTTPS укажи `--https SOURCE URL_FILE` после пар с локальными файлами,
если они есть. Храни по одной HTTPS-ссылке в файле под `local/` с правами
`600`. Команда использует `curl` из `PATH`, проверяет TLS, отключает
перенаправления и прокси и ограничивает запрос 15 секундами и 1 МиБ.
Для частного HTTPS-сервера можно указать доверенный CA через
`--ca-file CA_FILE`. JSON-статус показывает категорию сбоя для источника
со статусом `stale`.

Для локального HTTPS-теста после сборки нужны Python 3, OpenSSL и curl.
Чтобы проверить кандидат настоящим sing-box, добавь
`--sing-box /путь/к/sing-box`.

```sh
python3 -EB tests/https_loopback.py ./target/release/skeen-sub
```

`rollback STATE SING_BOX` проверяет предыдущее принятое поколение и меняет
его местами с текущим. Индекс переключает конфиг и снимки подписок вместе.
Эти команды управляют офлайн-кандидатами. Активация конфига и проверка
трафика выполняются отдельно.

Дальнейшие задачи собраны в [бэклоге](BACKLOG.md).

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
