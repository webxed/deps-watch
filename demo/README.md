# Demo: deps-watch against real projects

A reproducible run of `deps-watch` over popular open-source projects — one per
ecosystem, all shallow-cloned from the
[Top-100 by stars](https://github.com/EvanLi/Github-Ranking/blob/master/Top100/Top-100-stars.md)
list so the demo stays about *the tool*, not about cloning history.

Reports live in [`reports/`](reports/): one directory per project plus
portfolio-level output.

## Run it

```bash
# Linux / macOS
./demo/demo.sh

# Windows
pwsh -File demo\demo.ps1
```

Both scripts do the same thing:

1. find the binary (`DEPS_WATCH_BIN`, else `target/release`, else `target/debug`);
2. `git clone --depth 1 --single-branch` each project into `DEMO_WORK`
   (default `.demo-work/`, git-ignored) — **no history is downloaded**;
3. run every mode, writing into `demo/reports/<slug>/`.

Re-run without cloning: `./demo/demo.sh --no-clone` or
`pwsh -File demo\demo.ps1 -NoClone`. To run a slug
subset (the portfolio pass then scopes to the selected clone):
`./demo/demo.sh --only rust-codex` or `pwsh -File demo\demo.ps1 -Only rust-codex`.

Useful knobs: `DEMO_TIMEOUT` (per-run `--max-time`, default 90 s),
`DEMO_WORK` (clone directory), `DEPS_WATCH_BIN` (explicit binary), `DEMO_COOLDOWN` (pause before the portfolio pass, default 60 s), `DEMO_PORTFOLIO_TIMEOUT` (portfolio pass `--max-time`, default 300 s).

## What is exercised

| Mode | Where it lands |
|---|---|
| text report | `report.txt` |
| `--json` (schema-shaped) | `report.json` |
| `--usage` (usage map, `unused`, `impact`) | inside both reports |
| `--security` (OSV.dev advisories) | inside both reports |
| `--transitive` (whole lockfile graph) | `transitive.txt`, only where a lockfile exists |
| `--state` incremental (cold, then warm) | `incremental-cold.txt`, `incremental-warm.txt` |
| `--portfolio` over all clones | `portfolio.txt`, `portfolio.json` |
| `mcp-config --target zed` | `mcp-config-zed.json` |
| `schema`, `--help`, `--version` | `report.schema.json`, `help.txt`, `version.txt` |
| progress/stderr | `progress.txt` (per project) |

`summary.txt` holds the one-line-per-project table and the exact binary version
used, so a later run can be compared against it.

## Projects

| Ecosystem | Project | Why this one |
|---|---|---|
| Rust | [openai/codex](https://github.com/openai/codex) | `Cargo.toml` + `Cargo.lock` |
| Python | [yt-dlp/yt-dlp](https://github.com/yt-dlp/yt-dlp) | `pyproject.toml`, no lockfile |
| JavaScript | [react/react](https://github.com/react/react) | `package.json` + `yarn.lock` |
| TypeScript | [excalidraw/excalidraw](https://github.com/excalidraw/excalidraw) | monorepo with `pnpm-lock.yaml` |
| Go | [ollama/ollama](https://github.com/ollama/ollama) | `go.mod` + `go.sum` |
| Dart | [flutter/flutter](https://github.com/flutter/flutter) | `pubspec.yaml` |
| C# | [microsoft/PowerToys](https://github.com/microsoft/PowerToys) | many `.csproj` files |
| Java | [krahets/hello-algo](https://github.com/krahets/hello-algo) | `pom.xml` under `codes/java` |

Not every ecosystem appears in the Top-100 (there is no PHP, Ruby or C# project
near the top), so the list is a compromise: it covers the languages the ranking
actually offers.

## Notes and limits

- The demo is **read-only**: `deps-watch` never runs git or mutates the clones.
- Clones are shallow,  so `--transitive` sees the lockfile that is committed —
  that is the same data a normal user has.
- Network-dependent modes (`--security`, registry lookups) can fail offline;
  those runs still produce reports with `errors`/`security_errors` counted, which
  is itself part of the demo (the tool never fakes "no vulnerabilities").
- Numbers move over time: a version bump upstream changes `outdated`. The
  reports are a snapshot, dated in `summary.txt`.
