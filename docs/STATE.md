# STATE: deps-watch-rs (2026-12-09)

## Цель
Сканер устаревших/уязвимых зависимостей (9 экосистем) как один Rust-бинарь с
CLI+MCP. Текущая линия — 1.62.0: полная поддержка Gradle version catalogs,
включая явные имена каталогов из `settings.gradle(.kts)`.

## Текущая фаза
HEAD `d6fe999` demo: add Signal-Android project, ветка `main`, версия 1.62.0.
- 1.61.0 (`77233f0`): парсер `*.versions.toml`, резолв `libs.*`,
  `*.plugins` (marker-артефакт) и `*.bundles`; Google Maven, Gradle Plugin
  Portal; `segments_gt` для не-semver Maven-версий.
- 1.62.0 (`5bde311`): `settings.gradle(.kts)` разбирается на
  `create("<name>") { from(files("<path>")) }`; явное имя каталога
  переопределяет filename-derived `catalog_name()`.
- AUD-001 (M) исправлен; `docs/AUDIT.md` указывает на `5bde311`.
- Signal-Android добавлен в демо (`demo/demo.sh`, `demo/demo.ps1`, README) и
  прогнан (`d6fe999`); его отчёты лежат в `demo/reports/kotlin-signal-android/`.

## Принятые решения
- Имя каталога — из `settings.gradle(.kts)`; имя из файла только fallback.
- BOM-managed (без версии) и dynamic (`1.+`, диапазоны, `${...}`) пропускаются:
  нет точной версии для сравнения с реестром.
- Демо: строка Signal снята 1.62.0, остальные 10 — снапшот 1.52.0; полное
  обновление отложено владельцем.

## Проверено
- `scripts/test.ps1 -Release` → exit 0 (fmt, clippy `-D warnings`, тесты, rustdoc).
- `cargo test --all-targets --all-features --locked` → ok (344 lib + интеграционные).
- `cargo clippy --all-targets --all-features --locked -- -D warnings` → чисто.
- Демо Signal-Android (`a9e65a59`) → 174 deps, 116 outdated, 6 vulns, 0 unused,
  1 error (ожидаемый 404 `com.mobilecoin:android-sdk`, приватный репозиторий).

## Следующий шаг
1. Полный демо-снапшот всех 11 проектов (отложено): `bash demo/demo.sh --no-clone`.
2. Следующий аудит — с коммитов после `d6fe999` (диапазон брать из `docs/AUDIT.md`).
3. `git push` ветки `main` — только по явной команде владельца.

## Ловушки
- Windows/MSVC: `cargo` запускать с `CARGO_TARGET_DIR=<repo>/target`, иначе
  падает C-код `ring` (`cl.exe`).
- Signal-Android: длинные пути → `git -C <clone> config core.longpaths true`
  перед checkout.
- `scripts/test.cmd` открывает интерактив; использовать
  `powershell -File scripts/test.ps1 -Release`.
- `clippy -D warnings`: сортировка — `sort_by_key(|a| std::cmp::Reverse(a.0))`.
- `docs/` в `.gitignore` (`/docs/`) — коммитить через `git add -f`.

## Проект (опции)
- гейт/проверка: `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test.ps1 -Release`
- язык документов: ru
- особые каталоги: демо `demo/`, клоны `.demo-work/` (git-ignored), локальные `docs/`
