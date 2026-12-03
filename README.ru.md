# deps-watch (Rust)

Поиск доступных обновлений зависимостей проекта — **без git-операций**.
Один статический бинарник, работает как CLI **и** как MCP-сервер.

## Зачем

Renovate/Dependabot ищут и обновляют зависимости через git (клон, ветка, PR) и
живут в CI. `deps-watch` — наоборот: маленький локальный инструмент, который
читает манифесты проекта, спрашивает публичные реестры о последних версиях и
отдаёт JSON. Дальше JSON скармливается агенту для дайджеста.

## Сборка

```bash
cargo build --release      # бинарник в target/release/deps-watch
```

Нужен Rust 1.85+. Код без `unsafe`.

## Использование

```bash
# текстовый отчёт
deps-watch /path/to/project

# машиночитаемый JSON (для агента)
deps-watch /path/to/project --json

# + ченджлоги для устаревших зависимостей
deps-watch /path/to/project --changelogs

# + уязвимости (OSV.dev / RustSec) для текущих версий
deps-watch /path/to/project --security

# + уязвимости по всему графу lockfile (включая транзитивные)
deps-watch /path/to/project --security --transitive

# исходящий прокси (SOCKS5/SOCKS4a/HTTP/HTTPS) — или HTTPS_PROXY / ALL_PROXY
deps-watch /path/to/project --proxy socks5://user:pass@host:1080

# корпоративный CA для TLS (например, Nexus-мирор за внутренним CA)
deps-watch /path/to/project --ca-cert /etc/ssl/corp-ca.pem

# cargo sparse-мирор (например, Nexus Cargo proxy)
deps-watch /path/to/project --cargo-registry https://nexus.example.com/repository/cargo-proxy/

# автоподхват мироров из инстанса Nexus
deps-watch /path/to/project --nexus https://nexus.example.com

# управление кэшем (включён по умолчанию, TTL 1 час)
deps-watch /path/to/project --cache-ttl 600 --cache-dir /tmp/dw
deps-watch /path/to/project --no-cache

# вывести JSON Schema отчёта
deps-watch schema

# MCP-сервер по stdio (инструмент scan_dependencies)
deps-watch mcp
```

Для каждого обновления отчёт содержит `ecosystem`, `name`, `current`, `latest`,
`bump` (`major`/`minor`/`patch`, с учётом правил `0.x`), `repo` и (опционально)
`changelog`.

## Экосистемы

| Экосистема | Манифесты | Реестр |
|---|---|---|
| Rust | `Cargo.toml` (+ `Cargo.lock`) | crates.io |
| Python | `requirements*.txt`, `pyproject.toml` | PyPI |
| Dart | `pubspec.yaml` | pub.dev |
| Node | `package.json` (+ `package-lock.json`) | npm |
| Go | `go.mod` | proxy.golang.org |
| PHP | `composer.json` (+ `composer.lock`) | Packagist |
| C# / .NET | `*.csproj` (+ `Directory.Packages.props`, `packages.lock.json`) | NuGet |
| Ruby | `Gemfile` (+ `Gemfile.lock`) | RubyGems |
| Java | `pom.xml`, `build.gradle` / `build.gradle.kts` | Maven Central |

## Безопасность

`--security` опрашивает API [OSV.dev](https://osv.dev) по текущей версии каждой
зависимости. OSV агрегирует RustSec (`RUSTSEC-*`), GitHub-адвайзори (`GHSA-*`),
CVE и родные фиды остальных экосистем — один эндпоинт покрывает все восемь
реестров. Найденное попадает в JSON в раздел `security` (`id`, `summary`,
`aliases`, `severity`) с дедупликацией по источникам.

## Прокси и мироры

- `--proxy URL` — исходящий прокси SOCKS5 / SOCKS4a / HTTP / HTTPS (CONNECT) для
  всех HTTPS-запросов; логин/пароль в URL (`socks5://user:pass@host:1080`). Без
  `--proxy` берутся `HTTPS_PROXY`, `ALL_PROXY`, `HTTP_PROXY`.
- `--cargo-registry URL` — cargo-**sparse**-мирор (например, Sonatype Nexus Cargo
  proxy, `sparse+https://…/repository/cargo-proxy/`) вместо API crates.io.
- `--nexus URL` — читает REST API Nexus (`GET /service/rest/v1/repositories`) и
  подхватывает proxy-репозитории как мироры по форматам (npm, PyPI, NuGet,
  RubyGems, Cargo, Go); PyPI — через simple index, Cargo — через sparse index.

## JSON-схема и кэш

- `deps-watch schema` печатает JSON Schema отчёта (`--json`); она же вшита в
  `src/report.schema.json`.
- Ответы реестров кэшируются на диске (по умолчанию `LOCALAPPDATA` / `XDG_CACHE_HOME`,
  либо `--cache-dir DIR`) с TTL 1 час (`--cache-ttl SECS`); `--no-cache` отключает.
  Попадания в кэш помечаются `[cached]` в прогрессе.

## Устройство

- **Без git.** Инструмент никогда не запускает git — только локальные файлы и
  публичные API.
- **Только прямые зависимости**, версии резолвятся из lock-файлов, когда они есть.
- **Малый набор крейтов**: `serde`, `serde_json`, `toml`, `serde_yaml`, `semver`,
  `rustls`, `webpki-roots`. HTTPS — `rustls` + ручной HTTP/1.1, без
  reqwest/hyper/tokio.
- **Параллельные запросы** к реестрам.
- **`#![forbid(unsafe_code)]`**.

## MCP

`deps-watch mcp` говорит на JSON-RPC 2.0 по stdio. Экспортирует инструмент
`scan_dependencies` с аргументами `project` (путь) и `include_changelogs`
(boolean). Подключается в любой MCP-клиент (DSH, Zed, Claude…).

## Авторы

- markovskiy.pavel <webxed@gmail.com>
- DeepSeek 4.1 (соавтор)

## Лицензия

MIT.
