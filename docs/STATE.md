# STATE: deps-watch-rs (2026-12-10)
- Сделано: 1.88.0 — policy-гейты в `.deps-watch.toml`; 1.87.0 — `watch` (`--jsonl`/`--webhook`); 1.86.0 — `--format openvex`; 1.85.0 — `plan`.
- HEAD: `4169fa3` (`feat: add policy gates to config`); рабочее дерево чисто, ветка `main`.
- Проверено: fmt / clippy `-D warnings` / 406 lib-тестов + integration (27 cli) / `doc` — зелёные.
- Следующий шаг: OpenTelemetry-метрики либо алгоритмы ускорения (priority-by-risk, work-stealing, token bucket, negative cache).
