# AGENTS.md

Правила для агентов и разработчиков в этом репозитории. Проектные правила важнее
личных/глобальных.

## Модель версий и ветки

- Публичная линия — `0.x` (сейчас `v0.31.0`). Ветка `0.31.x-fixes`: **только фиксы**,
  патчи `0.31.x` без новых фич.
- Фича-линия — отдельная ветка (сейчас `1.x`): все доработки/фичи.
- Нумерация: каждая завершённая фича — **minor** bump (`0.32.0`, `0.33.0`…).
  `1.0.0` — следующий MAJOR, когда накопятся существенные изменения.
- `git push` / merge — только по явной просьбе.

## Коммиты (§280–288)

- Одна завершённая продуктовая фича = **один отдельный** коммит. Не смешивать
  несвязанные изменения, рефакторинг и форматирование всего проекта.
- Сообщение: `feat: <краткое описание>` — императив, заголовок ≤50 символов, без точки.
  Баг-фиксы: `fix: <...>`, документация: `docs: <...>`.
- Коммит с фичей включает: реализацию, тесты, **bump minor** в `Cargo.toml` и запись
  в `CHANGELOG.md`.

## Сборка и тесты (Windows / MSVC)

Прямой `cargo build` падает на C-коде `ring` (cl.exe, exit 2). Собирать через общий
target основного worktree:

    CARGO_TARGET_DIR="C:/Users/exed/Documents/WibeCoding/deps-watch-rs/target" cargo test

Если смена тулчеейна инвалидирует собранный `ring` (сборка падает на `cl.exe` с
`D8050` / `c1.dll`), поставить LLVM и задать `CC`/`AR` на `clang-cl`/`llvm-lib`
(полные пути или `LLVM\bin` в `PATH`). C-код `ring` тогда собирает `clang-cl`, а
линковка остаётся MSVC.

Перед коммитом: `cargo test` и `cargo clippy --all-targets` — зелёные.

Всё сразу (fmt, clippy с `-D warnings`, тесты, rustdoc): `scripts/test.sh`
(Windows: `scripts\test.cmd` или `scripts/test.ps1`). Добавить release-сборку —
`--release` / `-Release`.

Стенд покрытия по закреплённым SHA (сеть, вручную):

    testbed/fetch.sh
    cargo test --test testbed -- --ignored --nocapture

`TESTBED_STRICT=1` требует все проекты, `TESTBED_ONLINE=1` добавляет запросы к реестрам.

## Заметки

- Без `tokio`/`reqwest`: синхронные потоки + ручной `rustls`/`TcpStream` (`src/http.rs`).
- OSV `querybatch` отдаёт только `id` + `modified`; детали — `GET /v1/vulns/{id}`.
- `docs/` в `.gitignore` — AUDIT/HANDOFF/PLAN локальные, не в git.
