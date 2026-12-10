# STATE: deps-watch-rs (2026-12-10)

## Сводка
- Сделано: 1.80.0 — `--offline`: только локальный кэш, сеть запрещена.
- Версия 1.80.0; `fmt`/`clippy`/384 теста/`doc` — зелёные.
- HEAD: `634df35` (`feat: add offline mode`).
- Этап 4 открыт: `--offline` закрыт (`DEPS_WATCH_OFFLINE` для MCP), stale-кэш
  обслуживается, промах → `unknown`.
- Следующий шаг: `cache export` / `cache import` (1.81.0).

## Цель
Сканер устаревших/уязвимых зависимостей (9 экосистем) как один Rust-бинарь с
CLI+MCP. Линия 1.80.0: этап 1 плана «ускорение» закрыт — single-flight (1.64.0),
условный HTTP-кэш с ETag/Last-Modified (1.65.0), host-affine batch-планирование
(1.66.0), per-host AIMD-конкурентность (1.67.0), метрики (1.68.0), затем
багфиксы аудита AUD-002/003/004 (1.68.1–1.68.3). Этап 2 «надёжность security»
закрыт полностью: явные security-состояния (1.69.0), usage-контекст (1.70.0),
dependency path (1.71.0), объяснимый risk score (1.72.0), provenance (1.73.0).
Этап 3 продолжен: MCP prompt `deps_digest` (1.74.0), tools `compare_baseline`/
`explain_finding` (1.75.0), `structuredContent` (1.76.0), cancellation и progress
notifications (1.77.0), scan results как MCP resources (1.78.0), tools
`portfolio_scan`/`dependency_impact` (1.79.0). Этап 4 открыт: `--offline`
(1.80.0) — сеть опциональна, кэш только, `DEPS_WATCH_OFFLINE` для MCP.

## Текущая фаза
Версия 1.80.0, всё закоммичено (1.64.0 → 1.80.0).
- `src/flight.rs` (1.64.0) — `Coalescer<V>`: один in-flight запрос на ключ; используется
  в `registry::query` и `changelog::fetch`.
- `src/http_cache.rs` (1.65.0) — тела GET с валидаторами на диске; `http::https_get_addr`
  и plain-HTTP ветка `http::get_url` шлют `If-None-Match`/`If-Modified-Since` и отвечают
  на `304` из кэша. Без валидаторов тело не хранится; свежесть даёт только ревалидация.
  Кэп: 256 URL / 32 MiB (16 MiB на тело), запись > 7 дней выкидывается.
- `scan::plan_batches` (1.66.0) — registry-запросы группируются по экосистеме и
  раздаются воркерам largest-first; воркер держится одного registry, пока пул шире
  числа экосистем. Один доминирующий registry (типичный Cargo-only проект) всё равно
  делится на весь пул. При `lookups ≥ workers` пустых воркеров нет (1.68.2);
  иначе перекос ≤ `target + 1`.
- `http` per-host AIMD-гейт (1.67.0, доп. 1.68.1) — не более `limit` in-flight
  запросов на хост (старт 4, `429`/`503` или transport/timeout → половина до 1,
  8 подряд `2xx` → +1 до 16). Слот берётся до `pace` и отпускается сразу по
  прочтении ответа; работает и при `--host-gap 0`.
- `metrics` (1.68.0) — процессные счётчики в Prometheus-экспозиции
  (`--metrics-file`/`--metrics-push`): requests/revalidated/body-cache-hits/
  coalesced/registry-cache-hits/body-bytes, batch-счётчики и per-host
  requests+micros. Отчётные gauges не меняются, у счётчиков нет `project`-метки.
- `SecurityFinding.usage` (1.70.0) — `Option<Usage>` на прямых advisory
  (`--security --usage`): `references`/`files` из usage-скана, `null` для
  transitive и без `--usage`. Текст: `(used in N file(s))` / `(unused)`.
- `scan::SecuritySummary` (1.69.0) — `Report.security_summary: Option<SecuritySummary>`
  с `targets`/`safe`/`vulnerable`/`unknown`/`skipped`/`truncated`. `unknown` —
  упавший lookup, `skipped` — срезанный дедлайном; `safe+vulnerable+unknown+skipped
  == targets`. `to_json` всегда эмитит ключ (`null` без `--security`), схема
  допускает `anyOf:[object,null]`. `main` гейт `--fail-on-unknown` (exit 4) валит
  CI, если остался хоть один `unknown`/`skipped`.
- `SecurityFinding.path` (1.71.0) — `Vec<String>` на транзитивных advisory
  (`--security --transitive`): кратчайшая цепочка от прямой зависимости до
  пакета (ключ `(name, version)`), multi-source BFS по рёбрам `Cargo.lock`.
  Cargo-only, best-effort; прямые/прочие экосистемы — пусто. Текст: ` via a → b`.
- `src/risk.rs` (1.72.0) — `Risk { score, level, factors }` на каждом
  `SecurityFinding`. Сумма именованных вкладов: severity (critical 40 … low 8),
  direct +8 / transitive +4, usage (production +15 / tests +5 / unused +0 / не
  сканировалось +8), наличие fix (нет → +12), возраст advisory (≥365 дн +10 …
  ≥30 +3), число advisories (+2 за каждую сверх первой, до +6). Уровни:
  critical ≥70, high ≥45, medium ≥25, иначе low. `Vuln` теперь хранит первый
  `fixed` (`affected[].ranges[].events[].fixed`) и `published`. Текст:
  ` risk <level> <score>`.
- `SecurityFinding.provenance` (1.73.0) — `Provenance { source, checksum, changed }`
  на cargo-находках из `Cargo.lock` (`manifest::cargo_provenance`): `source`
  нормализуется (`crates.io`/registry URL/`sparse+`/`git <url>`/`local`), `checksum`
  из lock, `changed` — флаг смены `(ecosystem,name,version)` источника против baseline
  (`delta::mark_source_changes`). Cargo-only, `null` без lock или не-cargo. Текст:
  ` (source changed)`.
- `mcp` prompt `deps_digest` (1.74.0) — `prompts/list` отдаёт один prompt с
  аргументами `project` (обязателен) и `focus` (`all`/`security`/`updates`);
  `prompts/get` рендерит сценарий: вызвать `scan_dependencies` с security/transitive/
  usage/changelogs, сгруппировать обновления по bump и находки по `risk`, предложить
  порядок обновлений. Неизвестный prompt/без `project` — ошибка `-32602`;
  `initialize` объявляет capability `prompts`.
- `mcp` tools `compare_baseline`/`explain_finding` (1.75.0) — локальные инструменты
  по сохранённым JSON-отчётам: `compare_baseline` (`current`/`baseline`) возвращает
  `new`/`fixed`/`still_open` дельту (`delta::diff`); `explain_finding`
  (`report`/`package`/опц. `version`) — риск/факторы, advisory (severity/fixed/
  published), usage, path, provenance и `outdated`-запись пакета. Без сети.
- `mcp` structured content (1.76.0) — `scan_dependencies`, `compare_baseline` и
  `explain_finding` добавляют в результат `structuredContent` (тот же JSON, что и
  текстовый блок); текст сохранён для клиентов, игнорирующих поле.
- `mcp` cancellation/progress (1.77.0) — `tools/call` с `_meta.progressToken`
  получает `notifications/progress` (стадии `lookups`/`security`/`changelogs`,
  throttle ~5%); `notifications/cancelled` с `requestId` ставит флаг, scan
  останавливается до следующего сетевого элемента и возвращает `cancelled: true`.
  `scan::Options::{cancel, progress}` доступны и библиотечным вызовам.
- `mcp` scan resources (1.78.0) — `scan_dependencies` добавляет `scan_id` и держит
  последние 8 отчётов в памяти; `resources/list`/`resources/read` отдают
  `deps-watch://scan/{id}/report`, `/findings` и `/dependency/{index}` (индекс в
  массиве `security`), без повторного scan; неизвестный/вытесненный id → `-32002`.
- `mcp` portfolio/impact tools (1.79.0) — `portfolio_scan` оборачивает
  `portfolio::run` (агрегат по проектам + `structuredContent`, honor cancel);
  `dependency_impact` переиспользует `usage::scan`/`Impact` (references/files/
  modules/risk; `unused = null`, если экосистема не матчится или дерево неполное).
  Общий парсер опций `scan_options_from_args` для обоих scan-tools.
- `Cargo.toml`/lock → 1.79.0; CHANGELOG 1.68.1–1.79.0.
- Аудит 2026-12-10 закрыт: `0d1304c` (AUD-002, AIMD на transport errors),
  `5edff1b` (AUD-003, нет пустых воркеров), `085a192` (AUD-004, trim summary +
  6 demo-строк).
- `docs/PLAN.md`: этап 1 закрыт полностью; этап 2 закрыт полностью
  («явные security-состояния», `--fail-on-unknown`, usage-контекст, dependency path,
  risk score, provenance).

## Принятые решения
- Условный кэш не имеет собственного окна свежести: тело всегда перепроверяется,
  поэтому кэш не добавляет устаревания — только экономит трафик.
- Тела без `ETag`/`Last-Modified` не кэшируются (нечем ревалидировать).
- Коалесинг только in-flight; завершённые результаты остаются за дисковым кэшем.
- Ключ registry-коалесинга включает namespace источника (mirror/public).
- Планирование registry-запросов группирует по экосистеме (прокси для хоста):
  внутри одной экосистемы запросы всё равно сериализуются пейсингом, поэтому
  выигрыш — параллельная работа с разными registry, а не больше воркеров на один хост.
- SKILL.md вкомпилирован в бинарь; `print()` нормализует CRLF→LF.
- Имя Gradle-каталога — из `settings.gradle(.kts)`; имя из файла только fallback.
- BOM-managed и dynamic-версии пропускаются.
- `--fail-on-severity`: `low|moderate|high|critical`; waived findings гейт не валят.

## Проверено
- `cargo test --all-targets --all-features --locked` → 383 lib-теста + integration,
  exit 0; `cargo clippy --all-targets --all-features --locked -- -D warnings` → exit 0;
  `cargo fmt --all -- --check` → exit 0; `cargo doc --no-deps` → exit 0.
- 1.68.1: `transport_failure_halves_the_gate_to_one_and_recovers` — лимит делится
  при ошибке, не ниже 1, затем растёт от `2xx`.
- 1.68.2: `no_worker_is_idle_when_lookups_cover_the_pool` — кейс `[4, 1]` /
  4 воркера даёт все непустые батчи без дублей.
- 1.68.3: `advisory_summary_drops_trailing_space` — `summary` обрезается;
  `git diff --check` по demo чистый.
- 1.69.0: `security_summary_is_explicit_in_json_and_text` — JSON roundtrip и
  текст показывают `safe/unknown/skipped/truncated`; schema-тест (`tests/schema.rs`)
  и demo-копия схемы обновлены под новое обязательное поле.
- 1.70.0: `advisory_usage_context_is_rendered_and_roundtrips` — `usage` на
  прямом advisory проходит JSON roundtrip, текст даёт `(used in N file(s))` /
  `(unused)`; схема security-элемента и demo-копия обновлены.
- 1.71.0: `cargo_paths_follow_the_shortest_chain` — BFS myapp→reqwest→h2 даёт
  `reqwest → [reqwest]`, `h2 → [reqwest, h2]`, недостижимый `deep` отсутствует.
  `advisory_usage_context_is_rendered_and_roundtrips` расширен: `path` проходит
  JSON roundtrip и текст печатает ` via reqwest`.
- 1.72.0: `risk.rs` — `critical_reachable_production_finding_scores_high` (73,
  critical), `unused_transitive_finding_stays_low` (24, low),
  `test_only_usage_weighs_less_than_production`, `date_parsing_round_trips_known_days`;
  `security.rs` — `vuln_keeps_fixed_version_and_publish_date`; scan-тест проверяет
  `risk` в JSON/roundtrip и `risk high 65` в тексте.
- 1.73.0: `cargo_provenance_reads_source_and_checksum` (source+checksum из
  `Cargo.lock`, git-источник), `source_change_is_flagged_against_baseline` (флаг
  `changed` при смене источника того же `(eco,name,version)`); scan-тест проверяет
  `provenance` в JSON/roundtrip и ` (source changed)` в тексте.
- 1.74.0: `deps_digest_prompt_lists_and_renders` — `prompts/list` объявляет
  `deps_digest` (аргументы `project`/`focus`), `prompts/get` рендерит проект и focus;
  без `project` и неизвестный prompt — `-32602`;
  `initialize_advertises_tools_and_resources` проверяет capability `prompts`.
- 1.75.0: `report_tools_compare_and_explain` — `tools/list` объявляет новые tools;
  `compare_baseline` на пустом baseline даёт `new=1/still_open=0`; `explain_finding`
  возвращает `risk.level=high`, `vulns[0].fixed`, `path` и `outdated[0].latest`;
  неизвестный пакет — `matched=false`, без аргументов — `isError`.
- 1.76.0: тот же тест проверяет `structuredContent` у `compare_baseline` и
  `explain_finding`; `tool_reports_waivers_delta_and_aging` — у `scan_dependencies`.
- 1.77.0: `progress_notification_has_the_mcp_shape`, `cancelled_scan_returns_a_partial_report`,
  `cancel_flag_is_read`.
- 1.78.0: `scan_resources_expose_report_and_findings` (report/findings читаются по
  `scan_id`, чужой URI → `None`, неизвестный id → `-32002`),
  `resources_list_includes_scan_entries`.
- 1.79.0: `tools_list_declares_portfolio_and_impact`; `dependency_impact_reports_references_and_risk`
  (case-insensitive имя, `references`/`modules`/`risk=medium`); `dependency_impact_flags_an_unknown_package`;
  `portfolio_scan_aggregates_projects` (cancel → 2 проекта без сети).
- 1.67.0: юнит-тесты AIMD-гейта (halving/growth, полный гейт блокирует до
  освобождения слота, рост ограничен сверху) — зелёные.
- 1.66.0: юнит-тесты `plan_batches` (покрытие без потерь/дублей, одна экосистема
  на воркер при широком пуле, балансировка при доминирующем registry, пустой scan,
  zero workers) — зелёные.
- E2E 1.65.0: npm-фикстура (react, express), `--cache-ttl 1`, два прогона:
  прогон 1 — 2 полных сохранения с ETag, прогон 2 — 0 сохранений (оба ответа 304),
  JSON-отчёты идентичны.
- E2E 1.65.0: NuGet-реестр отдаёт Last-Modified/ETag — на большом прогоне записано 174 записи.
- crates.io JSON API валидаторов не отдаёт — для него кэш не срабатывает (поведение верное).
- 1.80.0: `tests/offline.rs` — `https_get_addr` отдаёт закэшированное тело, промах
  и `post_url` дают ошибку с `offline`; plain-HTTP `get_url` тоже читает кэш.
  Тесты сериализованы мьютексом (флаг процессный).

## Следующий шаг
1. Этап 4 плана: `--offline` закрыт (1.80.0); далее `cache export/import`,
   `--record`/replay, `--metadata-only`, `config explain`.
2. Кандидаты 2.0 — из `docs/PLAN.md` (раздел «Кандидаты к 2.0»).

## Ловушки
- Windows/MSVC: `cargo` запускать с `CARGO_TARGET_DIR=<repo>/target`, иначе
  падает C-код `ring` (`cl.exe`).
- Signal-Android: длинные пути → `git -C <clone> config core.longpaths true`.
- `scripts/test.cmd` открывает интерактив; использовать
  `powershell -File scripts/test.ps1 -Release`.
- PowerShell из bash: весь `-Command` в одинарных кавычках, внутри двойные.
- Файлы, записанные на Windows, получают CRLF — нормализовать (`sed -i 's/\r$//'`).
- `docs/` в `.gitignore` (`/docs/`) — коммитить через `git add -f`.
- `cargo install --force` падает с `os error 5`, пока `deps-watch.exe` запущен.

## Проект (опции)
- гейт/проверка: `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test.ps1 -Release`
- язык документов: ru
- особые каталоги: демо `demo/`, клоны `.demo-work/` (git-ignored), локальные `docs/`
