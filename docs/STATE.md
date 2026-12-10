# STATE: deps-watch-rs (2026-12-10)
- Сделано: 1.87.0 — `watch` (интервальный scan, snapshot/delta, `--jsonl`/`--webhook`); 1.86.0 — `--format openvex`; 1.85.0 — `plan`.
- HEAD: `f8a2243` (`feat: add watch loop`); рабочее дерево чисто, ветка `main`.
- Проверено: fmt / clippy `-D warnings` / 406 lib-тестов + integration (27 cli) / `doc` — зелёные.
- Следующий шаг: CI/PR metadata (`changed manifests`) или policy-конфиг в `.deps-watch.toml`; затем OpenTelemetry-метрики.
