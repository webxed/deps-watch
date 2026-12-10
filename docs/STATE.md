# STATE: deps-watch-rs (2026-12-10)
- Сделано: 1.86.0 — `--format openvex` (OpenVEX 0.2.0; waiver → `not_affected`, известный фикс → `action_statement`); 1.85.0 — `plan` (порядок обновлений).
- HEAD: `cc814d1` (`feat: add openvex export`); рабочее дерево чисто, ветка `main`.
- Проверено: fmt / clippy `-D warnings` / 403 lib-теста + integration / `doc` — зелёные.
- Следующий шаг: `watch` (периодический scan + snapshot/delta/webhook/JSONL) из 1.x.
