# STATE: deps-watch-rs (2026-12-10)

## Цель
Сканер устаревших/уязвимых зависимостей (9 экосистем) как один Rust-бинарь с
CLI+MCP. Линия 1.65.0: single-flight (1.64.0) и условный HTTP-кэш с ETag/Last-Modified
(1.65.0) — этап 1 плана «ускорение».

## Текущая фаза
Версия 1.65.0 (фича не закоммичена).
- `src/flight.rs` (1.64.0) — `Coalescer<V>`: один in-flight запрос на ключ; используется
  в `registry::query` и `changelog::fetch`.
- `src/http_cache.rs` (1.65.0) — тела GET с валидаторами на диске; `http::https_get_addr`
  и plain-HTTP ветка `http::get_url` шлют `If-None-Match`/`If-Modified-Since` и отвечают
  на `304` из кэша. Без валидаторов тело не хранится; свежесть даёт только ревалидация.
  Кэп: 256 URL / 32 MiB (16 MiB на тело), запись > 7 дней выкидывается.
  Жизненный цикл как у остальных кэшей: `<cache-dir>/http-cache.json`, `--no-cache` отключает.
- `Cargo.toml`/lock → 1.65.0; CHANGELOG 1.65.0; `pub mod http_cache`, init/save в main/MCP.
- `docs/PLAN.md`: пункты single-flight и ETag отмечены выполненными.

## Принятые решения
- Условный кэш не имеет собственного окна свежести: тело всегда перепроверяется,
  поэтому кэш не добавляет устаревания — только экономит трафик.
- Тела без `ETag`/`Last-Modified` не кэшируются (нечем ревалидировать).
- Коалесинг только in-flight; завершённые результаты остаются за дисковым кэшем.
- Ключ registry-коалесинга включает namespace источника (mirror/public).
- SKILL.md вкомпилирован в бинарь; `print()` нормализует CRLF→LF.
- Имя Gradle-каталога — из `settings.gradle(.kts)`; имя из файла только fallback.
- BOM-managed и dynamic-версии пропускаются.
- `--fail-on-severity`: `low|moderate|high|critical`; waived findings гейт не валят.

## Проверено
- `cargo test` (полный) → exit 0; `cargo clippy --all-targets -- -D warnings` → exit 0;
  `cargo fmt --check` → exit 0; `cargo doc --no-deps` → exit 0.
- E2E: npm-фикстура (react, express), `--cache-ttl 1`, два прогона:
  прогон 1 — 2 полных сохранения с ETag, прогон 2 — 0 сохранений (оба ответа 304),
  JSON-отчёты идентичны.
- E2E: NuGet-реестр отдаёт Last-Modified/ETag — на большом прогоне записано 174 записи.
- crates.io JSON API валидаторов не отдаёт — для него кэш не срабатывает (поведение верное).

## Следующий шаг
1. Закоммитить 1.65.0 (`feat: revalidate cached HTTP bodies with ETag`).
2. Этап 1 плана: batch-планирование registry-запросов и per-host метрики, затем
  `--offline` из этапа 4.
3. При желании почистить старые бэкапы `deps-watch.exe.old-*` в `~/.cargo/bin`.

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
