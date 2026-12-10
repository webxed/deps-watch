# deps-watch — план развития

> Локальный документ. В git **не попадает**: `docs/` в `.gitignore`.
>
> Связанный план: [PLAN-FINDINGS.md](PLAN-FINDINGS.md) — finding management по мотивам DefectDojo
> (fingerprint находки, waivers со сроком, дельта-репорт, SARIF/CycloneDX, SLA).

## Текущее состояние (0.29.0)

Единый бинарь `deps-watch` (Rust, edition 2024, `#![forbid(unsafe_code)]`, без tokio/reqwest).

- **9 экосистем**: Rust, Python, Dart, Node, Go, PHP, C#, Ruby, Java.
- **Реестры**: crates.io, PyPI, pub.dev, npm, Go proxy, Packagist, NuGet, RubyGems, Maven Central.
- **Безопасность**: OSV.dev (RUSTSEC / GHSA / CVE / PYSEC / GO / …), `--transitive` — весь lockfile-граф.
- **Карта использования**: `--usage` — ссылки на зависимость в исходниках, пометка `unused`, `impact{files,modules,risk}`.
- **Портфель**: `--portfolio DIR` — прогон по многим проектам, общие deps, union устаревших.
- **Инкрементальность**: `--state FILE` / `--incremental` — пропуск неизменившихся проектов.
- **Nexus**: `--nexus` читает REST API и подхватывает proxy-репозитории (npm / pypi / nuget / rubygems / cargo / go / maven2).
- **Сеть**: per-host keep-alive пул, SOCKS5 (с auth) / SOCKS4a / HTTP / HTTPS CONNECT прокси, `--timeout` / `--max-time`.
- **CI**: прогресс по стадиям в stderr, коды выхода 0/1/2/3, `--quiet`.
- **Пайплайн**: `--json` + JSON Schema (`deps-watch schema`, вшита в `src/report.schema.json`).
- **Кэш**: дисковый TTL-кэш ответов реестров (`--cache-ttl` / `--cache-dir` / `--no-cache`), в CLI и MCP.
- **MCP**: `deps-watch mcp` (tool `scan_dependencies`; args `project`, `include_changelogs`, `include_security`, `include_transitive`, `include_usage`, `timeout_secs`, `max_time_secs`); пул воркеров, per-call таймауты.
- **Интеграции**: `mcp-config --target zed|claude|opencode|vscode|codex|dsh`.
- **Тесты**: 95 (81 unit + 14 CLI).

## Roadmap

- [x] **1. Usage map (идея CodeGraph: references)** — сделано в 0.22.0.
  - `src/usage.rs`: лексический разбор импортов (`use` / `import` / `require` /
    строковые спецификаторы) по 8 экосистемам; Java намеренно пропускается.
  - Флаг `--usage`; в JSON — `usage{references,files,unused}` в каждой записи
    `outdated` + корневой массив `unused[]` (кандидаты на удаление).
  - В тексте: `(used in N file(s))` / `(unused)`, секция `UNUSED`, счётчик в шапке.
  - Крейты матчатся в обоих написаниях (`webpki-roots` → `webpki_roots`);
    `target/`, `node_modules/`, `vendor/` и прочие артефакты пропускаются.
  - Лимиты: 20 000 файлов, 1 MiB на файл, 64 MiB суммарно.
  - Тесты: `usage::tests::*` (5) + CLI-тест на `--usage`.
  - Дальше можно: учитывать `cfg(test)`/dev-dependencies отдельно, кэшировать
    карту между запусками.

- [x] **2. Portfolio (идея CodeGraph: graph)** — сделано в 0.23.0.
  - `--portfolio DIR`: поиск корней проектов (до 5 уровней, ≤200 проектов,
    служебные каталоги пропускаются) и общий прогон по всем.
  - JSON: `{projects[], shared[], outdated[]}` — счётчики по проектам, версии
    общих зависимостей с проектами, union устаревших с разбивкой.
  - Текст: сводка по проектам + секции `outdated across the portfolio` и
    `shared dependencies`; флаги `HAS-UNUSED` / `TIMED OUT`.
  - Тесты: `portfolio::tests::*` (3) + CLI-тест на `--portfolio` (текст и JSON).
  - Дальше можно: `--projects <file>` со списком путей, фильтр по экосистеме.

- [x] **3. Incremental scan** — сделано в 0.25.0.
  - `src/state.rs`: файл состояния `{format, entries{path: {key, report}}}`,
    отпечаток = манифесты + lock-файлы (+ исходники при `--usage`).
  - Ключ включает подпись опций (`security`/`transitive`/`usage`/`changelogs` +
    версия), поэтому переключение флага не переиспользует «куцый» отчёт.
  - Флаги: `--state FILE`, `--incremental` (файл в кэш-каталоге).
  - `scan::report_from_json` восстанавливает отчёт; битый/чужой файл
    игнорируется, запись атомарная (temp + rename).
  - Замер: холодный прогон 2.83 с → тёплый 0.01 с.
  - Тесты: `state::tests::*` (4) + CLI-тест (reuse + инвалидация).

- [x] **4. Impact analysis** — сделано в 0.24.0.
  - `usage::Impact::new(usage, breaking)` → `{files, modules, risk}`.
  - `risk`: `high` (ломающий bump + 3+ файла), `medium` (ломающий bump или 5+
    файлов), `low` иначе.
  - В JSON — `impact{files,modules,risk}` у каждой записи `outdated` (только
    при `--usage` и не для `unused`); в тексте помечается только `high`.
  - Тесты: `usage::tests::impact_ranks_by_bump_and_fan_in` + проверки в
    `scan::tests::report_json_and_text`.

- [x] **5. Release** — выпущены v0.18.0, v0.19.0, v0.20.0 (6 платформ каждая).
  - `release.yml` перестроен после аудита №4: macOS не блокирует публикацию,
    `release-macos` идёт после `release` (без гонки и частичных релизов).
  - Правило прежнее: тег и пуш — только по явной команде.

## Кандидаты

- **`deps-watch skill`** — печатает встроенный `SKILL.md` (по образцу `cargo
  anneal skill`), чтобы агент звал CLI и не держал MCP-сервер; логично рядом с
  `mcp-config`. Оценка: ~160–190 строк, из них кода ~50 — `skill/SKILL.md`
  (90–130 строк markdown), `src/skill.rs` (`include_str!` + печать, ~15),
  ветка `"skill"` в `main.rs` и строка в `HELP` (~10), один CLI-тест в
  `tests/cli.rs` (exit 0 + frontmatter + ключевые флаги, ~25), раздел в
  `README.md` / `README.ru.md` (~12+12), минор 1.63.0 и запись в CHANGELOG.
  Бонус: добавить `skill/` в пакетирование релиза (`release.yml`). Риск —
  дублирование README: SKILL.md держать коротким и ссылаться на README.
- MCP-prompt `deps_digest` (`prompts/list` / `prompts/get`) — готовый сценарий
  «просканируй и оформи дайджест» для Zed/Claude.
- `--proxy-except <hosts>` — bypass-лист для прокси.
- `--outline` — компактный вывод под агента.
- `build.sbt` (Gradle version catalogs уже закрыты в 1.61.0/1.62.0).
- Нечёткое сопоставление имён в usage (реэкспорты, `use x as y`, type-only
  imports).

### Закрыто (было в этом списке)

- Кэш отрицательных ответов — есть в `src/cache.rs` (`put(..., None)`).
- `--fail-on <level>` — реализовано как `--fail-on-new`, `--fail-on-severity`,
  `--fail-on-audit` (exit 4).
- SARIF / SBOM — `--format sarif|cyclonedx` (+ `html`, `markdown`, `github`,
  `junit`, `--sbom-diff`).
- Gradle version catalogs — 1.61.0 / 1.62.0.

## Дорожная карта 1.x → 2.0

### Принцип разделения

`1.x` сохраняет основной контракт проекта: один статический бинарь, синхронные CLI и MCP,
сканирование без изменения git и совместимость текущих JSON-отчётов. В `1.x` попадают
улучшения, которые можно добавить новыми флагами, полями, форматами или MCP tools без
обязательного перехода на новый runtime или новую модель хранения.

`2.0` предназначена для изменений, которые затрагивают протокол взаимодействия, жизненный
цикл процесса, семантику результатов или требуют несовместимой миграции конфигурации.
Переход к 2.0 нужен только при подтверждённой потребности, а не ради технической
перестройки.

### 1.x — следующий цикл фич

#### Этап 1. Ускорение сетевого сканирования

- [x] Дедупликация запросов в рамках одного scan —— уже была: `manifest::scan` дедупит
  `(ecosystem, name)`, `security_targets` и `metadata_targets` — свои ключи.
- [x] **Single-flight** для одинаковых одновременных запросов — `src/flight.rs`, 1.64.0;
  используется в `registry::query` и `changelog::fetch`.
- [x] Batch-планирование registry-запросов — `scan::plan_batches`, 1.66.0: запросы
  группируются по экосистеме, воркер держится одного registry, один доминирующий
  registry делится на весь пул; при `lookups ≥ workers` пустых воркеров нет.
- [x] HTTP-кэш с `ETag` / `Last-Modified` и обработкой `304 Not Modified` —
  `src/http_cache.rs`, 1.65.0 (условные GET в `http::https_get_addr` и `http::get_url`).
- [x] Per-host adaptive concurrency — `http` (1.67.0): per-host in-flight cap с AIMD
  (старт 4, `429`/`503` делит пополам до 1, 8 подряд `2xx` возвращают +1 до 16);
  слот берётся до pace и освобождается сразу после ответа.
- [x] Метрики cache hit ratio, coalesced requests, batch size и per-host latency —
  `metrics` (1.68.0): счётчики `deps_watch_http_requests_total`,
  `_revalidated_total`, `_body_cache_hits_total`, `lookup_coalesced_total`,
  `lookup_registry_cache_hits_total`, `http_body_bytes_total`, batch-счётчики
  и per-host `requests_by_host_total` / `request_micros_by_host_total` в
  Prometheus-экспозиции.

**Критерий готовности:** холодный scan не становится медленнее, тёплый portfolio scan
делает заметно меньше сетевых запросов, а публичные registry не получают лишнюю нагрузку.

#### Этап 2. Надёжность security-результата

- [x] Явно разделить состояния `safe`, `unknown`, `skipped` и `truncated`.
  → `security_summary` в отчёте (1.69.0).
- [x] Добавить `--fail-on-unknown` и понятную политику для частично завершённых проверок.
  → `--fail-on-unknown` (exit 4), 1.69.0.
- [x] Показывать usage-контекст для advisory (прямые deps, `--usage`) → 1.70.0.
- [x] Показывать dependency path (цепочку direct → transitive) для advisory → 1.71.0.
- [x] Добавить объяснимый risk score: severity, direct/transitive, usage, наличие fix,
  возраст finding и доступность production-кода → `risk` на каждой находке, 1.72.0.
- [x] Добавить provenance: registry/source, смена источника относительно baseline и
  checksum/идентификатор пакета, где он доступен → `provenance` на Cargo-находках,
  `changed` к baseline, 1.73.0.

**Критерий готовности:** недоступный OSV или registry никогда не выглядит как отсутствие
уязвимостей; каждый высокий risk score объясняется набором факторов.

#### Этап 3. Agent-first MCP workflow

- [x] MCP cancellation и progress notifications для долгих scan. → 1.77.0
  `scan::Options` получил `cancel`/`progress`; `notifications/cancelled` и
  `notifications/progress` работают через `_meta.progressToken`.
- [x] Structured content: краткий текст плюс структурированный JSON без необходимости
  парсить текстовый ответ. → 1.76.0
- [x] Временные MCP resources для результатов scan:
  `deps-watch://scan/{id}/report`, `/findings` и `/dependency/{index}`. → 1.78.0
- [x] Tools `compare_baseline` и `explain_finding` → 1.75.0.
- [x] Tools `portfolio_scan` и `dependency_impact` → 1.79.0. `portfolio_scan`
  агрегирует прогон по каталогу проектов; `dependency_impact` показывает
  ссылки/файлы/модули и грубый риск для апгрейда одной зависимости.
- [x] MCP prompt `deps_digest` для готового сценария дайджеста. → 1.74.0

**Критерий готовности:** агент может запустить большой scan, наблюдать прогресс,
отменить его и читать только нужную часть результата.

#### Этап 4. Offline и воспроизводимость

- [x] `--offline`: использовать только локальный кэш и явно отмечать stale/unknown. → 1.80.0
- [x] `cache export` / `cache import` для air-gapped CI и переноса снапшотов. → 1.81.0
- [x] `--record` / `replay` для воспроизведения сетевых ответов в тестах и диагностике. → 1.82.0
- [x] Режим `--metadata-only` для trace без сохранения чувствительных тел ответов. → 1.83.0
- [x] `config explain`: показать итоговые настройки и источник каждого значения. → 1.84.0

**Критерий готовности:** scan можно повторить без сети, а сетевой сбой можно локально
воспроизвести без доступа к исходной инфраструктуре.

### 1.x — дополнительные фичи после основных этапов

- [x] `plan`: рекомендованный порядок обновлений с учётом semver, risk и dependency graph. → 1.85.0
- [x] `watch`: периодический scan с snapshot, delta и webhook/JSONL-уведомлениями. → 1.87.0 (`watch`, `--jsonl`/`--webhook`).
- [ ] CI/PR metadata без изменения git: changed manifests, annotations и Markdown summary.
- [x] OpenVEX/CSAF экспорт для фиксации `not_affected` и risk acceptance. → 1.86.0 (`--format openvex`, OpenVEX 0.2.0; waiver → `not_affected`).
- [x] Официальная policy-конфигурация в `.deps-watch.toml`. → 1.88.0 (`fail_on_severity`/`fail_on_new`/`fail_on_audit`/`fail_on_unknown` как дефолты гейтов).
- [x] OpenTelemetry-метрики поверх уже существующего Prometheus exposition. → 1.89.0 (`--metrics-format otel` → OTLP/JSON с теми же series).

#### Алгоритмы ускорения и качества (кандидаты 1.x)

Всё ниже включается флагом, полем отчёта или внутренней эвристикой и не ломает
JSON/CLI/MCP, поэтому остаётся в 1.x.

- [ ] **Приоритетное планирование по риску.** Сначала security-запросы и зависимости
  с известными advisories, затем metadata. При срабатывании `--deadline` отчёт
  сохраняет самые важные находки, а не первые по алфавиту; статическое
  batch-планирование заменяется priority queue с сохранением host-affinity.
- [ ] **Динамические батчи / work-stealing.** Воркер, закончивший батч, берёт
  следующий элемент из общей очереди (host-affinity сохраняется), чтобы медленный
  registry не оставлял соседей без работы. Метрика `idle_worker_micros`.
- [x] **Token bucket + jitter вместо фиксированного gap.** Сглаженный rate-limit на
  хост (burst + refill) и full-jitter backoff для retry; поверх текущего AIMD-гейта,
  без нового обязательного флага. → 1.90.0 (token bucket + full jitter в `http.rs`).
- [ ] **Структурный кэш с разбором один раз.** Рядом с телом хранить разобранный
  результат (latest version, advisories), а не только сырой JSON: warm scan не
  парсит заново и не зависит от точного формата registry-ответа.
- [x] **Negative cache с TTL.** Запоминать `404/410` и «advisories не найдены» на
  короткий TTL, чтобы повторные portfolio scan не дёргали те же несуществующие
  пакеты. → 1.91.0 (`negative.rs`; registry 404/410 + OSV «no advisories»).
- [ ] **Streaming-ответы с ранним лимитом.** Читать тело чанками и обрывать по
  размеру/типу до того, как оно целиком окажется в памяти; снижает пиковую память
  на больших mirrors.
- [ ] **Дедупликация по всему отчёту.** Один advisory по нескольким путям
  dependency graph схлопывается в одну находку с несколькими путями (расширяет
  dependency path из 1.71.0).
- [ ] **Инкрементальный scan по хешу входа.** Fingerprint манифестов + версии
  инструмента; неизменённый проект переиспользует прошлый отчёт и лишь
  ревалидирует истёкший кэш.

#### Кандидаты, которые лучше отнести к 2.0

- [ ] **Межпроцессный single-flight и общий кэш** через локальный daemon/IPC:
  сейчас coalescing живёт внутри процесса, а MCP может запускать несколько scan.
  Требует lifecycle 2.0-A, поэтому не 1.x.
- [ ] **Потоковая выдача findings** (progress + partial results) в MCP/CLI: нужен
  новый protocol contract (2.0-B), иначе ломается текущий request/response.
- [ ] **Распределённый scan** (координатор + воркеры по версионированному
  протоколу) для очень больших portfolio: новая сетевая топология и trust model.
- [ ] **HTTP/2 multiplexing и единый connection manager** — уже 2.0-D; ценность
  появляется только после измерений на 1.x-алгоритмах.

> Правило выбора: если улучшение можно включить флагом/полем и старый клиент
> продолжает работать — это 1.x; если меняется lifecycle, протокол или семантика
> отчёта — это 2.0.

### 2.0 — изменения, оправдывающие major-версию

#### 2.0-A. Долгоживущий локальный daemon

- [ ] Общий процесс для CLI и MCP с shared HTTP connection pools, cache и расписанием.
- [ ] IPC-протокол: Unix socket на Unix и named pipe на Windows.
- [ ] Управление scan jobs: submit, progress, cancel, status, fetch result.
- [ ] Ограничение памяти, TTL результатов и восстановление после перезапуска.

Это 2.0, потому что меняется модель запуска: вместо одного запроса появляется
долгоживущий сервис и новый lifecycle/API.

#### 2.0-B. MCP protocol v2

- [ ] Версионируемый protocol envelope и capability negotiation.
- [ ] Job-oriented API для больших portfolio scan.
- [ ] Structured resources с pagination и TTL.
- [ ] Совместимость со старым MCP API через отдельный compatibility layer.

Это 2.0, если текущая модель request/response больше не может выразить отмену,
прогресс и потоковую выдачу результатов без ломки клиентов.

#### 2.0-C. Новая модель данных отчёта

- [ ] Формальная модель `Finding`, `Evidence`, `Verification`, `Triage`, `Risk` и
  `Provenance` вместо набора исторически добавленных полей.
- [ ] Версионирование schema с миграцией и явным `report_version`.
- [ ] Унификация finding identity, baseline, VEX/CSAF и SLA.
- [ ] Возможность безопасно добавлять новые статусы и источники без перегрузки старых
  полей.

Это 2.0, если новая модель требует несовместимой JSON Schema или меняет смысл
существующих полей/exit codes.

#### 2.0-D. Опциональный высокопроизводительный transport layer

- [ ] HTTP/2 или другой multiplexed transport после измерений.
- [ ] Централизованный connection manager для registry и mirror.
- [ ] Пересмотр TLS/proxy abstraction только при подтверждённом bottleneck.

Не начинать с этого этапа: single-flight, conditional cache, batching и adaptive
concurrency должны быть реализованы и измерены раньше.

### Что сознательно не включать в 1.x/2.0 без отдельного решения

- Автоматическое изменение manifest/lockfile и commit/branch workflow: это нарушит
  основной контракт «без изменения git» и приблизит проект к Renovate/Dependabot.
- Полный универсальный dependency resolver для всех девяти экосистем: сначала нужен
  ограниченный `plan` с честной маркировкой рекомендаций.
- Полноценная exploitability-антиципация: usage-анализ остаётся эвристикой и не должен
  называться доказательством отсутствия exploitability.
