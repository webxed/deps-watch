<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-lockup-horizontal-dark.svg">
    <img src="assets/logo-lockup-horizontal.svg" alt="deps-watch" width="320">
  </picture>
</p>

# deps-watch (Rust)

[![crates.io](https://img.shields.io/crates/v/deps-watch.svg)](https://crates.io/crates/deps-watch)
[![downloads](https://img.shields.io/crates/d/deps-watch.svg)](https://crates.io/crates/deps-watch)
[![license](https://img.shields.io/crates/l/deps-watch.svg)](LICENSE)
![binary size](https://img.shields.io/badge/binary-%3C10%20MB-informational)
![MCP](https://img.shields.io/badge/MCP-server-blueviolet)
![ecosystems](https://img.shields.io/badge/ecosystems-9-brightgreen)
[![npm](https://img.shields.io/npm/v/deps-watch-mcp.svg)](https://www.npmjs.com/package/deps-watch-mcp)

[![Deps Watch MCP server](https://mcprush.com/badge/deps-watch-mcp/card.svg)](https://mcprush.com/to/deps-watch-mcp?ref=badge)

[![deps-watch MCP server](https://glama.ai/mcp/servers/webxed/deps-watch/badges/score.svg)](https://glama.ai/mcp/servers/webxed/deps-watch)

Dependency hygiene for nine ecosystems — outdated versions, OSV advisories, license policy and
PR readiness — in one static binary. CLI **and** an MCP server, no git required.

[Русская версия](README.ru.md) · [中文](README.zh.md)

Published on crates.io as [`deps-watch`](https://crates.io/crates/deps-watch):
`cargo install deps-watch --locked`.

- MCP Registry name: `mcp-name: io.github.webxed/deps-watch`
- npm package: [`deps-watch-mcp`](https://www.npmjs.com/package/deps-watch-mcp) — `npx -y deps-watch-mcp` (the npm distribution used by MCP Registry browsers such as Zed)

### What it finds, measured on 1015 public repositories

Live board: **<https://webxed.github.io/deps-watch/>** — the same numbers as a filterable table.

**deps-watch world:** ten ecosystem planets with all 1015 board projects — click a planet to freeze its orbit and see every project on quality threads (green — ≥50% fresh, amber — 25–49%, red — <25%). Planet size is its dependency count and colour is its ecosystem; every dot is a project (dot size = dependencies). Zoom in for project labels; click a project to zoom into its first-level dependency star (back goes one level up); left-drag pans the view in any direction; browser Back/Forward walks the levels. Each level has a dossier: for a planet — projects, dependencies, outdated/vulnerable counts, stars and fresh share; for a project — dependencies, fresh/vulnerable/critical/high counts, risk and the direct-dependency list. When per-package freshness is known (demo CycloneDX units), the star keeps the individual green/amber/red colors; otherwise its nodes, threads, center ring and chips inherit the project's freshness tier color. Every planet also wears a small static snow cap and one gold star for the New Year; they are decorative, not animated, and ignore the pointer. **<https://webxed.github.io/deps-watch/world.html>**

- **Mobile:** the map scales to the phone screen; `−` / `+` zoom buttons, touch panning and a touch D-pad in TETRIS make it playable without a mouse or keyboard.
- **TETRIS:** open it from the top banner, or from the **TETRIS** button under the back button after you enter a planet or project. Blue blocks are fresh packages, red — stale; a holey slice (`vulnerable > 0`) makes every block red. Each tetromino is named after a package from the current slice (direct dependencies in a project, the ecosystem union on a planet); every cleared line moves the **BUILD PROGRESS** bar by 10% toward 100%. The theme follows the selected slice — fresh/stale share, the holey all-red rule and the critical/high counts shown in the HUD; choosing another repository starts a fresh game with its own palette and package names, not the old save. At planet level TETRIS instead picks up the latest save; pressing RESTART there starts a fresh game with the planet theme. At 100% a **PACKAGE BUILT!** screen pauses the board and shows **CHECK IT !**, which opens a prefilled TETRIS build result GitHub issue — self-reported, and labeled so the scan-request workflow also scans that repository — plus **CONTINUE**, which starts a fresh 0% build of the next package in the same ecosystem and keeps the total score and LEVEL (cumulative cleared lines). On GAME OVER, SCREENSHOT + ISSUE copies a board PNG to the clipboard and opens a prefilled loss report — no dependency scan is requested. Board, active and next piece, score, level and AUTO are autosaved in the browser; **AUTO** lets the machine play: the chosen piece visibly falls row by row, while the autopilot keeps the stack just above half-full and clears just enough top rows to never lose. The board header also shows a small real-gameplay preview that links straight into the game — it is a 42 KB animated WebP, so no game JS is loaded on the board or clean pages.
- **Languages:** all three pages have an **EN / RU / 中文** switcher in the header; the choice is remembered in the browser. The pages also share a multi-size `favicon.ico` and `favicon.svg`.


<p align="center">
  <a href="https://webxed.github.io/deps-watch/world.html"><img src="assets/world-collage.png" alt="deps-watch world collage: solar map of ten ecosystem planets → npm planet with 342 projects on quality threads → react/react first-level dependency star (348 direct dependencies, 78 vulnerable, 17 critical)" width="1200"></a>
</p>

Site interaction tests: `node scripts/test-site.mjs` (Chrome/Chromium over CDP, after the two build scripts).
**Check your repository:** paste a public GitHub URL into the [form on the board](https://webxed.github.io/deps-watch/#check) — it opens a `scan-request` issue and the workflow posts the deps-watch report in that issue. The `/scan` bot is available to a repository's owners, members, and collaborators: comment `/scan owner/repo` on any issue or pull request here, or add the same bot to your own repository ([`templates/deps-watch-bot.yml`](templates/deps-watch-bot.yml), see [CI-RECIPES.md](CI-RECIPES.md#add-the-bot-to-your-repository)). No repository code is executed; only manifests and lockfiles are read.

<p align="center">
  <a href="https://webxed.github.io/deps-watch/"><img src="assets/board-overview.png" alt="deps-watch board — 8 advisories fixed by our pull requests, 952 repositories ranked, 100 951 dependencies, 11 328 packages with advisories" width="900"></a>
</p>

<p align="center">
  <a href="https://webxed.github.io/deps-watch/"><img src="assets/board-table.png" alt="deps-watch board table — repositories ranked by critical and high advisories, with stars, outdated %, risk and verified PRs" width="900"></a>
</p>

**1015 repositories on the board · 102 987 dependencies · 11 778 packages with advisories · 2 007 critical and 15 053 high · 57% outdated.** The snapshot is refreshed from CI by the published binary, and every entry in
[`portfolio/`](portfolio/README.md) carries the date it was scanned.

Also a catalog of repositories with no known advisories at scan time: [`portfolio/CLEAN.md`](portfolio/CLEAN.md) · [the clean page on the board](https://webxed.github.io/deps-watch/clean.html).

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/rust-logo-dark.svg">
    <img src="assets/rust-logo.svg" alt="Rust" height="26">
  </picture>
  <a href="https://rustacean.net"><img src="assets/ferris-orig.svg" alt="Ferris the crab" height="26"></a>
</p>

## Why

Renovate/Dependabot detect and update dependencies through git (clone, branch,
PR) and live in CI. `deps-watch` is the opposite: a small local tool that reads
the project's manifests, asks public registries for the latest version of each
direct dependency, and prints JSON. Feed the JSON to an agent for a digest.

**Under 10 MB, no git, no daemon, no account.** One binary answers the question a
human or an agent asks before touching anything: *what is old, what is
vulnerable, and what should I upgrade first?*

## Demo

![deps-watch MCP demo: an agent scans fastify/fast-json-stringify, proposes fast-uri 4.2.4 and ajv 8.20.0, the user answers y, and the rescan shows 0 vulnerable](assets/demo-mcp.gif)

Scripted terminal demo on real `deps-watch mcp` output from
[fastify/fast-json-stringify](https://github.com/fastify/fast-json-stringify): the agent calls the
MCP tool `scan_dependencies`, sees 2 vulnerable direct dependencies out of 16, proposes
`fast-uri` 4.0.0 → 4.2.4 (11 advisories) and `ajv` 8.12.0 → 8.20.0 (1), the user types `y`, and
the rescan reports `0 vulnerable`.

## Small and fast

| Dimension | Fact |
|---|---|
| Binary | Under 10 MB on every target: ≈6–7 MB uncompressed, the largest (x86_64 Linux) is 7.3 MB |
| Runtime | none — no JVM, Node, Python, daemon or database to install |
| Concurrency | no `tokio`, no `reqwest`: hand-rolled HTTP over `rustls`, per-host keep-alive, single-flight de-duplication, batch planning |
| Safety | `#![forbid(unsafe_code)]` |
| Inputs | manifests and lockfiles only; it never runs git |
| Payloads | one bounded response body at a time (`DEPS_WATCH_MAX_BODY_BYTES`, 1–512 MiB) |

Measured on a checkout of `microsoft/PowerToys` (102 direct dependencies,
2026-12-11):

| Run | Wall time |
|---|---|
| local parsing only (`--offline`, empty cache) | 0.13 s |
| warm HTTP cache | 0.13 s |
| cold cache, network-bound | 4.3 s |

Across a tree with 1,639 dependencies (a checkout that also holds the demo
clones): 0.9 s to parse, 2.0 s with a warm cache, 87 s from a cold cache.
Registry latency is the floor, not the tool; `--cache-ttl`, `--state` and
`--incremental` keep it out of repeat runs.

## Where it fits

| | Git needed | Ecosystems | Outdated + advisories together | Machine-readable | Agent-native | Single binary |
|---|---|---|---|---|---|---|
| **deps-watch** | no | 9 | yes | JSON, SARIF, CycloneDX, OpenVEX, JUnit | MCP server + `skill` | **<10 MB** |
| Dependabot | yes (PRs) | GitHub-supported | only within its update PRs | via GitHub API | no | no |
| Renovate | yes (PRs) | many | only within its update PRs | via its own config | no | no |
| OSV-Scanner | optional | many lockfiles | advisories only | JSON, SARIF | no | yes |
| Trivy | no | containers + filesystems | advisories only | JSON, SARIF, SBOM | no | yes |
| `cargo audit` / `pip-audit` / `npm audit` | no | one each | advisories only | per-tool | no | per-tool |

The niche is deliberate: not "another updater", but the fast first look that
works across ecosystems, needs no repository access, and can be driven by an
agent over MCP — including for language-level migrations, where
`deps-watch upgrade` renders a knowledge package (release notes, breaking
changes, step-by-step plan) rather than a version list.

## Install

```bash
cargo install deps-watch --locked      # crates.io — needs a Rust toolchain
```

Prebuilt binaries for Linux, macOS and Windows are on the
[releases page](https://github.com/webxed/deps-watch/releases) — no Rust toolchain needed.
From source, the self-checks and the pre-commit hook: [README/install.md](README/install.md).

```bash
deps-watch --version           # ●→ deps-watch 1.131.0
deps-watch --help              # every flag, exit code and integration target
```

Wire it into an agent: `deps-watch mcp-config --target zed` (or `claude`, `vscode`, `codex`, `opencode`, `dsh`).

## Quick start

```bash
deps-watch . --security --transitive               # advisories in the manifest and the whole lockfile graph
deps-watch . --audit --transitive                  # + yanked/deprecated packages and licenses
deps-watch . --security --fail-on-severity high    # exit 4 on a high/critical advisory — what CI gates on
deps-watch . --format sarif > deps-watch.sarif     # reports for code scanning; also markdown, junit, github, html
```

- CI recipes for GitHub Actions, GitLab, Jenkins, Bitbucket, CircleCI, Azure, plus the `/scan` bot you can add to any repository: [CI-RECIPES.md](CI-RECIPES.md).
- Every mode with every flag: [README/usage.md](README/usage.md) and [README/options.md](README/options.md).
- MCP server for agents: [README/mcp.md](README/mcp.md).

## Documentation

This README is the landing page: what it is, why it differs, and the first commands.
The reference lives in the [`README/`](README/) directory — every guide answers one question:

Translations: [Русский](README.ru.md) · [中文](README.zh.md) — the Chinese guides live in [`README/zh/`](README/zh/).

| Guide | What it answers |
|---|---|
| [Install](README/install.md) | crates.io, prebuilt binary, source build, self-checks, pre-commit hook |
| [Usage](README/usage.md) | copy-paste recipes for every mode |
| [Pull-request readiness](README/usage.md#pull-request-readiness) | `pr-check`: would a PR be welcome |
| [Options](README/options.md) | every flag, grouped, with what it requires |
| [Policy matrix](README/options.md#policy-matrix) | rules file: info / warn / fail over severity, CVSS, package globs |
| [Exit codes](README/options.md#exit-codes) | 0/1/2/3/4 and what to gate on in CI |
| [CI and pull requests](README/ci.md) | baselines, waivers, SARIF, annotations; recipes for every CI in [CI-RECIPES.md](CI-RECIPES.md) |
| [MCP](README/mcp.md) | server tools, resources, prompts, client config, agent skill |
| [Ecosystems](README/scanning.md#ecosystems) | which manifests and lockfiles are read |
| [Security](README/scanning.md#security) | OSV advisories, the transitive graph, fail gates |
| [Usage map](README/scanning.md#usage-map) | `--usage`: references, unused deps, impact |
| [Portfolio](README/scanning.md#portfolio) | many projects in one run |
| [Incremental runs](README/operations.md#incremental-runs) | `--state`, fingerprints, reuse |
| [Proxies and registry mirrors](README/operations.md#proxies-and-registry-mirrors) | proxies, DNS, Nexus, corporate CAs |
| [JSON schema and cache](README/operations.md#json-schema-and-cache) | report schema and cache bundles |
| [Upgrade knowledge](README/upgrade.md) | `upgrade` packages for agents |
| [Architecture](README/architecture.md) | modules, scan pipeline, network stack, design principles |
| [History and demo](README/history.md) | what 1.x added, twelve demo repositories, their advisories snapshot |
| [Credits](README/credits.md) | authors, acknowledgements, branding |
| [Machine navigation](#machine-navigation) | parseable index of this file and the guides |

## Machine navigation

Humans start at [Documentation](#documentation). Agents can read the block below instead: it is a
stable index of this file and the guide files, fenced as YAML between `<!-- nav:start -->` and
`<!-- nav:end -->`. Anchors follow GitHub's slug rules and are kept stable, so a parser can jump to
a section without searching the prose.

The CLI offers four machine surfaces that never drift from the code:
`deps-watch --help` (every flag), `deps-watch schema` (the report JSON Schema),
`deps-watch pr-check --schema` (the verdict Schema) and `deps-watch skill` (agent
instructions). An MCP client gets the same inventory from `tools/list`,
`resources/list` and `prompts/list`.

<!-- nav:start -->
```yaml
version: 1
file: README.md
sections:
  "#why": "problem; vs Renovate/Dependabot; no git"
  "#small-and-fast": "binary size; runtime; measured speed"
  "#where-it-fits": "comparison table"
  "#install": "crates.io; prebuilt; from source"
  "#quick-start": "first commands"
  "#documentation": "guide index"
  "#machine-navigation": "this index"
  "#license": "MIT"
documents:
  "README/install.md": "crates.io; prebuilt; from source; self-checks; pre-commit"
  "README/usage.md": "copy-paste recipes; pull-request readiness"
  "README/options.md": "every flag; policy matrix; exit codes"
  "README/ci.md": "gates; waivers; SARIF; annotations"
  "README/mcp.md": "tools; resources; prompts; client config"
  "README/scanning.md": "ecosystems; security; usage map; portfolio"
  "README/operations.md": "incremental runs; proxies and mirrors; JSON schema and cache"
  "README/upgrade.md": "upgrade knowledge packages"
  "README/architecture.md": "modules; pipeline; network stack; design principles"
  "README/history.md": "1.x changes; demo; advisories snapshot"
  "README/credits.md": "authors; acknowledgements; branding"
  "README/ru/": "русский справочник — те же гайды (install, usage, options, ci, mcp, scanning, operations, upgrade, architecture, history, credits)"
  "README/zh/": "中文手册 — 与上述相同的指南（install, usage, options, ci, mcp, scanning, operations, upgrade, architecture, history, credits）"
cli:
  default: "scan [project]"
  commands: [pr-check, cache, config, plan, verify, watch, upgrade, mcp, mcp-config, skill, schema]
  flags: "deps-watch --help"
  schemas:
    report: "deps-watch schema"
    pr-check: "deps-watch pr-check --schema"
  agent: "deps-watch skill"
```
<!-- nav:end -->

## License

MIT · © 2026 markovskiy.pavel.
