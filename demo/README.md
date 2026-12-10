# Demo: deps-watch against real projects

A reproducible run of `deps-watch` over popular open-source projects spanning
every ecosystem the tool scans, shallow-cloned with no history so the demo stays
about *the tool*.
Most come from the
[Top-100 by stars](https://github.com/EvanLi/Github-Ranking/blob/master/Top100/Top-100-stars.md)
list; PHP and Ruby use the standard repositories the testbed also relies on,
since neither appears near the top of that ranking.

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
| `--format html` (self-contained browser report) | `report.html` |
| `--json` (schema-shaped) | `report.json` |
| `--usage` (usage map, `unused`, `impact`) | inside both reports |
| `--security` (OSV.dev advisories) | inside both reports |
| `--transitive` (whole lockfile graph) | `transitive.txt`, only where a lockfile exists |
| `--state` incremental (cold, then warm) | `incremental-cold.txt`, `incremental-warm.txt` |
| `--audit` + `--metrics-file` (advisories, yanked/license checks, Prometheus textfile) | `audit.json`, `metrics.prom` — `full` profile |
| `--format openvex\|cyclonedx\|junit\|markdown\|github` | `audit.openvex.json`, `audit.cyclonedx.json`, `audit.junit.xml`, `audit.md`, `audit.github.txt` — `full` profile |
| `--changelogs` | `changelogs.json` — `full` profile |
| `--changed-files` (manifests named in markdown/github exports) | `changed-files.txt` input, named in both exports |
| `--update --json` (release check against crates.io and GitHub) | `update.json` |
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
| Kotlin | [signalapp/Signal-Android](https://github.com/signalapp/Signal-Android) | multi-module `build.gradle.kts` with Gradle version catalogs |
| PHP | [composer/composer](https://github.com/composer/composer) | `composer.json` |
| Ruby | [sinatra/sinatra](https://github.com/sinatra/sinatra) | `Gemfile` + gemspec |
| JavaScript | [cheaper-inference/OmniRoute](https://github.com/cheaper-inference/OmniRoute) | large `package-lock.json`; runs the `full` profile (audit formats, changelogs, metrics) |

PHP and Ruby do not appear near the top of the ranking, so they use the same
standard repositories as the testbed. Together with C# this makes the demo span
every ecosystem the tool scans. Signal-Android is the only Gradle project, added
to exercise version catalogs (`settings.gradle.kts` + `*.versions.toml`).

A project row may carry a `full` profile. It adds the newest modes on top of the
standard ones: consolidated `--audit` with `--metrics-file`, the
`openvex`/`cyclonedx`/`junit`/`markdown`/`github` exports, `--changelogs`, and
`--changed-files` naming the manifests a pull request touched. OmniRoute uses it;
`./demo/demo.sh --only javascript-omniroute` reproduces that slice alone.

## Notes and limits

- The demo is **read-only**: `deps-watch` never runs git or mutates the clones.
- Clones are shallow,  so `--transitive` sees the lockfile that is committed —
  that is the same data a normal user has. When a clone has no lockfile the demo
  recognises, `transitive.skipped.txt` says so instead of running an empty scan.
- Network-dependent modes (`--security`, registry lookups) can fail offline;
  those runs still produce reports with `errors`/`security_errors` counted, which
  is itself part of the demo (the tool never fakes "no vulnerabilities"). Some of
  those `errors` are upstream noise rather than misses: fixture and vendored
  package names (composer's `symlinked/transitive`, …) exist in no registry.
- A manifest without a lockfile (`sinatra`'s `Gemfile`) yields *constraint
  floors*, not installed versions, so its `outdated` rows and advisories read as
  if the floor were installed. That is the whole signal such a project has.
- Signal-Android's `com.mobilecoin:android-sdk` lives in a private Signal Maven
  repository, not in Google Maven or Maven Central, so its one `errors` row is
  expected rather than a missing lookup.
- Numbers move over time: a version bump upstream changes `outdated`. The
  reports are a snapshot, dated in `summary.txt`.

## Network stand

`demo/stand/` is a Docker Compose stand for the network model: external
registries go through an egress proxy while the local contour (Nexus, a Go
proxy, Pushgateway) is reached directly. It also checks `--nexus` mirror
discovery and `--metrics-push`. See [`stand/README.md`](stand/README.md).
