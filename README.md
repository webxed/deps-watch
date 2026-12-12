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

Dependency hygiene for nine ecosystems — outdated versions, OSV advisories, license policy and
PR readiness — in one static binary. CLI **and** an MCP server, no git required.

Published on crates.io as [`deps-watch`](https://crates.io/crates/deps-watch):
`cargo install deps-watch --locked`.

- MCP Registry name: `mcp-name: io.github.webxed/deps-watch`

### What it finds, measured on 330+ public repositories

Live board: **<https://webxed.github.io/deps-watch/>** — the same numbers as a filterable table.

<p align="center">
  <a href="portfolio/STATS.md"><img src="assets/portfolio-overview.png" alt="Portfolio at a glance: packages, vulnerable packages and advisory counts" width="820"></a>
</p>

<p align="center">
  <a href="portfolio/README.md"><img src="assets/portfolio-top-projects.png" alt="Top public projects by advisories in their dependencies" width="820"></a>
</p>

<p align="center">
  <a href="portfolio/STATS.md"><img src="assets/portfolio-ecosystems.png" alt="Advisories by ecosystem across the scanned portfolio" width="820"></a>
</p>

**340 repositories scanned · 42 677 dependencies · 5 259 packages with advisories · 880 critical
and 7 285 high.** The snapshot is refreshed from CI by the published binary, and every entry in
[`portfolio/`](portfolio/README.md) carries the date it was scanned.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/rust-logo-dark.svg">
    <img src="assets/rust-logo.svg" alt="Rust" height="26">
  </picture>
  <a href="https://rustacean.net"><img src="assets/ferris-orig.svg" alt="Ferris the crab" height="26"></a>
</p>

## Contents and glossary

Every section with the question it answers. Humans can jump from here; agents
can read the [machine navigation](#machine-navigation) index instead. CLI flags
live in [Options](#options); subcommands are listed in the machine index.

| Section | What it answers |
|---|---|
| [Why](#why) | Why this exists, and how it differs from Renovate/Dependabot |
| [Small and fast](#small-and-fast) | Binary size, runtime model and measured scan speed |
| [Where it fits](#where-it-fits) | Side-by-side comparison with other tools |
| [New since 0.x](#new-since-0x) | What the 1.x line added |
| [Architecture](#architecture) | Modules, scan pipeline and the network stack |
| [Install](#install) | crates.io, prebuilt archive, source, self-checks |
| [Demo](#demo) | Reproducible scans of six public repositories |
| [Security snapshot of the demo portfolio](#security-snapshot-of-the-demo-portfolio-2026-12-11) | Advisories found across the demos |
| [Usage](#usage) | Copy-paste recipes for every mode |
| [Pull-request readiness](#pull-request-readiness) | `pr-check`: would a PR be welcome |
| [Options](#options) | Every flag, grouped, with what it requires |
| [Exit codes](#exit-codes) | 0/1/2/3/4 and what to gate on in CI |
| [CI and pull requests](#ci-and-pull-requests) | Baselines, waivers, SARIF, annotations |
| [MCP](#mcp) | Server tools, resources, prompts, client config |
| [Ecosystems](#ecosystems) | Which manifests and lockfiles are read |
| [Security](#security) | OSV advisories, the transitive graph, fail gates |
| [Usage map](#usage-map) | `--usage`: references, unused deps, impact |
| [Portfolio](#portfolio) | Many projects in one run |
| [Incremental runs](#incremental-runs) | `--state`, fingerprints, reuse |
| [Proxies and registry mirrors](#proxies-and-registry-mirrors) | Proxies, DNS, Nexus, corporate CAs |
| [JSON schema and cache](#json-schema-and-cache) | Report schema and cache bundles |
| [Upgrade knowledge](#upgrade-knowledge) | `upgrade` packages for agents |
| [Design](#design) | Principles the tool refuses to break |
| [Machine navigation](#machine-navigation) | Anchors and a parseable index for agents |
| [Authors](#authors) / [Acknowledgements](#acknowledgements) | Who made it and what it stands on |
| [Branding](#branding) / [License](#license) | Logo, colours, MIT |

## Why

Renovate/Dependabot detect and update dependencies through git (clone, branch,
PR) and live in CI. `deps-watch` is the opposite: a small local tool that reads
the project's manifests, asks public registries for the latest version of each
direct dependency, and prints JSON. Feed the JSON to an agent for a digest.

**Under 10 MB, no git, no daemon, no account.** One binary answers the question a
human or an agent asks before touching anything: *what is old, what is
vulnerable, and what should I upgrade first?*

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

## New since 0.x

> **🆕 v1.x line** — everything below is new compared to the last `0.x` release
> (`v0.31.0`). `0.x` already shipped: the CLI + MCP `scan_dependencies`, the
> nine-ecosystem manifest/registry scan, `--security` / `--transitive`,
> `--changelogs`, egress proxies, Nexus mirrors, the on-disk cache, the usage
> map, portfolio mode, impact analysis and incremental runs.

- 🆕 **Finding identity & CI gates** — every security finding carries a stable,
  version-independent `fingerprint`; `--baseline` diffs the current report into
  `new` / `fixed` / `still_open`; `--fail-on-new`, `--fail-on-severity` and
  `--fail-on-audit` gate CI (exit `4`) and honor `--waivers`.
- 🆕 **Advisory context** — with `--security --usage`, every *direct* vulnerable
  dependency is annotated with how many source files reference it (an `unused`
  advisory is safe to remove); transitive advisories stay marked `(transitive)`
  and show the Cargo dependency chain that reaches them (`via reqwest → h2`).
- 🆕 **Explainable risk score** — each security finding carries a 0–100 `risk`
  (`score`, `level`, `factors`) summed from severity, direct/transitive
  exposure, production vs test usage, fix availability and advisory age; every
  point is named, so a high score is never a black box.
- 🆕 **Package provenance** — Cargo findings carry `provenance` (source and
  lockfile checksum), and `--baseline` flags a source change for the same
  version (`(source changed)`), catching a moved mirror or git source.
- 🆕 **Consolidated audit** — `--audit` folds OSV advisories, unmaintained /
  yanked / deprecated packages and license checks into one pass (implies
  `--security`; `--transitive` extends it to the lockfile graph), and its
  findings also land in the SARIF / HTML / JUnit exports.
- 🆕 **More report formats** — `--format` gained `html` (inline SVG charts),
  `markdown` (PR comments), `github` (Actions annotations), `junit` (CI
  dashboards) and `cyclonedx` (SBOM), plus version-aware SBOM diffing.
- 🆕 **Metrics & aging** — a Prometheus exposition via `--metrics-file`, a push to
  a Pushgateway / VictoriaMetrics via `--metrics-push`; per-severity adaptive
  aging (`--adaptive-aging`) with a learned time-to-fix cadence and
  per-ecosystem major-update budgets.
- 🆕 **Upgrade-knowledge packages** — `deps-watch upgrade` renders a neutral,
  agent-readable package from a spec (per-release steps, breaking changes,
  links), with adapters for Rust, Python, Node, Go, OpenJDK, .NET, PHP and Ruby;
  it auto-pins to the project's own manifest, checks package integrity/drift and
  is served to agents as MCP resources.
- 🆕 **Network model** — local resources (Nexus, a Go proxy, Pushgateway,
  loopback / private / `.local`-style hosts) stay **off** the egress proxy via
  zero-config detection (`--proxy-all` forces everything through); the direct
  path adds `--resolve` host overrides, a custom `--dns-server` resolver, a
  `--hosts-file`, DNS-over-TLS and per-server transport; `deps-watch mcp` now
  honors all of it (`HTTPS_PROXY` / `NO_PROXY` / `DEPS_WATCH_*` / the nearest
  `.deps-watch.toml`). A Docker Compose stand in [`demo/stand/`](demo/stand/)
  exercises the whole model.
- 🆕 **Option dependency hints** — flags that only work with another flag now
  say so before the scan (`--changelogs` needs JSON, `--transitive`/`--baseline`/
  `--waivers`/`--fail-on-*` need `--security` or `--audit`, aging needs `--state`,
  and more); a missing command argument prints focused usage.
- 🆕 **Self-update check** — `deps-watch --update` asks crates.io and GitHub for
  the latest release and prints the Cargo and Git update steps (`--json` for
  scripting, `--offline` to skip the network).
- 🆕 **MCP breadth** — three tools (`scan_dependencies`, `upgrade_package`,
  `upgrade_plan`) plus package/spec resources, with policy, export and aging
  parity with the CLI.

## Architecture

```mermaid
flowchart TD
    CLI["CLI<br/>deps-watch &lt;project&gt; [flags]"] --> SCAN
    MCP["MCP server<br/>deps-watch mcp · JSON-RPC over stdio"] --> SCAN

    SCAN["<b>scan.rs</b> — orchestrator<br/>progress → stderr · --timeout / --max-time · parallel workers"]

    SCAN --> M["<b>1 · manifest.rs</b><br/>parse manifests of 9 ecosystems<br/>lockfiles → transitive graph<br/><b>usage.rs</b> (--usage) → source refs"]
    M --> R["<b>2 · registry.rs</b><br/>latest version per dependency"]
    R --> S["<b>3 · security.rs</b> (--security)<br/>OSV.dev advisories · --transitive"]
    S --> C["<b>4 · changelog.rs</b> (--changelogs)<br/>CHANGELOG from the dep's GitHub repo"]

    CACHE[("cache.rs<br/>on-disk TTL cache")] <-.-> R
    NEX["nexus.rs<br/>--nexus / --cargo-registry<br/>mirror discovery"] -.-> R

    R ==> H
    S ==> H
    C ==> H
    H["<b>http.rs</b><br/>rustls · HTTP/1.1 keep-alive pool<br/>proxy: socks5 / socks4a / http / https<br/>--ca-cert · redirects · 32 MiB body cap"]
    H ==> NET[("crates.io · PyPI · npm · pub.dev · Go proxy<br/>Packagist · NuGet · RubyGems · Maven Central<br/>OSV.dev · GitHub · Nexus mirrors")]

    C --> OUT["<b>Report</b><br/>stdout: text / --json (JSON Schema)<br/>stderr: progress<br/>exit: 0 ok · 1 errors · 2 usage · 3 timed out"]
```

The same picture in ASCII (renders everywhere):

```text
 ENTRY      CLI  deps-watch <project> [flags]
            MCP  deps-watch mcp          (JSON-RPC 2.0 over stdio)
                              │
                              ▼
 ORCHESTRATOR  scan.rs
               progress → stderr · --timeout/--max-time · parallel workers
                              │
                              ▼
 1 · MANIFESTS   manifest.rs
                 parse Cargo.toml / package.json / pom.xml / Gemfile / …
                 → direct deps;  lockfiles → transitive graph
                 usage.rs (--usage) → source references per dep
                              │
                              ▼
 2 · REGISTRIES  registry.rs ◄── cache.rs (on-disk TTL)
                 latest version    nexus.rs (--nexus / --cargo-registry
                 per dependency              mirror discovery)
                              │
                              ▼
 3 · SECURITY    security.rs  (--security)
                 OSV.dev advisories · --transitive → whole lockfile graph
                              │
                              ▼
 4 · CHANGELOGS  changelog.rs (--changelogs)
                 CHANGELOG snippet from the dep's GitHub repo
                              │
        stages 2–4 go through ▼
 NETWORK       http.rs
               rustls · HTTP/1.1 keep-alive pool · redirects · 32 MiB cap
               proxy: socks5 / socks4a / http / https · --ca-cert
                              │
                              ▼
               crates.io · PyPI · npm · pub.dev · proxy.golang.org
               Packagist · NuGet · RubyGems · Maven Central
               OSV.dev · raw.githubusercontent.com · Nexus mirrors
                              │
                              ▼
 REPORT        stdout: text | --json (validated by JSON Schema)
               stderr: progress
               exit:   0 ok · 1 lookup errors · 2 usage · 3 timed out
                       · 4 policy violation
```

`--update` bypasses this pipeline: it only asks crates.io and the GitHub
releases API for the latest version and prints the Cargo/Git update steps.

## Install

The crate lives on crates.io: [`deps-watch`](https://crates.io/crates/deps-watch).

### Cargo (needs a Rust toolchain)

Requires Rust 1.100.1+. The binary lands in `~/.cargo/bin`, which Cargo keeps on
`PATH`:

```bash
cargo install deps-watch --locked
deps-watch --version
```

Re-run the same command with `--force` to upgrade an existing install.
`deps-watch --update` checks crates.io and GitHub for a newer release and prints
the Cargo and Git update steps without changing anything.

### Prebuilt binary (no Rust toolchain needed)

Grab the archive for your platform from the
[latest release](https://github.com/webxed/deps-watch/releases/latest):

| Platform | Asset |
|---|---|
| Linux x86_64 | `deps-watch-<ver>-x86_64-unknown-linux-gnu.tar.gz` |
| Linux ARM64 | `deps-watch-<ver>-aarch64-unknown-linux-gnu.tar.gz` |
| Linux static (musl) | `deps-watch-<ver>-x86_64-unknown-linux-musl.tar.gz` |
| Windows x86_64 | `deps-watch-<ver>-x86_64-pc-windows-msvc.zip` |
| macOS Intel | `deps-watch-<ver>-x86_64-apple-darwin.tar.gz` |
| macOS Apple Silicon | `deps-watch-<ver>-aarch64-apple-darwin.tar.gz` |

**Linux / macOS**

```bash
tar xzf deps-watch-v1.99.0-x86_64-unknown-linux-gnu.tar.gz
mkdir -p ~/.local/bin
install -m 755 deps-watch-v1.99.0-x86_64-unknown-linux-gnu/deps-watch ~/.local/bin/
export PATH="$HOME/.local/bin:$PATH"        # add to ~/.profile to keep it
deps-watch --version
```

**Windows (PowerShell)**

```powershell
Expand-Archive deps-watch-v1.99.0-x86_64-pc-windows-msvc.zip -DestinationPath $env:USERPROFILE\bin\deps-watch
$env:PATH = "$env:USERPROFILE\bin\deps-watch;$env:PATH"
setx PATH "$env:USERPROFILE\bin\deps-watch;$env:PATH"   # persist for new shells
deps-watch.exe --version
```

Each archive is built by GitHub Actions from the tagged commit and also contains
`README.md`, `README.ru.md` and `LICENSE`. Nothing is installed system-wide and
no registry or admin rights are touched — it is a single static binary.

### From source

Requires Rust 1.100.1+. No unsafe code (`#![forbid(unsafe_code)]`).

```bash
git clone https://github.com/webxed/deps-watch
cd deps-watch
cargo build --release          # -> target/release/deps-watch
cargo install --path .         # optional: into ~/.cargo/bin
```

### Running the checks

The same gates run locally and in CI: formatting, lints with warnings denied,
tests, rustdoc with warnings denied, and an optional release build.

```bash
scripts/test.sh                # Linux/macOS (also Git Bash on Windows)
scripts/test.sh --release      # additionally build the release binary
```

```powershell
./scripts/test.ps1             # Windows PowerShell 5.1+ / PowerShell 7
./scripts/test.ps1 -Release
```

On Windows `scripts\test.cmd` picks `pwsh` when present and falls back to
Windows PowerShell. CI runs the same checks on Ubuntu, macOS and Windows, a
PowerShell-specific Windows job, and an MSRV (`1.100.1`) check.

### Check it works

```bash
deps-watch --version           # ●→ deps-watch 1.23.0
deps-watch --help              # every flag, exit code and integration target
```

Then wire it into your agent, for example
`deps-watch mcp-config --target zed` (or `claude`, `vscode`, `codex`, `opencode`,
`dsh`).

## Demo

[`demo/`](demo/) runs the tool against twelve popular open-source projects
spanning all nine ecosystems, shallow-cloned (`--depth 1`, no history) — most
from the
[Top-100 by stars](https://github.com/EvanLi/Github-Ranking/blob/master/Top100/Top-100-stars.md)
list — and stores the output of every mode in [`demo/reports/`](demo/reports/):
openai/codex (Rust), yt-dlp/yt-dlp (Python), react/react and
cheaper-inference/OmniRoute (JavaScript), excalidraw/excalidraw (TypeScript),
ollama/ollama (Go), flutter/flutter (Dart), microsoft/PowerToys (C#),
krahets/hello-algo (Java), signalapp/Signal-Android (Kotlin), composer/composer
(PHP) and sinatra/sinatra (Ruby).

```bash
./demo/demo.sh              # Linux / macOS
./demo/demo.sh --no-clone   # reuse the clones
pwsh -File demo\demo.ps1       # Windows
pwsh -File demo\demo.ps1 -NoClone
pwsh -File demo\demo.ps1 -Only rust-codex   # one project
```

Per project it runs `--json` + `--security`, the same report as text, a separate
`--usage` run, `--transitive` where a lockfile exists, and a cold/warm pair for
`--state`. OmniRoute adds the `full` profile: `--audit` with `--metrics-file`,
the `openvex`, `cyclonedx`, `junit`, `markdown` and `github` exports, and
`--changelogs`. The extras also run a portfolio pass over all clones, `schema`,
`--help`, `--version`, `mcp-config` samples and `--update --json`. Reports are
sanitized: each one names the project as `owner/repo@<commit>` instead of a
local path, and `timings.txt` next to it gives per-step seconds. `summary.txt`
collects one row per project (commit, deps, outdated, vulnerabilities, unused,
errors, truncated, total seconds). See [`demo/README.md`](demo/README.md) for
what each mode costs and why the runs are split.

For a reproducible, SHA-pinned regression corpus covering all nine ecosystems
(including offline parsing checks), see [`testbed/`](testbed/).

## Security snapshot of the demo portfolio (2026-12-11)

One run over seven of the demo projects, each shallow-cloned at its then-current
commit and scanned with `--security --transitive` (the whole lockfile graph, not
just direct dependencies). Same binary (`1.99.0`), same OSV.dev data, same day:

| Project | deps | outdated | packages with advisories | critical | high | moderate | low | direct crit/high |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| react/react | 364 | 279 | 73 | 16 | 79 | 60 | 30 | 23 |
| ollama/ollama | 138 | 84 | 38 | 11 | 69 | 55 | 15 | 6 |
| excalidraw/excalidraw | 116 | 91 | 6 | 5 | 17 | 25 | 5 | 4 |
| openai/codex | 270 | 194 | 33 | 0 | 8 | 13 | 0 | 2 |
| sinatra/sinatra | 11 | 11 | 1 | 4 | 23 | 14 | 12 | 1 |
| yt-dlp/yt-dlp | 5 | 4 | 2 | 0 | 7 | 5 | 0 | 1 |
| composer/composer | 36 | 13 | 1 | 0 | 1 | 0 | 0 | 1 |
| *cheaper-inference/OmniRoute* | 176 | 109 | **1** | 0 | 0 | 1 | 0 | 0 |

A handful of the findings that leave the dependency list and reach shipped code:

- `excalidraw/excalidraw` — `next@14.1`, **critical**:
  [GHSA-2464-fhr4-w9xw](https://github.com/advisories/GHSA-2464-fhr4-w9xw),
  unauthenticated RCE in the Image Optimization API.
- `yt-dlp/yt-dlp` — `urllib3@2.0.2`, **high**:
  [GHSA-2xpw-w6gg-jr37](https://github.com/advisories/GHSA-2xpw-w6gg-jr37),
  decompression-bomb safeguards bypassed on redirects (five more advisories on
  the same version, including a `.netrc` leak through `requests`).
- `sinatra/sinatra` — `nokogiri@1.5.0`, **critical**: vendored `libxml2` with a
  batch of CVEs, plus XXE and a use-after-free; 53 advisories across 11
  dependencies.
- `openai/codex` — `@modelcontextprotocol/sdk@1.24.0`, **high**: cross-client
  data leak via a shared transport, among other MCP advisories.

`cheaper-inference/OmniRoute` is the control: 176 direct dependencies, no
critical or high advisory, and the single moderate finding
(`glob@7.2.3`, `GHSA-c6wh-w8c3-cv3g`) sits in `electron/package-lock.json`, i.e.
in the desktop build toolchain rather than the router runtime.

**Read the counts with care.** The report distinguishes direct from transitive
dependencies (`indirect`) but not production from development ones, so a large
share of the react and ollama numbers comes from fixtures, Babel tooling and
test runners (Storybook, Vitest browser, Playwright). The three examples above
are runtime dependencies, which is why they are called out separately.

### Scans that produced a pull request

A scan is only worth something if the finding is checkable. Every project we
opened a pull request for is listed in [`portfolio/README.md`](portfolio/README.md)
with the numbers from its scan and a link to the PR, so the claim can be
verified end to end — the report, the advisory, the fix:

| Project | Finding | Pull request |
|---|---|---|
| [colbymchenry/codegraph](https://github.com/colbymchenry/codegraph) | no dependency automation while 39 of 53 direct dependencies were behind (one critical: `astro@6.3.7`) | [#3759](https://github.com/colbymchenry/codegraph/pull/3759) |

`portfolio/README.md` is generated from the scan reports, not written by hand:
projects with a PR link and without one are in the same table, so the list
cannot quietly grow claims that no PR backs.

## Usage

```bash
# human summary
deps-watch /path/to/project

# machine-readable JSON
deps-watch /path/to/project --json

# + changelogs for outdated deps (JSON output only)
deps-watch /path/to/project --json --changelogs

# + security advisories (OSV.dev / RustSec)
deps-watch /path/to/project --security

# + security for the whole lockfile graph (transitive deps too)
deps-watch /path/to/project --security --transitive

# consolidated audit: advisories, yanked/deprecated, licenses (implies --security)
# metadata checks are network-bound: one lookup per dependency (--transitive is heavier)
deps-watch /path/to/project --audit
deps-watch /path/to/project --audit --transitive
deps-watch /path/to/project --audit --deny-license GPL-3.0,AGPL-3.0 --fail-on-audit

# egress proxy (SOCKS5/SOCKS4a/HTTP/HTTPS) — or set HTTPS_PROXY / ALL_PROXY
deps-watch /path/to/project --proxy socks5://user:pass@host:1080

# corporate CA for TLS (e.g. a Nexus mirror behind an internal CA)
deps-watch /path/to/project --ca-cert /etc/ssl/corp-ca.pem

# cargo sparse mirror (e.g. a Nexus Cargo proxy)
deps-watch /path/to/project --cargo-registry https://nexus.example.com/repository/cargo-proxy/

# discover per-format mirrors from a Nexus instance
deps-watch /path/to/project --nexus https://nexus.example.com

# cache control (on by default, 1h TTL)
deps-watch /path/to/project --cache-ttl 600 --cache-dir /tmp/dw
deps-watch /path/to/project --no-cache

# waivers with expiry (excluded from the delta and fail gates)
deps-watch /path/to/project --security --baseline last.json --waivers waivers.toml

# exports: SARIF for code scanning, CycloneDX SBOM, static HTML
deps-watch /path/to/project --format sarif > deps-watch.sarif
deps-watch /path/to/project --format cyclonedx > sbom.json
deps-watch /path/to/project --format html > report.html
# the HTML report embeds inline SVG charts (bump, severity, audit, licenses)

# audit findings also land in the SARIF/HTML exports
deps-watch /path/to/project --audit --format sarif > audit.sarif

# metrics: Prometheus exposition file, or push to a Pushgateway / VictoriaMetrics
deps-watch /path/to/project --metrics-file /var/lib/node_exporter/deps.prom
deps-watch /path/to/project --metrics-push http://pushgateway:9091/metrics/job/deps-watch

# aging: needs --state; lists findings open longer than 30 days
deps-watch /path/to/project --security --state state.json --max-age-days 30

# polite networking and mirror control
deps-watch /path/to/project --host-gap-ms 50 --no-discover-mirrors

# print the report JSON Schema
deps-watch schema

# render an upgrade-knowledge package from a neutral JSON spec
deps-watch upgrade upgrade-spec.json --out ./upgrade-skill

# full help / version
deps-watch --help
deps-watch --version

# check for a newer release and print update steps
deps-watch --update

# MCP server over stdio (tool: scan_dependencies)
deps-watch mcp

# print a ready-to-paste MCP client config (absolute binary path)
deps-watch mcp-config                 # Zed (context_servers)
deps-watch mcp-config --target claude # Claude-style clients (mcpServers)
```

### Command and option dependencies

Commands nest, and some options only take effect together with another option or
a report format. When such an option is used alone, `deps-watch` prints a hint
instead of ignoring it; a missing required argument prints the relevant usage.
The same list is in `deps-watch --help` under `OPTION DEPENDENCIES`.

```text
deps-watch
├── [scan] <project>
│   ├── --json ───────────────── required for --changelogs
│   ├── --security ─────────────┬─ --transitive
│   │                           ├─ --baseline, --waivers
│   │                           └─ --fail-on-severity, --fail-on-unknown
│   ├── --audit (implies --security)
│   │   ├────────────────────── ─ --transitive
│   │   ├────────────────────── ─ --deny-license, --fail-on-audit
│   │   └────────────────────── ─ --baseline, --waivers
│   ├── --state / --incremental ── --max-age-days, --adaptive-aging
│   ├── --baseline ────────────── --fail-on-new
│   ├── --metrics-file / --metrics-push ── --metrics-label, --metrics-format
│   ├── --record ───────────────── --metadata-only
│   └── --format json|markdown|github ── --changed-files
├── mcp
├── mcp-config [--target T]
├── schema
├── skill
├── cache
│   ├── export [--cache-dir DIR] [--out FILE]
│   └── import FILE [--cache-dir DIR]
├── config
│   └── explain [--config FILE] [--project DIR] [--json]
├── plan REPORT.json [--json]
├── watch <project> [--interval S] [--once] [--max-runs N] …
├── upgrade
│   ├── <spec.json> [--out DIR] [--json]
│   ├── rust|python|node|go|jdk|dotnet|php|ruby …
│   └── check [--dir DIR] [--local] [--offline] [--json]
├── pr-check <path|owner/repo> [--json] [--offline]
└── --update [--json]
```

| Option | Requires | Why |
|---|---|---|
| `--changelogs` | `--json` (or `--format json`) | Changelog text is a JSON report field |
| `--transitive` | `--security` or `--audit` | It extends the advisory graph walk |
| `--baseline`, `--waivers` | `--security` or `--audit` | They filter security findings |
| `--fail-on-severity`, `--fail-on-unknown`, `--min-cvss`, `--min-epss`, `--policy` | `--security` or `--audit` | They gate security findings |
| `--fail-on-new` | `--baseline` | It gates new findings in the delta |
| `--max-age-days`, `--adaptive-aging`, `--trend` | `--state` or `--incremental` | Aging and trends need stored finding history |
| `--sla`, `--fail-on-sla` | `--state` (and `--security`/`--audit`) | Deadlines are measured from `first_seen` |
| `--deny-license`, `--allow-license`, `--fail-on-audit` | `--audit` | License findings come from the audit |
| `--changed-files` | `--json`, `--format markdown` or `--format github` | Other formats do not show it |
| `--metrics-label`, `--metrics-format` | `--metrics-file` or `--metrics-push` | They configure a metrics sink |
| `--metadata-only` | `--record` | It changes what the recording stores |

## Pull-request readiness

A scan says what to change; `pr-check` says whether the project wants that change
at all. It is read-only: no writes, no registry requests.

```bash
deps-watch pr-check /path/to/project
deps-watch pr-check open-webui/open-webui --json
deps-watch pr-check hardhat --offline --json
```

It reads `.github/PULL_REQUEST_TEMPLATE*`, `CONTRIBUTING*`, `CLA*` and
workflow files, then answers with one of three verdicts:

| Verdict | Meaning |
|---|---|
| `open` | No gate found; PR template requirements are listed |
| `gated` | Invitation, CLA, a pinned base branch or a linked issue is required |
| `unknown` | The files do not say — never a guess |

```text
$ deps-watch pr-check open-webui/open-webui
gated: the policy adds requirements before a pull request is accepted
  - .github/pull_request_template.md: the project accepts invited contributions only
  - .github/pull_request_template.md: a CLA (Contributor License Agreement) is required
  - .github/pull_request_template.md: pull requests must target `dev`
  - .github/pull_request_template.md: a pull request must link an issue or discussion
requirements:
  - CLA text in the pull request description
  - base branch dev
  - link to an issue or discussion
verdict: do not open a pull request without meeting the requirements
```

`--json` emits `target`, `source`, `verdict`, `reasons[]`, `requirements[]` and
`files[]`; `deps-watch pr-check --schema` prints the schema. For `owner/repo`
the public GitHub API is used; `--offline` skips it and reports `unknown`.

A path that exists is always read locally, even when it is spelled like
`owner/repo`. A present `CLA*` file counts as a gate on its own, and for
`owner/repo` the root and `docs/` templates are read as well as `.github/`.

## Options

`--waivers` reads:

```toml
[[waiver]]
fingerprint = "cargo:lodash:GHSA-xxxx"
reason = "not reachable in our build"
owner = "platform"
expires = "2026-12-31"  # ISO date, UTC; omit for no expiry
```

`.deps-watch.toml` (in the project root or the working directory, or
`--config FILE`) supplies defaults; CLI flags always win:

```toml
waivers = "security-waivers.toml"
format = "sarif"
max_age_days = 30
adaptive_aging = false
max_major = 10
deny_license = "GPL-3.0, AGPL-3.0"
host_gap_ms = 50
no_discover_mirrors = true
no_proxy = "nexus.corp,10.0.0.0/8,.local"
resolve = ["nexus.corp:443:10.0.0.5"]
dns_servers = ["10.0.0.53", "[fd00::53]:5353"]
dns_search = ["corp.local"]

[ecosystem_max_major]
cargo = 2
npm = 5
```

| Option | Description |
|---|---|
| `<project>` | Project root to scan (required) |
| `--json` | Machine-readable report on stdout; progress stays on stderr |
| `--changelogs` | Fetch changelogs for outdated dependencies (JSON output only) |
| `--security` | Check OSV.dev advisories for the current versions |
| `--audit` | Consolidated audit: advisories, unmaintained/yanked/deprecated deps, licenses (implies `--security`; add `--transitive` for the lockfile graph) |
| `--deny-license LIST` | With `--audit`: flag licenses matching the comma-separated SPDX ids (a license on any `OR` branch is denied) |
| `--allow-license LIST` | With `--audit`: flag licenses *not* matching the list (SPDX ids or groups `permissive`, `weak-copyleft`, `copyleft`). SPDX expressions are evaluated (`AND` requires every operand, `OR` one branch), and an unknown or unpublished license is flagged when an allow-list is set |
| `--fail-on-audit` | Exit 4 when `--audit` reports any finding |
| `--metrics-file FILE` | Write a Prometheus text exposition file (node_exporter textfile collector) |
| `--metrics-push URL` | POST the exposition to a Pushgateway / VictoriaMetrics URL |
| `--metrics-label NAME` | Value of the `project` metric label (default: project basename) |
| `--baseline FILE` | Diff findings against a previous `--json` report |
| `--waivers FILE` | Suppress waived fingerprints from the delta and `--fail-on-*` gates; reports expired entries |
| `--format FMT` | `text` (default), `json`, `sarif`, `cyclonedx`, `html`, `markdown`, `github`, `junit`, `openvex` |
| `--max-age-days N` | Report findings open longer than N days (needs `--state`) |
| `--trend` | Report open-finding trends from the `--state` history: open count, older than 30/90 days, median open age, resolved count and median time to fix (needs `--state` and `--security`/`--audit`); emitted as `trend{}` |
| `--sla SPEC` | Per-severity SLA in days, e.g. `critical=7,high=30,moderate=90,low=180` (needs `--state`); reported as `sla{}` |
| `--sbom-diff FILE` | Compare current deps with a previous CycloneDX document |
| `--changed-files FILE` | Manifests changed in this PR (newline- or NUL-separated, as from `git diff --name-only`); named in `markdown`, `github` and `json`. `-` reads stdin |
| `--fail-on-new` | Exit 4 when `--baseline` reports new findings |
| `--fail-on-severity L` | Exit 4 when a finding is at/above `low`/`moderate`/`high`/`critical` |
| `--fail-on-unknown` | Exit 4 when `--security` leaves any check unknown or skipped (outage, timeout, truncated) |
| `--fail-on-sla` | Exit 4 when a finding is past its severity SLA (needs `--sla`) |
| `--min-cvss N` | Exit 4 when a finding's CVSS v3.1 base score is `>= N` (0–10; needs `--security`/`--audit`) |
| `--epss` | Attach FIRST.org EPSS estimates to advisories: `security[].vulns[].epss` with the 30-day exploitation probability and its percentile; needs `--security`/`--audit` |
| `--min-epss N` | Exit 4 when a finding's EPSS probability is `>= N` (0–1; implies `--epss`) |
| `--policy FILE` | Policy matrix: INFO/WARN/FAIL rules over severity, CVSS and package/advisory globs, with ANY/ALL aggregation and a per-state exit code (needs `--security`/`--audit`; see [Policy matrix](#policy-matrix)) |
| `--max-major N` | Exit 4 when more than N major updates are pending (per-ecosystem via `[ecosystem_max_major]`) |
| `--config FILE` | Read defaults from `.deps-watch.toml` |
| `--host-gap-ms N` | Minimum gap between requests to one host (default 20; 0 disables) |
| `--no-discover-mirrors` | Ignore `.cargo/config.toml` registry redirects |
| `--transitive` | Check the whole lockfile graph (requires `--security` or `--audit`; slower) |
| `--production-only` | Report only production dependencies (alias `--exclude-dev`): drop confirmed `dev: true` packages from the report and the `--fail-on-*` gates; unknown-role packages are kept |
| `--usage` | Map where each dependency is imported/used; zero-reference deps are flagged `unused` |
| `--portfolio DIR` | Scan every project under DIR and aggregate (shared deps, outdated union) |
| `--state FILE` | Incremental mode: skip projects whose inputs are unchanged (bounded by `--state-ttl`) |
| `--incremental` | Same, with the state file in the default cache directory |
| `--state-ttl SECS` | Reuse window for stored reports (default 3600; `0` = never reuse) |
| `--timeout SECS` | Per-request timeout, connect+read+write (default 20) |
| `--max-time SECS` | Soft overall deadline, checked between work items; remaining work is truncated (exit 3) |
| `--proxy URL` | Egress proxy: `socks5://`, `socks4a://`, `http://`, `https://`; credentials inline |
| `--no-proxy LIST` | Hosts/CIDRs reached directly, bypassing the proxy (`nexus.corp,10.0.0.0/8,.local`) |
| `--proxy-all` | Proxy every host; disable the automatic LAN detection |
| `--resolve HOST:PORT:IP` | Static IP for a direct connect (like `curl --resolve`); repeatable |
| `--dns-server IP[:PORT]` | Custom DNS for direct connects; repeatable or comma separated; a `tls://` prefix selects DoT per server (IPv6 in brackets, default port 53) |
| `--dns-search DOMAIN` | Search suffix appended to short names on the direct path; comma separated |
| `--dns-tls` | Resolve over DNS-over-TLS on port 853; a server may also be written `tls://1.1.1.1` |
| `--no-dns-tls` | Force plain DNS even when `dns_tls = true` is set in the config |
| `--hosts-file PATH` | Hosts file consulted on the direct path (default: the OS hosts file) |
| `--ca-cert PEM` | Extra CA bundle for TLS (corporate CA) |
| `--cargo-registry URL` | Cargo sparse registry (e.g. a Nexus Cargo proxy) |
| `--nexus URL` | Discover mirrors from a Sonatype Nexus instance |
| `--no-cache` | Disable the on-disk registry and changelog caches |
| `--cache-ttl SECS` | Cache TTL in seconds, 0 disables (default 3600) |
| `--cache-dir DIR` | Cache directory (default: OS cache dir) |
| `--quiet`, `-q` | Suppress progress output |
| `--help`, `-h` | Show the full help |
| `--version`, `-V` | Show the version |
| `--update [--json]` | Check crates.io and GitHub for a newer release and print the Cargo/Git update steps; `--offline` skips the network |

A bare `deps-watch` prints the help. An unknown option prints a hint and exits 2;
a missing option value prints a hint and keeps the default, so the rest of the
command still runs.

### Policy matrix

`--policy FILE` replaces the one-level severity gate with a small rules file.
Each rule maps a condition to a **state** (`info`, `warn` or `fail`), and the
state carries an exit code (`fail` = 4 by default, `info`/`warn` = 0):

```toml
# deps-watch.policy.toml
mode = "any"            # any (worst matching state) or all (rules that match every finding)

[exit]
info = 0
warn = 0
fail = 4

[[rule]]
state = "fail"
severity = "critical"   # severity is a floor: matches critical and above

[[rule]]
state = "fail"
cvss = 9.0              # CVSS v3.1 base score floor

[[rule]]
state = "warn"
package = "openssl*"    # case-insensitive glob on the package name

[[rule]]
state = "info"
severity = "moderate"
```

Within a rule every condition must hold (`severity`/`cvss` are floors,
`ecosystem`/`package`/`advisory` are case-insensitive globs with `*` and `?`).
`mode = "any"` reports the worst state among any matching finding; `all`
reports the worst state among rules that match *every* finding. Waived findings
are excluded, exactly like the other gates. A bad file or rule is a usage error
(exit 2).

## Exit codes

| Code | Meaning |
|---|---|
| 0 | success |
| 1 | some lookups failed (registry or OSV) |
| 2 | invalid usage / bad arguments |
| 3 | `--max-time` deadline truncated the scan |
| 4 | policy violation (`--fail-on-new` / `--fail-on-severity` / `--fail-on-audit` / `--max-major` / `--min-cvss`), or `upgrade check` found drift/tampering. `--policy` uses its own `[exit]` map (`fail` = 4 by default) |

## CI and pull requests

`--format markdown` prints a compact report meant for a PR comment or a CI step
summary: a metrics table plus collapsible sections for outdated dependencies,
security advisories, audit findings, the baseline delta and aging. `--format md`
is the same.

```yaml
# .github/workflows/deps-watch.yml
name: deps-watch
on:
  pull_request:
  schedule: [{ cron: "0 6 * * 1" }]
permissions:
  contents: read
  pull-requests: write
jobs:
  scan:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: cargo install deps-watch --locked
      - name: Scan
        run: |
          deps-watch . --security --format markdown \
            --fail-on-severity high | tee deps-watch.md
      - name: Step summary
        if: always()
        run: cat deps-watch.md >> "$GITHUB_STEP_SUMMARY"
      - name: PR comment
        if: always() && github.event_name == 'pull_request'
        run: gh pr comment "$PR" --body-file deps-watch.md
        env:
          PR: ${{ github.event.pull_request.number }}
          GH_TOKEN: ${{ secrets.GITHUB_TOKEN }}
```

```yaml
# .gitlab-ci.yml
deps-watch:
  image: rust:latest
  script:
    - cargo install deps-watch --locked
    - deps-watch . --security --format markdown > deps-watch.md
  artifacts:
    when: always
    paths: [deps-watch.md]
```

`--changed-files FILE` feeds in the manifests a pull request touched. The list
is what CI already has (`git diff --name-only > changed.txt`); deps-watch matches
it against the manifests it parsed, so it never runs git itself. `--format
markdown` gains a "Changed manifests" section, `--format github` emits one
`notice` per manifest, and `--json` adds a `changed_manifests` array. Relative
paths are resolved from the project root.

`--format github` prints GitHub Actions workflow commands instead of a document,
so the runner shows each finding as an inline annotation: critical/high
advisories and license denials are errors, other advisories and audit findings
warn, and available updates are notices. Failed lookups are errors too. Waived
advisories are skipped, so a waiver silences its annotation as well as the
report.

```yaml
      - name: Scan
        run: deps-watch . --security --audit --format github
```

`--format junit` writes a JUnit XML report for CI dashboards: an advisory or
an audit finding is a `<failure>`, a waived advisory is `<skipped>`, a failed
lookup is an `<error>`, and an available update is a passing test case whose
`<system-out>` records the bump. Publish it with your CI's test-results step.

```yaml
      - name: JUnit report
        if: always()
        run: deps-watch . --security --audit --format junit > deps-watch.xml
```

The scan exits 4 when a policy gate fails, so the job fails while the report is
still produced — publish it with `if: always()`. `upgrade check --format
markdown` produces the same kind of block for upgrade packages.

Delivery itself stays outside the binary: deps-watch never runs git and never
reads tokens. Posting the comment (`gh pr comment`, the GitLab API) is a thin
wrapper around the report, and its token comes from the CI secret store.

## MCP

`deps-watch mcp` speaks JSON-RPC 2.0 over stdio.

### Zed, and any MCP client that takes a command

Install the binary once, then point the client at it — no server process to keep running:

```bash
cargo install deps-watch --locked
deps-watch mcp-config --target zed   # prints the JSON below with the absolute path
```

```json
{
  "context_servers": {
    "deps-watch": { "command": "deps-watch", "args": ["mcp"] }
  }
}
```

In Zed: **Settings → AI → MCP Servers → Add Local Server**, paste the block, and the indicator
dot turns green. The server is registered with the MCP Registry as
`io.github.webxed/deps-watch`.

It exposes five tools:

- `scan_dependencies` with arguments `project`, `include_changelogs`,
  `include_security`, `include_transitive`, `include_usage`, `include_audit`,
  `deny_license`, `timeout_secs`, `max_time_secs`, `waivers`, `baseline`,
  `max_age_days`, `adaptive_aging`, `state` and `format`.
- `upgrade_package` with arguments `dir`, `document`, `plan`, `verify`, `drift`
  and `offline`: returns the manifest of a rendered upgrade package, optionally
  one document's text (`SKILL.md`, `references/availability.md`, …), the ordered
  upgrade plan (`plan: true`) and a local integrity check, so an agent can read
  the notes, walk the plan and verify the package without shell access. The
  plan is the full one when the package keeps `<dir>/spec.json`, else a
  manifest-only skeleton — the same shape `upgrade_plan` returns.
- `upgrade_plan` with arguments `spec` (a neutral spec JSON), `dir` (a package
  directory) and optional `project`: turns the upgrade into an ordered,
  machine-readable plan — one step per release with its `actions` (highlights),
  `breaking` changes, newly `available` items and links to `references/*`. `dir`
  reads `<dir>/spec.json` when present, otherwise it degrades to a
  manifest-only skeleton. `project` reports where the project pins the version —
  the toolchain/language for those plans, or the matching manifest dependency
  for a `library` plan. Local, no network.

  The plan JSON is a **stable contract**: `schema` (currently `1`) versions the
  shape, and the top-level keys are `schema`, `detail` (`spec` or `manifest`),
  `package`, `range`, `latest`, `generated_at`, `steps`, `references`, `sources`
  and optionally `note`. Each step carries `order`, `version`, `date`,
  `channel`, `actions`, `breaking`, `available` and `notes`. Optional fields are
  omitted rather than sent as `null`, enums are lowercase, and consumers should
  ignore keys they do not know.

- `compare_baseline` with arguments `current` and `baseline` (paths to two saved
  JSON reports): returns the `new`/`fixed`/`still_open` security delta, the same
  shape `--baseline` produces. Local, no network.
- `explain_finding` with arguments `report` (a saved JSON report path), `package`
  and optional `version`: returns that package's `risk` score and `factors`, its
  advisories (severity, `fixed`, published), usage, dependency `path`,
  `provenance` and its `outdated` upgrade entry. Local, no network.

JSON tool results (`scan_dependencies`, `compare_baseline`,
`explain_finding`) also carry a `structuredContent` object — the same JSON the
text block prints — so a client can read the result without parsing text. The
text block stays, so clients that ignore the new field are unaffected.

Long scans stay interactive: pass `params._meta.progressToken` to
`tools/call` and the server emits `notifications/progress` (`progressToken`,
`progress`, `total`, `message` = stage) while `scan_dependencies` runs. Send
`notifications/cancelled` with the request's `id` as `params.requestId` to stop
it early; the tool then returns its partial report with `cancelled: true` so a
client can tell it apart from a complete or timed-out scan. The same hooks are
available to library callers via `scan::Options::{cancel, progress}`.

Each `scan_dependencies` result carries a `scan_id` and stays addressable: the
server keeps the last eight reports in memory and exposes
`deps-watch://scan/{id}/report`, `.../findings` and one
`.../dependency/{index}` per security finding through `resources/list` and
`resources/read`. An agent can therefore re-read the report or a single finding
without scanning again; unknown or evicted ids return a `-32002` error.

Rendered upgrade packages are also served as **MCP resources**: each document
becomes `deps-watch://upgrade/<package>/<path>` and is read with
`resources/read`, so a client can list `SKILL.md` and `references/*` natively.
When a package keeps its `spec.json` next to `manifest.json`, that spec is
listed too (`deps-watch://upgrade/<package>/spec.json`, `application/json`), so
an agent can read it and feed it straight back to `upgrade_plan` with `dir`.
Package directories are read from `DEPS_WATCH_UPGRADE_DIRS` (an OS path list)
and, when unset, from `./upgrade-skill` if it exists.

A **`deps_digest` prompt** is advertised via `prompts/list` and rendered with
`prompts/get` (`name: "deps_digest"`, required `project`, optional `focus` of
`all`/`security`/`updates`). It hands the agent a ready-to-run scenario: call
`scan_dependencies` with security, transitive, usage and changelogs enabled, then
summarize updates by bump and findings by `risk`, and propose an upgrade order.
Requests are served on a bounded worker pool; `ping`, `initialize`,
`tools/list`, `prompts/list` and `prompts/get` are answered on the reader thread,
so they stay responsive even while every worker is busy scanning. The queue holds
64 pending requests, after which the server answers `-32000` ("server busy")
instead of growing memory. Unknown methods get a proper `-32601` error.

The MCP server uses the same on-disk registry cache as the CLI — **on by
default, 1-hour TTL**. Since `deps-watch mcp` takes no scan flags, the cache is
controlled by environment variables: `DEPS_WATCH_CACHE_TTL` (seconds, `0`
disables), `DEPS_WATCH_CACHE_DIR` (default: OS cache dir), `DEPS_WATCH_NO_CACHE=1`
(disables).

A response body is capped at 32 MiB. `DEPS_WATCH_MAX_BODY_BYTES` raises (or
lowers) that cap for one run, clamped to 1 MiB–512 MiB; a failed registry
lookup is named in the report's `lookup_errors` instead of being dropped
silently.

The MCP server applies the same network settings as a CLI scan. It reads
`HTTPS_PROXY`/`ALL_PROXY`/`HTTP_PROXY`, the bypass list from `NO_PROXY`
(`DEPS_WATCH_PROXY_ALL=1` turns the bypass off), `DEPS_WATCH_DNS`,
`DEPS_WATCH_DNS_SEARCH`, `DEPS_WATCH_DNS_TLS` and `DEPS_WATCH_HOSTS`, and it also
discovers the nearest `.deps-watch.toml` from the working directory for
`no_proxy`, `resolve`, `dns_servers`, `dns_search`, `dns_tls` and `hosts_file`.
Precedence is the same as on the command line: flags, then environment, then
config (MCP has no flags, so environment wins over the config).

Quick install — `deps-watch mcp-config --target T` prints a ready-to-paste config
with the absolute path of the running binary:

| Target | Docs |
|---|---|
| `zed` (default) | [zed.dev/docs/ai/mcp](https://zed.dev/docs/ai/mcp) |
| `claude` | [modelcontextprotocol.io/quickstart/user](https://modelcontextprotocol.io/quickstart/user) |
| `opencode` | [opencode.ai/docs/mcp-servers](https://opencode.ai/docs/mcp-servers) |
| `vscode` | [code.visualstudio.com/docs/agent-customization/mcp-servers](https://code.visualstudio.com/docs/agent-customization/mcp-servers) |
| `codex` | [developers.openai.com/codex/mcp](https://developers.openai.com/codex/mcp) |
| `dsh` | [github.com/deepseek-ai/deepseek-harness](https://github.com/deepseek-ai/deepseek-harness) |

Zed (`settings.json`):

```json
{
  "context_servers": {
    "deps-watch": { "command": "/abs/path/to/deps-watch", "args": ["mcp"] }
  }
}
```

Claude-style clients (`mcpServers`):

```json
{
  "mcpServers": {
    "deps-watch": { "command": "/abs/path/to/deps-watch", "args": ["mcp"] }
  }
}
```

OpenCode V2 (`opencode.jsonc`):

```json
{
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "servers": {
      "deps-watch": { "type": "local", "command": ["/abs/path/to/deps-watch", "mcp"] }
    }
  }
}
```

VS Code (`.vscode/mcp.json`):

```json
{
  "servers": {
    "deps-watch": { "type": "stdio", "command": "/abs/path/to/deps-watch", "args": ["mcp"] }
  }
}
```

Codex (`~/.codex/config.toml`, or `.codex/config.toml` in a trusted project):

```toml
[mcp_servers.deps-watch]
command = "/abs/path/to/deps-watch"
args = ["mcp"]
```

or one-liner: `codex mcp add deps-watch -- /abs/path/to/deps-watch mcp`

DSH takes a Cordis patch (YAML), not JSON — `--target dsh` prints it:

```yaml
- insert:
    - id: deps-watch-mcp
      name: '@deepseek-ai/dsh-mcp-client'
      config:
        serverName: deps-watch
        transport: stdio
        command: '/abs/path/to/deps-watch'
        args: ['mcp']
        failOnStartupError: true
```

Apply it with `dsh web --patch FILE` or merge it into `$DSH_HOME/cordis.patch.yml`.

### Agent skill

`deps-watch skill` prints an embedded `SKILL.md`: when to use the tool, the
recipe commands, the JSON contract and the exit codes. Point an agent at that
output to use the CLI without an MCP client — the document is compiled into the
binary, so it always matches the version that printed it.

## Ecosystems

| Ecosystem | Manifest | Registry |
|---|---|---|
| Rust | `Cargo.toml` (+ `Cargo.lock`) | crates.io |
| Python | `requirements*.txt`, `pyproject.toml` | PyPI |
| Dart | `pubspec.yaml` | pub.dev |
| Node | `package.json` (+ `package-lock.json`) | npm |
| Go | `go.mod` | proxy.golang.org |
| PHP | `composer.json` (+ `composer.lock`) | Packagist |
| C# / .NET | `*.csproj` (+ `Directory.Packages.props`, `packages.lock.json`) | NuGet |
| Ruby | `Gemfile` (+ `Gemfile.lock`) | RubyGems |
| Java / Kotlin | `pom.xml`, `build.gradle` / `build.gradle.kts`, `gradle/*.versions.toml` (names from `settings.gradle(.kts)`) | Maven Central, Google Maven, Gradle Plugin Portal |

## Security

`--security` queries the [OSV.dev](https://osv.dev) API for each dependency's
current version. OSV aggregates RustSec (`RUSTSEC-*`), GitHub advisories
(`GHSA-*`), CVEs and the native feeds of the other ecosystems, so one endpoint
covers all nine registries. Findings appear under `security` in the JSON
(`id`, `summary`, `aliases`, `severity`, `severity_normalized`, `cvss`),
deduplicated across sources. Withdrawn advisories (OSV `withdrawn`) are dropped.
`severity_normalized` is the canonical bucket (`critical`/`high`/`moderate`/`low`/
`none`) taken from the advisory text when recognized and otherwise from the
CVSS v3.1 band. Each
advisory also carries `fingerprint`, the stable finding id
(`cargo:lodash:CVE-2020-8203`): ecosystem + package + canonical advisory (CVE
when the feed lists one), independent of the package version. `--baseline`,
waivers and SARIF `partialFingerprints` all use it, so a finding keeps its
identity across runs and upgrades. With
`--transitive` the whole lockfile graph is checked; such findings carry
`"indirect": true` and are marked `(transitive)` in the text report. Failed OSV
lookups are counted in `security_errors` — an OSV outage never looks like
"zero vulnerabilities".

## Usage map

`--usage` answers "will this upgrade touch my code at all?". Each dependency is
matched against the source tree (imports / `use` / `require` / quoted module
specifiers — a lexical scan, no parser, no regex crate):

```console
$ deps-watch . --usage
      usage: 6 referenced, 1 not referenced (0.01s)
  [cargo] rand: 0.9 -> 0.10.4 [major] (unused)
  [cargo] serde: 1 -> 1.0.229 [patch] (used in 1 file(s))
  NOT REFERENCED [cargo] rand 0.9
```

- JSON: each `outdated` entry gets `usage: {references, files, unused}`, plus a
  top-level `unused[]` list of deps with no references found. Both are
  `null`/empty without `--usage`.
- **`unused` is a hint, not a verdict.** Matching is lexical: an alias, a
  re-export, or a package whose import name differs from the package name will
  not be found. When the scan could not read the whole tree (file budget,
  unreadable or oversized file) the report says so — `usage_complete: false` in
  JSON and a `WARNING` line in the text — and `unused` must not be trusted.
- `impact: {files, modules, risk}` ranks the ripple of an upgrade: `risk` is
  `high` for a breaking bump touching 3+ files, `medium` for a breaking bump (or
  5+ files), `low` otherwise. Text report marks only `high` inline.
- Crate names are matched in both forms (`webpki-roots` → `webpki_roots`), and
  generated trees (`target/`, `node_modules/`, `vendor/`, …) are skipped, so
  build output never counts as usage.
- Java/Maven is **not** checked (no reliable import syntax match) and is
  reported as `null`, never as `unused`.
- Limits keep huge repos bounded: 20 000 files, 1 MiB per file, 64 MiB total.

## Portfolio

`--portfolio DIR` scans every project found under `DIR` (up to 5 levels deep, at
most 200 projects, build/VCS directories skipped) and aggregates the results —
the "who else is still on the old version?" question:

```console
$ deps-watch --portfolio ~/work
portfolio: 12 project(s) | deps 61 | outdated 54 | errors 1
  ~/work/api — deps 7 | outdated 2 | security 0 | errors 0
  ~/work/web — deps 31 | outdated 12 | security 1 | errors 0 | HAS-UNUSED

outdated across the portfolio:
  [cargo] toml: 3 project(s) behind, latest 1.2.3+spec-1.1.0
  [npm] lodash: 2 project(s) behind, latest 4.18.1

shared dependencies (same dep in 2+ projects):
  [cargo] serde: 1.0.229 ×2, 1.0.210 ×1
```

`--json` returns `{projects[], shared[], outdated[]}`: per-project counts,
dependency versions with the projects using them, and the outdated union with a
per-project breakdown. Exit codes match the single-project mode (`1` if any
project had errors, `3` on deadline, `2` when the root is not a readable
directory). A discovered project is a boundary — `manifest::scan` already
recurses into it, so its nested projects are never counted twice. A nested
directory holding its own `.git` is a boundary too even when its top level
has no manifest (solution wrappers, monorepo checkouts): without it one big
clone's nested manifests would consume the whole budget and its siblings
would never appear in the report. `shared` covers **all** direct
dependencies, up-to-date ones included.

## Incremental runs

`--state FILE` remembers the last report per project together with a
fingerprint of the inputs the scanner actually read and the scan options.
Unchanged projects reuse the stored report, so a repeat run over a large
portfolio is nearly instant:

```console
$ deps-watch --portfolio ~/work --state ~/.cache/deps-watch/state.json
$ deps-watch --portfolio ~/work --state ~/.cache/deps-watch/state.json
incremental: 12 reused, 0 scanned
```

- Cold run took 2.83 s, the warm one 0.01 s on the same project.
- The fingerprint covers every manifest, lockfile and props file
  (`Directory.Packages.props`, `requirements*.txt`, …) anywhere in the tree, and
  every source file — all hashed by content, so an edit anywhere invalidates the
  entry. `--security`/`--transitive`/`--usage`/`--changelogs` are part of the key
  too, so toggling a flag never reuses a report that lacks those sections.
- **Staleness is bounded.** Registry "latest" versions and OSV advisories move on
  their own, so an entry expires after `--state-ttl` seconds (default 1 hour).
  `--state-ttl 0` disables reuse entirely.
- **Only clean reports are stored.** A report with registry errors, OSV errors or
  a truncated (`timed_out`) scan is never cached: one flaky moment must not
  become a permanent answer.
- `--no-cache` bypasses the state as well as the registry and changelog caches
  (a hint says so):
  "ask the network" and "reuse a stored answer" are contradictory.
- A missing or corrupt state file is ignored (a full scan just runs); the file
  is replaced atomically, and failed saves are reported instead of being silently
  discarded.
- `--incremental` is the same thing with the state in the default cache dir.

## Proxies and registry mirrors

- `--proxy URL` routes all HTTPS requests through a SOCKS5 / SOCKS4a / HTTP /
  HTTPS (CONNECT) egress proxy; credentials go in the URL
  (`socks5://user:pass@host:1080`). When `--proxy` is absent, `HTTPS_PROXY`,
  `ALL_PROXY` and `HTTP_PROXY` are used.
- Local resources stay **off** the proxy. Zero-config detection keeps
  single-label hosts (`nexus`, `goproxy`), `.local`/`.internal`/`.intranet`/
  `.lan`/`.corp`/`.home` names, and loopback/private/link-local addresses on the
  direct path. The `--cargo-registry` base, every mirror adopted from `--nexus`,
  and the `--metrics-push` sink are registered automatically.
- `--no-proxy LIST` adds explicit bypass rules (`nexus.corp`, `10.0.0.0/8`,
  `.local`, `*.example.com`, `registry.local:8443`, or `*` for everything).
  `NO_PROXY`/`no_proxy` are used when `--no-proxy` is absent, then the `no_proxy`
  key from `.deps-watch.toml`; the CLI list wins over both.
- `--proxy-all` proxies every host, disabling the automatic LAN detection;
  explicit `--no-proxy` rules still apply.
- `--resolve HOST:PORT:IP` maps a name to a fixed address for the direct path
  (like `curl --resolve`), e.g. `--resolve nexus.corp:443:10.0.0.5`; repeatable.
  An IP-literal target ignores it. The override also applies when the proxy
  endpoint itself is named. IPv6 literals may be bracketed (`[fd00::1]:443:…`).
- `--dns-server IP[:PORT]` (repeatable or comma separated, IPv6 in brackets,
  default port 53) sends lookups for **direct** targets to a custom resolver;
  `--dns-search DOMAIN` appends suffixes to short names (`goproxy` →
  `goproxy.corp.local`, then the bare name). `DEPS_WATCH_DNS` and
  `DEPS_WATCH_DNS_SEARCH` fill the same slots when the flags are absent, then
  `dns_servers`/`dns_search` from `.deps-watch.toml`; the CLI wins.
  - The custom resolver applies only to the direct path. A proxied target is
    resolved by the proxy (SOCKS5 domain / CONNECT), and the proxy endpoint
    itself always uses the system resolver, so a broken DNS server can never
    cut off egress.
  - `NXDOMAIN` is terminal — there is no fallback to the system resolver. If no
    configured server answers at all (transport failure/timeout), the system
    resolver is used as a last resort.
  - The resolver speaks plain DNS over UDP (two attempts per server, then the
    next one), retries over TCP when the response is truncated, follows CNAMEs
    and caches answers by TTL.
- The direct path consults the OS `hosts` file **between** `--resolve` and the
  custom resolver: IP literal → `--resolve` → hosts → custom DNS → system. So a
  local name in `hosts` (Nexus, goproxy, Pushgateway) keeps working even when a
  custom DNS server is configured. `--hosts-file PATH`, `DEPS_WATCH_HOSTS` or
  `hosts_file` in `.deps-watch.toml` point it elsewhere; the CLI wins.
- `--dns-tls` (or a `tls://` server prefix, e.g. `tls://1.1.1.1:853`) speaks
  DNS-over-TLS on port 853. Servers are validated by IP, so the certificate
  must carry an IP SAN (public resolvers do); `DEPS_WATCH_DNS_TLS=1` or
  `dns_tls = true` enable it for CI and config. DNS-over-HTTPS is intentionally
  not implemented — it needs binary HTTP responses, which the hand-rolled
  client does not carry.
- Each server keeps its own transport, so a plain and a TLS server can be
  mixed: `--dns-server 10.0.0.53,tls://1.1.1.1`. `--no-dns-tls` forces
  plain DNS even when `dns_tls = true` is set; `DEPS_WATCH_DNS_TLS`
  accepts `1/true/yes/on` and `0/false/no/off`, and the CLI wins over
  both.
- `--cargo-registry URL` queries a cargo **sparse registry** (e.g. a Sonatype
  Nexus Cargo proxy, `sparse+https://…/repository/cargo-proxy/`) instead of the
  crates.io API.
- `--nexus URL` reads the Nexus repositories API
  (`GET /service/rest/v1/repositories`) and adopts proxy repositories as
  per-format mirrors (npm, PyPI, NuGet, RubyGems, Cargo, Go); PyPI uses the
  simple index, Cargo the sparse index, the rest their native API paths.
- A mirror is switched off for 5 minutes only on a *transport* failure
  (connect/DNS/TLS/read/write). An HTTP answer — 404 for a package it does not
  host, 401, 503 — means the mirror is alive, so it stays in use.

## JSON schema and cache

- `deps-watch schema` prints the JSON Schema for the `--json` report (also
  embedded at `src/report.schema.json`).
- Registry responses are cached on disk (default: `LOCALAPPDATA` on Windows,
  `XDG_CACHE_HOME`/`~/.cache` elsewhere, overridable with `--cache-dir DIR`) with
  a 1-hour TTL (`--cache-ttl SECS`); `--no-cache` disables it. Cache hits show
  `[cached]` in the progress. The same directory and TTL hold the changelog cache
  (`changelog-cache.json`).

What is cached and what is not:

| Data | Cached | Freshness |
|---|---|---|
| Project manifests and lockfiles | no | re-read from disk on **every** run |
| Registry "latest version" responses | yes — key `eco:source:name`, TTL 1 h by default | can lag up to the TTL; use `--no-cache` / `--cache-ttl 0` for absolute freshness |
| OSV advisories (`--security`) | no | always live |
| Changelogs (`--changelogs`) | yes — `changelog-cache.json`, same TTL; misses are cached too | reused for up to the TTL; a repository is probed at most once per window |
| The report itself | no | rebuilt every run |

Local files are never cached, so editing a dependency in the project is picked up
immediately even with a warm cache — the cache only affects the freshness of the
`latest` side of the comparison. The cache key includes the data source
(`public` / `mirror:<url>` / `cargo-registry:<url>`), so switching registries
never serves stale versions.

## Upgrade knowledge

`deps-watch upgrade <spec.json>` turns release notes into an offline package an
agent can follow while moving one version range at a time. The spec is
ecosystem-neutral: an adapter fills it for Rust, Python, Node, Go, the JDK, .NET,
PHP, Ruby or an internal platform, and the same renderer emits:

| Path | Content |
|---|---|
| `SKILL.md` | entry point: release summary, upgrade actions, checklist |
| `references/versions/<version>.md` | full notes for one release |
| `references/availability.md` | since which version each item exists |
| `references/compatibility.md` | changes that can break an existing build |
| `manifest.json` | provenance, source URLs, SHA-256 of every file |

`--out DIR` defaults to `./upgrade-skill`; `--json` prints the manifest instead
of a one-line summary. A re-run prunes per-version files that are no longer in
range.

The neutral spec is plain JSON; `kind` is `language`, `runtime`, `toolchain` or
`library`, and `channel` is `stable` (default), `beta` or `nightly`. Unknown
keys are rejected, so a typo in an adapter fails loudly. A runnable example is
`tests/fixtures/upgrade-spec.json`.

```json
{
  "schema": 1,
  "ecosystem": "rust",
  "name": "rust",
  "kind": "language",
  "from": "1.99.0",
  "to": "1.100.0",
  "sources": [{ "label": "releases.rs", "url": "https://releases.rs/" }],
  "releases": [
    {
      "version": "1.100.0",
      "date": "2026-11-12",
      "channel": "stable",
      "notes": "## Language\n\n- ...\n",
      "highlights": ["Raise the toolchain pin"]
    }
  ],
  "availability": [{ "item": "std::example", "since": "1.100.0" }],
  "compatibility": [{ "version": "1.100.0", "note": "..." }]
}
```

### Rust adapter

```bash
# build the package for the toolchain the project currently pins
deps-watch upgrade rust --cargo-toml Cargo.toml --out ./upgrade-skill

# or let --project read any pin the project carries (rust-toolchain*,
# rust-version) and stop at the current stable
deps-watch upgrade rust --project . --out ./upgrade-skill

# or name the range explicitly; --to defaults to the current stable
deps-watch upgrade rust --from 1.99 --to 1.100.0 --out ./upgrade-skill

# air-gapped: reuse pages captured earlier
deps-watch upgrade rust --from 1.99 --offline --out ./upgrade-skill
```

| Flag | Meaning |
|---|---|
| `--from V` | first version **not** included (the current pin) |
| `--to V\|latest` | last included version; `latest` (default) is the stable release |
| `--cargo-toml FILE` | read `rust-version` when `--from` is absent |
| `--project DIR` | resolve `--from` from the project's own pin (`rust-toolchain*`, `rust-version`) |
| `--cache-dir DIR` | where pages are cached (default: OS cache dir + `upgrade-notes`) |
| `--offline` | render from the cache only; a miss is an error naming the URL |
| `--refresh` | ignore the 30-day cache and refetch |
| `--spec-out FILE` | also write the intermediate neutral spec |

The adapter reads `releases.rs` and keeps the release date, per-section notes,
up to four highlights, every newly stable API item (as the availability index)
and every compatibility note. Stabilized APIs, Compiler and Platform Support
sections stay out of the prose: stable items are already searchable in the
availability index.

Every adapter accepts `--project DIR` as well: `--from` is then taken from the
pin the project itself carries — `rust-toolchain*`/`rust-version` for Rust,
`.python-version` for Python, `.nvmrc` for Node.js, the `go` directive in
`go.mod` for Go and `pom.xml` for the JDK — so the package covers
*current pin → latest* without naming versions by hand. `--to` still defaults
to the current stable.

### Python adapter

```bash
# CPython minors: 3.12 is the pin the project leaves
deps-watch upgrade python --from 3.12 --to 3.13 --out ./py-upgrade

# or track the current stable minor
deps-watch upgrade python --from 3.12 --to latest --out ./py-upgrade
```

Versions are minors (`3.13`), which is the granularity Python documents. The
release list and dates come from the python.org release API; notes come from
`docs.python.org/3/whatsnew/<minor>.html`:

| Section | Becomes |
|---|---|
| Summary – Release Highlights | per-release highlights |
| New Modules | the availability index |
| Porting to Python 3.X | the compatibility list |
| everything else | the notes |

The same `--offline`, `--refresh`, `--cache-dir` and `--spec-out` flags apply.

### Node.js adapter

```bash
# Node.js majors: 20 is the line the project leaves
deps-watch upgrade node --from 20 --to 22 --out ./node-upgrade

# or track the current stable major
deps-watch upgrade node --from 20 --to latest --out ./node-upgrade
```

Versions are majors (`22`). The version list, dates and LTS names come from
`nodejs.org/dist/index.json`; notes come from the Markdown changelog
`CHANGELOG_V<major>.md`:

| Part of the changelog | Becomes |
|---|---|
| releases with "Notable Changes" | the notes |
| `x.0.0` notable changes | per-release highlights |
| `x.0.0` "Semver-Major Commits" | the compatibility list |

Commit links and `(SEMVER-MAJOR)` markers are stripped, Markdown escapes are
undone, and pre-release lines are never offered. Node's changelog has no
per-item "since" index, so the availability file stays empty rather than
inventing one.

### Go adapter

```bash
# Go minors: 1.22 is the release the project builds with
deps-watch upgrade go --from 1.22 --to 1.23 --out ./go-upgrade

# or track the current stable minor
deps-watch upgrade go --from 1.22 --to latest --out ./go-upgrade
```

Versions are minors (`1.23`). Versions and dates come from
`go.dev/doc/devel/release`; notes come from `go.dev/doc/go1.NN`:

| Part of the notes | Becomes |
|---|---|
| "Changes to the language" paragraphs | per-release highlights |
| "New … package" sections | the availability index |
| every other section | the notes (introduction and ports dropped) |

The compatibility list stays empty: Go keeps a compatibility promise and its
release notes do not mark breaking changes, so a generated list would be
invented. Code blocks never leak into highlights.

### OpenJDK adapter

```bash
# JDK feature releases: 21 is the JDK the project builds with
deps-watch upgrade jdk --from 21 --to 25 --out ./jdk-upgrade

# or track the current released JDK
deps-watch upgrade jdk --from 21 --to latest --out ./jdk-upgrade
```

Versions are JDK feature releases (`25`). The released majors come from the
reference-implementation links on `jdk.java.net/archive/`; each major's page at
`openjdk.org/projects/jdk/<major>/` carries the JEP table and the GA date.

| Part of the page | Becomes |
|---|---|
| the JEP list | the notes |
| the first JEPs | per-release highlights |
| JEPs that remove or deprecate | the compatibility list |

Availability stays empty: a JEP is not an "API since version" record. JDK 8–10
are rejected — their project pages predate this layout.

### .NET adapter

```bash
# .NET channels: move from 8.0 to 10.0
deps-watch upgrade dotnet --from 8.0 --to 10.0 --out ./dotnet-upgrade

# or start from the channel the project already pins
# (global.json sdk.version or a .csproj TargetFramework)
deps-watch upgrade dotnet --project . --to latest --out ./dotnet-upgrade
```

.NET is upgraded by *channel* (`8.0` → `10.0`), so each channel in the range
becomes one release. Everything comes from the structured
`releases-index.json` — no HTML is scraped:

| Part of the index | Becomes |
|---|---|
| `channel-version`, `latest-release-date` | the release version and date |
| `release-type`, `support-phase`, `eol-date` | the notes (LTS/STS, support window) |
| `latest-sdk`, `latest-runtime` | notes and checklist items |
| `security`, `support-phase: eol` | checklist warnings |

The release metadata carries no changelog text, so the notes are synthesized
from these fields and `--to` defaults to the highest channel still in active
support. `--from` may come from `global.json` or a `.csproj` `TargetFramework`
with `--project`. The page is cached; `--offline` rebuilds from the cache.

### PHP adapter

```bash
# PHP minors: move from 8.2 to 8.4
deps-watch upgrade php --from 8.2 --to 8.4 --out ./php-upgrade

# or start from the minor the project pins
# (.php-version or composer.json require.php)
deps-watch upgrade php --project . --to latest --out ./php-upgrade
```

PHP is upgraded by *minor* (`8.2` → `8.4`), so each minor in the range becomes
one release carrying that minor's latest patch. Two structured JSON documents
drive it — nothing is scraped:

| Part of the JSON | Becomes |
|---|---|
| `index.php?json` (per-major latest, `supported_versions`) | the stable minor and support status |
| `index.php?json&version=8&max=1000` (every 8.x release) | the version, date and `security` tag |
| the latest patch of each minor | notes and checklist items |

The release JSON carries no changelog text, so the notes are synthesized from the
patch (version, date, security tag, support status) and link the per-release
page. `--from` may come from `.php-version` or `composer.json`
(`config.platform.php`, then `require.php`) with `--project`. The pages are
cached; `--offline` rebuilds from the cache.

### Ruby adapter

```bash
# Ruby minors: move from 3.3 to 4.0
deps-watch upgrade ruby --from 3.3 --to 4.0 --out ./ruby-upgrade

# or start from the minor the project pins
# (.ruby-version, Gemfile ruby line or .tool-versions)
deps-watch upgrade ruby --project . --to latest --out ./ruby-upgrade
```

Ruby is upgraded by *minor* (`3.3` → `4.0`), so each minor in the range becomes
one release carrying that minor's latest patch date. Two sources drive it:

| Source | Becomes |
|---|---|
| `ruby-lang.org/en/downloads/releases/` table | each minor's latest patch and date, and the stable minor |
| `ruby/ruby` `ruby_<major>_<minor>` branch `NEWS.md` — "Language changes" | per-release highlights |
| the same `NEWS.md` — "Compatibility issues" | the compatibility list |
| the whole `NEWS.md` | the notes |

Preview releases (`4.1.0-preview1`) are skipped. `--from` may come from
`.ruby-version`, a `Gemfile` `ruby` line or `.tool-versions` with `--project`;
`--to` defaults to the current stable minor. The pages are cached; `--offline`
rebuilds from the cache.

### Checking a package

```bash
# integrity only: re-hash every document against manifest.json
deps-watch upgrade check --dir ./upgrade-skill --local

# also look for drift against the current stable release
deps-watch upgrade check --dir ./upgrade-skill
```

`check` re-hashes `SKILL.md`, every `references/...` file and reports files that
are missing or no longer match the manifest. Unless `--local` is given, it also
asks the package's own registry (releases.rs for Rust, python.org for Python)
for the current stable release and compares it with `range.to` — the newest
release the notes actually cover — so a package built for an older target is
reported as stale. Exit code 4 marks both drift and tampering, which makes it a
one-line CI gate; `--json` prints a machine-readable report with `known`,
`current`, `drift` and per-document results.

## Design

- **No git.** Never runs git; reads local files and public APIs.
- **Direct deps only**, resolved from lockfiles when present.
- **Small dependency set**: `serde`, `serde_json`, `toml`, `serde_yaml`, `rustls`,
  `webpki-roots`, `ring` (SHA-256 for upgrade manifests). HTTPS is `rustls` + a
  hand-written HTTP/1.1 client — no reqwest/hyper/tokio.
- **`#![forbid(unsafe_code)]`**.

## Authors

- markovskiy.pavel <[EMAIL_REDACTED]>
- DeepSeek Harness & Brothers

## Acknowledgements

- **[CodeGraph](https://github.com/colbymchenry/codegraph)** — thanks for the
  dependency-graph idea: the transitive lockfile walk (`--transitive`) and the
  planned usage map (`--usage`) grew out of its "references" approach. Thanks
  also for keeping the code open and readable — there was a lot to learn from,
  without copying a single line.

## Branding

| File | Use |
|---|---|
| `assets/logo-lockup-horizontal.svg` | README header (light) |
| `assets/logo-lockup-horizontal-dark.svg` | README header (dark, via `<picture>`) |
| `assets/logo-lockup-vertical.svg` | square/stacked contexts |
| `assets/logo-mark.svg` / `logo-mark-dark.svg` | mark only, 64×64 |
| `assets/favicon.svg` | 16×16 simplification (dot → arrow) |
| `assets/social-preview.png` | GitHub *Settings → Social preview* (1280×640) |
| `assets/rust-logo.svg` / `rust-logo-dark.svg` | Rust logo, README footer row (light/dark) |
| `assets/ferris-orig.svg` | Ferris the crab, README footer row |

The mark also ships inside the binary: `deps-watch --version` and `--help` open
with

```console
$ deps-watch --version
●→ deps-watch 1.23.0
   9 ecosystems · no git · one binary · CLI + MCP server
```

The mark is tinted with the accent colour only when stdout is a real terminal;
piped output stays plain so logs, greps and snapshot tests never see ANSI codes
(`NO_COLOR` also disables it).

Third-party marks in `assets/` are not ours: the Rust logo belongs to the Rust
Foundation (trademark, used to say "written in Rust"), and Ferris is by
Karen Rustad Tölva ([rustacean.net](https://rustacean.net), CC0). Both are shown
small and are not part of the project's own mark.

The mark reads "9 ecosystems → one output": three source dots converge into the
accent `>` (the report). Ink `#2b2b2b`, accent `#e8890c`.

## Machine navigation

Humans start at [Contents and glossary](#contents-and-glossary). Agents can read
the block below instead: it is a stable index of this file, fenced as YAML
between `<!-- nav:start -->` and `<!-- nav:end -->`. Anchors follow GitHub's slug
rules and are kept stable, so a parser can jump to a section without searching
the prose.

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
  "#new-since-0x": "1.x changes"
  "#architecture": "modules; pipeline; network stack"
  "#install": "crates.io; prebuilt; from source"
  "#demo": "six public repositories"
  "#security-snapshot-of-the-demo-portfolio-2026-12-11": "advisories across the demos"
  "#usage": "copy-paste recipes"
  "#pull-request-readiness": "pr-check verdicts"
  "#options": "every flag"
  "#exit-codes": "0/1/2/3/4 semantics"
  "#ci-and-pull-requests": "gates; SARIF; annotations"
  "#mcp": "tools; resources; prompts; client config"
  "#ecosystems": "manifests; lockfiles"
  "#security": "OSV; transitive graph; gates"
  "#usage-map": "references; unused; impact"
  "#portfolio": "many projects"
  "#incremental-runs": "state; fingerprints; reuse"
  "#proxies-and-registry-mirrors": "proxy; DNS; Nexus; CA"
  "#json-schema-and-cache": "schema; cache bundles"
  "#upgrade-knowledge": "upgrade packages"
  "#design": "principles"
  "#machine-navigation": "this index"
  "#authors": "maintainers"
  "#acknowledgements": "credits"
  "#branding": "logo; colours"
  "#license": "MIT"
cli:
  default: "scan [project]"
  commands: [pr-check, cache, config, plan, watch, upgrade, mcp, mcp-config, skill, schema]
  flags: "deps-watch --help"
  schemas:
    report: "deps-watch schema"
    pr-check: "deps-watch pr-check --schema"
  agent: "deps-watch skill"
```
<!-- nav:end -->

## License

MIT.
