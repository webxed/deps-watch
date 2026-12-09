# STATE: deps-watch-rs (2026-12-09)

## Цель
Сканер устаревших/уязвимых зависимостей (9 экосистем) как один Rust-бинарь с
CLI+MCP. Линия 1.63.0: встроенный agent skill, чтобы CLI работал без MCP-клиента.

## Текущая фаза
HEAD `ba39ffe` feat: add the deps-watch skill command, ветка `main` (ahead 1), версия 1.63.0.
- `deps-watch skill` печатает вкомпилированный `skill/SKILL.md` (`src/skill.rs`,
  `include_str!`), вывод нормализован к LF; `--help`/`EXAMPLES` обновлены.
- Артефакты релиза кладут `skill/` рядом с бинарём (обе секции `release.yml`).
- README (en/ru): раздел «Agent skill»; CHANGELOG 1.63.0; `Cargo.toml`/lock → 1.63.0.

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

## Следующий шаг
1. `git push origin main` (ahead 1: `ba39ffe`) — по команде.
2. Релиз 1.63.0: `git tag -a v1.63.0 -m v1.63.0` + push тега — по команде.
3. Полный демо-снапшот: `bash demo/demo.sh --no-clone`.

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
