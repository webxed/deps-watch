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

# полная справка / версия
deps-watch --help
deps-watch --version

# MCP-сервер по stdio (инструмент scan_dependencies)
deps-watch mcp

# готовый конфиг MCP-клиента (абсолютный путь к бинарнику)
deps-watch mcp-config                 # Zed (context_servers)
deps-watch mcp-config --target claude # клиенты в стиле Claude (mcpServers)
```

Для каждого обновления отчёт содержит `ecosystem`, `name`, `current`, `latest`,
`bump` (`major`/`minor`/`patch`, с учётом правил `0.x`), `repo` и (опционально)
`changelog`.

## Параметры

| Параметр | Описание |
|---|---|
| `<project>` | Корень проекта (обязателен) |
| `--json` | Машиночитаемый отчёт в stdout; прогресс — в stderr |
| `--changelogs` | Подтянуть ченджлоги для устаревших зависимостей |
| `--security` | Проверить уязвимости OSV.dev для текущих версий |
| `--transitive` | Проверить весь граф lockfile (медленнее) |
| `--timeout SECS` | Таймаут одного запроса, connect+read+write (по умолчанию 20) |
| `--max-time SECS` | Общий дедлайн; остаток работы обрезается (exit 3) |
| `--proxy URL` | Прокси: `socks5://`, `socks4a://`, `http://`, `https://`; логин/пароль в URL |
| `--ca-cert PEM` | Доп. CA-бандл для TLS (корпоративный CA) |
| `--cargo-registry URL` | Cargo sparse-реестр (например, Nexus Cargo proxy) |
| `--nexus URL` | Автоподхват мироров из Nexus |
| `--no-cache` | Отключить дисковый кэш реестров |
| `--cache-ttl SECS` | TTL кэша в секундах, 0 — выключить (по умолчанию 3600) |
| `--cache-dir DIR` | Каталог кэша (по умолчанию — системный) |
| `--quiet`, `-q` | Не печатать прогресс |
| `--help`, `-h` | Полная справка |
| `--version`, `-V` | Версия |

`deps-watch` без аргументов печатает справку; неизвестные флаги и пропущенные
значения выводят подсказку, а не падают.

## Коды выхода

| Код | Значение |
|---|---|
| 0 | успех |
| 1 | часть запросов не удалась (реестр или OSV) |
| 2 | неверные аргументы |
| 3 | сработал дедлайн `--max-time` |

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
CVE и родные фиды остальных экосистем — один эндпоинт покрывает все девять
реестров. Найденное попадает в JSON в раздел `security` (`id`, `summary`,
`aliases`, `severity`) с дедупликацией по источникам. С `--transitive`
проверяется весь граф lockfile; такие находки помечаются `"indirect": true` и
`(transitive)` в тексте. Ошибки OSV считаются в `security_errors` — сбой OSV
никогда не выглядит как «уязвимостей нет».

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
`scan_dependencies` с аргументами `project`, `include_changelogs`,
`include_security`, `include_transitive`.

Быстрая установка: `deps-watch mcp-config --target T` печатает готовый конфиг с
абсолютным путём к текущему бинарнику:

| Цель | Документация |
|---|---|
| `zed` (по умолчанию) | [zed.dev/docs/ai/mcp](https://zed.dev/docs/ai/mcp) |
| `claude` | [modelcontextprotocol.io/quickstart/user](https://modelcontextprotocol.io/quickstart/user) |
| `opencode` | [opencode.ai/docs/mcp-servers](https://opencode.ai/docs/mcp-servers) |
| `vscode` | [code.visualstudio.com/docs/agent-customization/mcp-servers](https://code.visualstudio.com/docs/agent-customization/mcp-servers) |
| `dsh` | [github.com/deepseek-ai/deepseek-harness](https://github.com/deepseek-ai/deepseek-harness) |

Zed (`settings.json`):

```json
{
  "context_servers": {
    "deps-watch": { "command": "/abs/path/to/deps-watch", "args": ["mcp"] }
  }
}
```

Клиенты в стиле Claude (`mcpServers`):

```json
{
  "mcpServers": {
    "deps-watch": { "command": "/abs/path/to/deps-watch", "args": ["mcp"] }
  }
}
```

OpenCode V2 (`opencode.jsonc`):

```json
{
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "servers": {
      "deps-watch": { "type": "local", "command": ["/abs/path/to/deps-watch", "mcp"] }
    }
  }
}
```

VS Code (`.vscode/mcp.json`):

```json
{
  "servers": {
    "deps-watch": { "type": "stdio", "command": "/abs/path/to/deps-watch", "args": ["mcp"] }
  }
}
```

DSH принимает Cordis-патч (YAML), а не JSON — `--target dsh` печатает его:

```yaml
- insert:
    - id: deps-watch-mcp
      name: '@deepseek-ai/dsh-mcp-client'
      config:
        serverName: deps-watch
        transport: stdio
        command: '/abs/path/to/deps-watch'
        args: ['mcp']
        failOnStartupError: true
```

Применить: `dsh web --patch FILE` или влить в `$DSH_HOME/cordis.patch.yml`.

## Авторы

- markovskiy.pavel <webxed@gmail.com>
- DeepSeek 4.1 (соавтор)

## Лицензия

MIT.
