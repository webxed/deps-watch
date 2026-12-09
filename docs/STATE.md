# STATE: deps-watch-rs (2026-12-09)

## Цель
Сканер устаревших/уязвимых зависимостей (9 экосистем) как один Rust-бинарь с
CLI+MCP. Линия 1.62.0: Gradle version catalogs (включая именованные) и первый
публичный релиз 1.x.

## Текущая фаза
HEAD `a315739` docs: correct the changelog cache description, ветка `main` (ahead 1), версия 1.62.0.
- 1.61.0+1.62.0 (`77233f0`, `5bde311`): `*.versions.toml`, `libs.*` / `.plugins` / `.bundles`, Google Maven и Gradle Plugin Portal; имя каталога из `settings.gradle(.kts)`; AUD-001 закрыт.
- Релиз `v1.62.0` (тег на `1f945a1`) выпущен: GitHub Release (6 ассетов) + crates.io; системная установка обновлена до 1.62.0.
- README: ссылка на crates.io и установка через `cargo install deps-watch --locked` (`b70af5c`).
- README: кэш ченджлогов описан верно (`changelog-cache.json`, общий TTL, кэш промахов, `--no-cache` выключает оба кэша) — `a315739`.

## Принятые решения
- Имя каталога — из `settings.gradle(.kts)`; имя из файла только fallback.
- BOM-managed (без версии) и dynamic (`1.+`, диапазоны, `${...}`) пропускаются.
- Демо: строка Signal снята 1.62.0, остальные 10 — снапшот 1.52.0; полное
  обновление отложено владельцем.
- Ченджлоги кэшируются в `changelog-cache.json` с общим TTL (включая промахи) —
  так и описано в README; `--no-cache` выключает оба кэша.

## Проверено
- `scripts/test.ps1 -Release` → exit 0 (fmt, clippy `-D warnings`, тесты, rustdoc).
- `cargo test --all-targets --all-features --locked` → ok (344 lib + интеграционные).
- `cargo clippy --all-targets --all-features --locked -- -D warnings` → чисто.
- Релиз `v1.62.0` (run 48285042896) → success: 4 target builds, GitHub Release,
  crates.io publish.
- `deps-watch --changelogs` на тестовом проекте → содержимого в stdout нет,
  чейнджлог только в `--json` как `outdated[].changelog` (сниппет до 6000 символов).

## Следующий шаг
1. `git push origin main` (ahead 1: `a315739`) — по команде.
2. Полный демо-снапшот всех 11 проектов: `bash demo/demo.sh --no-clone`.
3. Следующий аудит — с коммитов после `d6fe999` (диапазон из `docs/AUDIT.md`).

## Ловушки
- Windows/MSVC: `cargo` запускать с `CARGO_TARGET_DIR=<repo>/target`, иначе
  падает C-код `ring` (`cl.exe`).
- Signal-Android: длинные пути → `git -C <clone> config core.longpaths true`
  перед checkout.
- `scripts/test.cmd` открывает интерактив; использовать
  `powershell -File scripts/test.ps1 -Release`.
- PowerShell из bash: `$_` съедается шеллом — весь `-Command` брать в одинарные
  кавычки, внутри — двойные.
- После правок перечитывать файл: в этой сессии проскакивали опечатки
  (`deps-wwatch`, `-Commannd`, `теем`).
- `docs/` в `.gitignore` (`/docs/`) — коммитить через `git add -f`.
- `cargo install --force` падает с `os error 5`, пока `deps-watch.exe` запущен
  (MCP-серверы редактора) — сначала остановить процессы.

## Проект (опции)
- гейт/проверка: `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test.ps1 -Release`
- язык документов: ru
- особые каталоги: демо `demo/`, клоны `.demo-work/` (git-ignored), локальные `docs/`
