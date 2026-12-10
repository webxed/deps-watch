# STATE: deps-watch-rs (2026-12-10)

## Цель
Сканер устаревших/уязвимых зависимостей (9 экосистем) как один Rust-бинарь с
CLI+MCP. Линия 1.64.0: single-flight коалесинг сетевых запросов (этап 1 плана — ускорение).

## Текущая фаза
Рабочее дерево на версии 1.64.0 (фича не закоммичена).
- `src/flight.rs` — generic `Coalescer<V>`: один in-flight запрос на ключ, остальные
  потоки ждут и делят результат; завершённый ключ забывается (in-flight only).
  Паника лидера помечает слот `Aborted`, ожидающие переопрашивают — без вечного зависания.
- `registry::query` коалесит по `(source, ecosystem, name)`; `changelog::fetch` — по репозиторию.
  Внутри проекта `manifest::scan` уже дедупит `(ecosystem, name)`, поэтому коалесинг
  схлопывает реальные всплески: пул MCP-воркеров и общие GitHub-репозитории changelogs.
- `Cargo.toml`/lock → 1.64.0; CHANGELOG 1.64.0; `pub mod flight` в `src/lib.rs`.
- `docs/PLAN.md`: дорожная карта 1.x→2.0; этапы 1 (single-flight) частично закрыт.

## Принятые решения
- Коалесинг имеет смысл только как in-flight; завершённые результаты остаются за дисковым кэшем.
- Ключ registry-коалесинга включает namespace источника, чтобы mirror и public не делили слот.
- SKILL.md вкомпилирован в бинарь — документ всегда совпадает с версией.
- `print()` нормализует CRLF→LF — вывод не зависит от eol-чекаута.
- Имя Gradle-каталога — из `settings.gradle(.kts)`; имя из файла только fallback.
- BOM-managed и dynamic-версии пропускаются.
- `--fail-on-severity` принимает `low|moderate|high|critical`; waived findings гейт не валят.

## Проверено
- `cargo test --lib flight` → 4 passed (sequential, distinct keys, follower waits, panic recovery).
- `cargo test` (полный набор) → exit 0.
- `cargo clippy --all-targets -- -D warnings` → exit 0.
- `cargo fmt --check` → exit 0; `cargo doc --no-deps` → exit 0.

## Следующий шаг
1. Закоммитить фичу 1.64.0 (реализация + тесты + bump + CHANGELOG) при явной команде.
2. Этап 1 плана: HTTP-кэш с `ETag`/`Last-Modified`, затем batch-планирование.
3. При желании — почистить `deps-watch.exe.old-1.60.0` в `~/.cargo/bin`.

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
