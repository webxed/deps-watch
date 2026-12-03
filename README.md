# deps-watch (Rust)

Find available dependency updates for a project — **without touching git**.
One static binary, usable as a CLI **and** as an MCP server.

## Why

Renovate/Dependabot detect and update dependencies through git (clone, branch,
PR) and live in CI. `deps-watch` is the opposite: a small local tool that reads
the project's manifests, asks public registries for the latest version of each
direct dependency, and prints JSON. Feed the JSON to an agent for a digest.

## Build

```bash
cargo build --release      # binary in target/release/deps-watch
```

Requires Rust 1.85+. No unsafe code (`#![forbid(unsafe_code)]`).

## Usage

```bash
# human summary
deps-watch /path/to/project

# machine-readable JSON
deps-watch /path/to/project --json

# + changelogs for outdated deps
deps-watch /path/to/project --changelogs

# + security advisories (OSV.dev / RustSec)
deps-watch /path/to/project --security

# + security for the whole lockfile graph (transitive deps too)
deps-watch /path/to/project --security --transitive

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

# print the report JSON Schema
deps-watch schema

# MCP server over stdio (tool: scan_dependencies)
deps-watch mcp
```

## MCP

`deps-watch mcp` speaks JSON-RPC 2.0 over stdio. It exposes one tool,
`scan_dependencies`, with a single argument `project` (path). Register it in any
MCP client (DSH, Zed, Claude, …).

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
| Java | `pom.xml`, `build.gradle` / `build.gradle.kts` | Maven Central |

## Security

`--security` queries the [OSV.dev](https://osv.dev) API for each dependency's
current version. OSV aggregates RustSec (`RUSTSEC-*`), GitHub advisories
(`GHSA-*`), CVEs and the native feeds of the other ecosystems, so one endpoint
covers all eight registries. Findings appear under `security` in the JSON
(`id`, `summary`, `aliases`, `severity`), deduplicated across sources.

## Proxies and registry mirrors

- `--proxy URL` routes all HTTPS requests through a SOCKS5 / SOCKS4a / HTTP /
  HTTPS (CONNECT) egress proxy; credentials go in the URL
  (`socks5://user:pass@host:1080`). When `--proxy` is absent, `HTTPS_PROXY`,
  `ALL_PROXY` and `HTTP_PROXY` are used.
- `--cargo-registry URL` queries a cargo **sparse registry** (e.g. a Sonatype
  Nexus Cargo proxy, `sparse+https://…/repository/cargo-proxy/`) instead of the
  crates.io API.
- `--nexus URL` reads the Nexus repositories API
  (`GET /service/rest/v1/repositories`) and adopts proxy repositories as
  per-format mirrors (npm, PyPI, NuGet, RubyGems, Cargo, Go); PyPI uses the
  simple index, Cargo the sparse index, the rest their native API paths.

## JSON schema and cache

- `deps-watch schema` prints the JSON Schema for the `--json` report (also
  embedded at `src/report.schema.json`).
- Registry responses are cached on disk (default: `LOCALAPPDATA` on Windows,
  `XDG_CACHE_HOME`/`~/.cache` elsewhere, overridable with `--cache-dir DIR`) with
  a 1-hour TTL (`--cache-ttl SECS`); `--no-cache` disables it. Cache hits show
  `[cached]` in the progress.

## Design

- **No git.** Never runs git; reads local files and public APIs.
- **Direct deps only**, resolved from lockfiles when present.
- **Small dependency set**: `serde`, `serde_json`, `toml`, `serde_yaml`, `rustls`,
  `webpki-roots`. HTTPS is `rustls` + a hand-written HTTP/1.1 client — no
  reqwest/hyper/tokio.
- **`#![forbid(unsafe_code)]`**.

## License

MIT.
