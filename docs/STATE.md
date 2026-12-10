# STATE: deps-watch-rs (2026-12-10)

## Цель
Сканер устаревших/уязвимых зависимостей (9 экосистем) как один Rust-бинарь с
CLI+MCP. Линия 1.63.0: встроенный agent skill, чтобы CLI работал без MCP-клиента.

## Текущая фаза
HEAD `f86283d` docs: update STATE, ветка `main` синхронизирована с `origin/main`, версия 1.63.0.
- `deps-watch skill` печатает вкомпилированный `skill/SKILL.md` (`src/skill.rs`,
  `include_str!`), вывод нормализован к LF; `--help`/`EXAMPLES` обновлены.
- Артефакты релиза кладут `skill/` рядом с бинарём (обе секции `release.yml`).
- README (en/ru): раздел «Agent skill»; CHANGELOG 1.63.0; `Cargo.toml`/lock → 1.63.0.
- Релиз `v1.63.0` выпущен: GitHub Release (6 ассетов) + crates.io; обе системные
  копии (`~/.cargo/bin`, `~/bin/deps-watch`) обновлены до 1.63.0.
- `main` запушен в origin после обновления STATE; рабочее дерево чистое.

## Принятые решения
- SKILL.md вкомпилирован в бинарь — документ всегда совпадает с версией.
- `print()` нормализует CRLF→LF — вывод не зависит от eol-чекаута.
- Имя Gradle-каталога — из `settings.gradle(.kts)`; имя из файла только fallback.
- BOM-managed и dynamic-версии пропускаются.
- `--fail-on-severity` принимает `low|moderate|high|critical`; waived findings гейт не валят.

## Проверено
- `scripts/test.ps1` (fmt, clippy `-D warnings`, тесты, rustdoc) → exit 0.
- `cargo test --test cli` → 17 passed, 0 failed.
- `cargo run -- skill | head` → YAML-frontmatter, `name: deps-watch`.
- `cargo run -- --help | grep skill` → подкоманда в USAGE и EXAMPLES.
- Ключи отчёта, коды выхода 0/1/2/3/4 и форматы сверены с `src/main.rs`.
- Релизный workflow `run 48300644773` → success (4 билда, crates.io, GitHub Release).
- `cargo install deps-watch --locked --force` → installed 1.63.0 (ring через clang-cl).
- `deps-watch --version` из PATH и `~/.cargo/bin` → 1.63.0; `deps-watch skill` работает.

## Следующий шаг
1. При желании почистить старые бэкапы `deps-watch.exe.old-1.60.0` в `~/.cargo/bin`.
2. Полный демо-снапшот: `bash demo/demo.sh --no-clone`.
3. Дальнейшие доработки — новая фича-ветка; `1.63.0` закрыта.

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
