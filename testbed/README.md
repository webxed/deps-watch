# Testbed: pinned coverage corpus

A reproducible set of real projects used to confirm that dependency discovery
and parsing cover **all nine ecosystems** and several manifest styles across
different releases. Unlike [`demo/`](../demo/), the testbed pins every project
to a full commit SHA, keeps the corpus out of git, and makes **offline,
assert-based** checks possible.

Projects are taken from the
[Top-100 by stars](https://github.com/EvanLi/Github-Ranking/blob/master/Top100/Top-100-stars.md)
where that list has a suitable repository. PHP, Ruby and Maven have no entry
there, the Top-100 C# repositories are very large, and the only Dart entry is
the Flutter SDK, so several entries are marked `extended`: they are outside the
Top-100 but keep the corpus small while still covering the ecosystem. The
`source` column records this.

## Coverage

| Slug | Ecosystem | Source | What it exercises |
|---|---|---|---|
| `react` | npm | top100 | `package.json` for a library monorepo |
| `vue` | npm | top100 | legacy Vue 2 manifest |
| `axios` | npm | extended | plain `package.json` library |
| `markitdown` | pypi | top100 | `pyproject.toml` with PEP 440 ranges |
| `yt-dlp` | pypi | top100 | runtime deps in `optional-dependencies.default` |
| `home-assistant` | pypi | extended | `requirements_all.txt` with a large pin set |
| `ollama` | go | top100 | `go.mod` and `go.sum` |
| `codex` | cargo | top100 | Cargo workspace (`codex-rs/`) |
| `tauri` | cargo | extended | Cargo workspace |
| `tauri-v1` | cargo | extended | older Tauri 1.x dependency tree |
| `composer` | composer | extended | `composer.json` |
| `commons-text` | maven | extended | `pom.xml` |
| `sinatra` | ruby | extended | `Gemfile` and gemspec |
| `localsend` | pub | extended | Flutter app `pubspec.yaml` (`app/`) |
| `command-line-api` | nuget | extended | `csproj` with `PackageReference` |

## Quick start

```bash
# 1. Download the pinned sources (no git history; tarballs by SHA).
testbed/fetch.sh

# 2. Assert parsing/ecosystem coverage (offline).
cargo test --test testbed -- --ignored --nocapture

# 2b. Optional: verify the upgrade adapters against live sources (network).
TESTBED_UPGRADE=1 cargo test --test testbed \
  upgrade_live_adapters_build_packages -- --ignored --nocapture

# 3. Optional: produce JSON reports for manual review.
testbed/run.sh --label 1.x
```

Windows:

```powershell
./testbed/fetch.ps1
cargo test --test testbed -- --ignored --nocapture
./testbed/run.ps1 -Label 1.x
```

Subsets: `testbed/fetch.sh --only axios,ollama` and
`testbed/run.sh --only axios,ollama`.

## Comparing tool versions

`run.sh`/`run.ps1` accept an explicit binary, so a corpus run can be repeated
for an older build and the JSON reports compared:

```bash
testbed/run.sh --bin /path/to/deps-watch-0.31 --label 0.31
testbed/run.sh --bin target/release/deps-watch   --label 1.x
# -> testbed/out/0.31/*.json and testbed/out/1.x/*.json
```

The corpus also pins older snapshots (`tauri-v1`, `yt-dlp`) so parsing is
exercised against different dependency versions, not only the latest trees.

## Strict and online modes

- `TESTBED_STRICT=1` makes the ignored test fail if any pinned project is
  missing from `testbed/corpus` or if an ecosystem is unrepresented.
- `TESTBED_ONLINE=1` additionally runs registry lookups through
  `scan::run` (network; prints counts, still offline-safe assertions).
- `TESTBED_AUDIT=1` runs the live `--audit` checks: consolidated advisories,
  the lockfile graph (`--transitive`), license denial and the SARIF/HTML
  exports, all against the real OSV, crates.io, npm and PyPI endpoints. The
  assertions are deterministic model invariants, not fixed live data.
- `TESTBED_UPGRADE=1` builds a live upgrade package for every adapter (Rust,
  Python, Node, Go, JDK, .NET, PHP, Ruby) from the real release sources and
  asserts the package is non-empty, strictly ordered and renders a `SKILL.md`.
  It needs no corpus — network only; assertions are model invariants, not fixed
  versions.

All four are off by default so a partial fetch stays usable and a plain run
stays offline.

## Updating pins

1. Edit `projects.tsv` (resolve a new SHA with
   `git ls-remote https://github.com/OWNER/REPO HEAD`).
2. Re-run `testbed/fetch.sh --only <slug> --force`.
3. Run the ignored test and commit the TSV change.

`testbed/corpus/` and `testbed/out/` are git-ignored; only the pinned manifest
and scripts are tracked.
