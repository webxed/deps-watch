# STATE: deps-watch-rs (2026-12-10)

## Цель
Сканер устаревших/уязвимых зависимостей (9 экосистем) как один Rust-бинарь с
CLI+MCP. Линия 1.67.0: single-flight (1.64.0), условный HTTP-кэш с ETag/Last-Modified
(1.65.0), host-affine batch-планирование (1.66.0) и per-host AIMD-конкурентность
(1.67.0) — этап 1 плана «ускорение».

## Текущая фаза
Версия 1.67.0 (фича не закоммичена).
- `src/flight.rs` (1.64.0) — `Coalescer<V>`: один in-flight запрос на ключ; используется
  в `registry::query` и `changelog::fetch`.
- `src/http_cache.rs` (1.65.0) — тела GET с валидаторами на диске; `http::https_get_addr`
  и plain-HTTP ветка `http::get_url` шлют `If-None-Match`/`If-Modified-Since` и отвечают
  на `304` из кэша. Без валидаторов тело не хранится; свежесть даёт только ревалидация.
  Кэп: 256 URL / 32 MiB (16 MiB на тело), запись > 7 дней выкидывается.
- `scan::plan_batches` (1.66.0) — registry-запросы группируются по экосистеме и
  раздаются воркерам largest-first; воркер держится одного registry, пока пул шире
  числа экосистем. Один доминирующий registry (типичный Cargo-only проект) всё равно
  делится на весь пул; перекос нагрузки ≤ 1 задачи от `ceil(total / workers)`.
- `http` per-host AIMD-гейт (1.67.0) — не более `limit` in-flight запросов на хост
  (старт 4, `429`/`503` → половина до 1, 8 подряд `2xx` → +1 до 16). Слот берётся
  до `pace` и отпускается сразу по прочтении ответа; работает и при `--host-gap 0`.
- `Cargo.toml`/lock → 1.67.0; CHANGELOG 1.67.0.
- `docs/PLAN.md`: отмечены single-flight, ETag, batch-планирование и adaptive concurrency.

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
- `cargo test` (полный) → exit 0; `cargo clippy --all-targets -- -D warnings` → exit 0;
  `cargo fmt --check` → exit 0.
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

## Следующий шаг
1. Закоммитить 1.67.0 (`feat: cap per-host concurrency with AIMD`).
2. Этап 1: метрики cache/scan (hit ratio, coalesced, batch size, per-host latency).
3. Затем `--offline` из этапа 4.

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
