# STATE: deps-watch-rs (2026-12-10)
- Сделано: 1.91.0 — negative cache (registry 404/410 + OSV «no advisories», TTL); 1.90.0 — token bucket + full-jitter retry; 1.89.0 — `--metrics-format otel` (OTLP/JSON).
- HEAD: `138a89a` (`feat: add negative cache with ttl`); рабочее дерево чистое, ветка `main`.
- Проверено: fmt / clippy `-D warnings` / 417 lib-тестов + integration (27 cli) / `doc` — зелёные.
- Следующий шаг: priority-by-risk планирование, work-stealing батчи, структурный кэш (оставшиеся пункты §«Алгоритмы ускорения»).
