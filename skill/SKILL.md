---
name: deps-watch
description: Dependency audit without git — outdated versions, OSV advisories, yanked and deprecated releases, licenses, unused dependencies for Rust, Python, Dart, Node, Go, PHP, C#, Ruby and Java projects. Use when asked to check dependencies, plan an upgrade, triage a CVE or gate CI on new findings.
whenToUse: The user asks whether dependencies are current, vulnerable, licensed correctly or actually used, or wants a machine-readable report or an upgrade plan.
---

# deps-watch

One static binary that reads manifests and lockfiles, asks public registries for
the latest version of every direct dependency and prints a report. No git: no
clone, no branch, no pull request — safe on a dirty working tree.

## When to reach for it

- "Are my dependencies up to date?" / "What should we upgrade first?"
- "Is `foo 1.2.3` vulnerable?" / triage a Dependabot or OSV alert.
- "Do we actually use everything we declare?" (`--usage`).
- "Fail CI when a new advisory appears" (`--baseline` + `--fail-on-new`).
- "Plan this upgrade" — then `deps-watch upgrade` renders an upgrade-knowledge
  package with release notes, breaking changes and a step-by-step plan.

Prefer a language-native tool (`cargo outdated`, `npm outdated`,
`bundle outdated`) when the project is single-ecosystem and all you need is a
version list. deps-watch wins when you need several ecosystems, advisories,
licenses, yanked versions and machine-readable output from one command.

## Install

```bash
cargo install deps-watch --locked
deps-watch --version
deps-watch --help
```

## Recipes

```bash
# outdated list as JSON — the default choice for an agent
deps-watch /path/to/project --json

# human-readable text with a per-bump summary
deps-watch /path/to/project

# advisories for the versions actually in use
deps-watch . --security --json

# the whole lockfile graph, not just direct deps (slower)
deps-watch . --security --transitive --json

# consolidated audit: advisories + yanked/deprecated + licenses
deps-watch . --audit --deny-license "GPL-3.0,AGPL-3.0" --json

# unused declarations and upgrade impact
deps-watch . --usage --json

# CI gate: only findings new since the stored report, waivers honored
deps-watch . --security --json --baseline prev.json --waivers waivers.toml --fail-on-new

# several projects at once
deps-watch . --portfolio ~/src --json

# other outputs: sarif, cyclonedx, html, markdown, github, junit, openvex
deps-watch . --audit --format markdown
```

## Reading the JSON

Top-level keys: `project`, `total`, `errors`, `security_errors`, `timed_out`,
`outdated[]`, `security[]`, `unused[]`, `usage_complete`, `audit`, plus optional
`delta`, `aging`, `waivers`, `sbom_diff`.

- `outdated[]`: `ecosystem`, `name`, `current`, `latest`, `bump`
  (`major|minor|patch|null`), `repo`, `changelog`, `usage`, `impact`.
  With `--usage` come `usage{references,files,unused}` and
  `impact{files,modules,risk}`; `risk` is `high` for a breaking bump that
  touches 3+ files.
- `security[]`: `ecosystem`, `name`, `current`, `indirect`, `waived`,
  `waiver_reason`, `vulns[{id,summary,severity,aliases}]`. `indirect: true`
  means the version came from the lockfile graph (`--transitive`).
- `audit`: yanked/deprecated versions and license findings (`--audit`).
- `errors` / `security_errors` / `timed_out` mean the report is incomplete — do
  not read an incomplete report as "all clear".

`deps-watch schema` prints the JSON Schema of the same report.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | scan finished |
| 1 | some registry or OSV lookups failed |
| 2 | bad arguments |
| 3 | `--max-time` deadline hit (`timed_out: true`) |
| 4 | a gate fired: `--fail-on-new`, `--fail-on-severity L`, `--fail-on-audit` |

`--fail-on-severity` takes `low`, `moderate`, `high` or `critical`.

## Budget and network

- `--timeout SECS` per request (default 20), `--max-time SECS` for the whole
  run; `--transitive` is the expensive part on big repos — bound it first.
- Registry answers are cached on disk (TTL 1 h); the changelog cache shares the
  same directory and TTL. `--no-cache` / `--cache-ttl 0` disables both.
- Corporate networks: `--proxy`, `--no-proxy`, `--ca-cert`, `--nexus`,
  `--cargo-registry`; Nexus mirrors are auto-discovered unless
  `--no-discover-mirrors`.

## MCP instead of the CLI

`deps-watch mcp` serves the same scan over JSON-RPC 2.0 on stdio (tools
`scan_dependencies`, `upgrade_package`, `upgrade_plan`). Print a ready-to-paste
client config with
`deps-watch mcp-config --target zed|claude|opencode|vscode|codex|dsh`.
Use MCP when the client supports it; use this skill (the CLI) when it does not.

## Rules of thumb

1. Pass `--json` whenever the result is consumed by a program.
2. Check `errors`, `security_errors` and `timed_out` before reporting success.
3. Read `bump` and `impact.risk` before recommending an upgrade order.
4. Never upgrade blindly to `latest`: read the changelog entry or the rendered
   upgrade package first.
5. Advisory findings describe the version in the manifest or lockfile, not what
   is installed on the machine.
