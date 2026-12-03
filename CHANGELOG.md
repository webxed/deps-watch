# Changelog

## 0.2.0 - 2026-12-04
- SemVer bump classification (major/minor/patch; pre-1.0 rules: 0.x minor = major).
- Parallel registry lookups (up to 8 workers).
- Optional changelog fetch (`--changelogs`) from GitHub.
- Optional security advisory check (`--security`) via OSV.dev (includes RustSec,
  GHSA and CVE), deduplicated across sources.

## 0.1.0 - 2026-12-04
- Initial release: one binary, CLI + MCP server (`scan_dependencies`).
- Manifests for Rust, Python, Dart, Node, Go, PHP, C#/.NET, Ruby.
- Registry lookups (crates.io, PyPI, pub.dev, npm, proxy.golang.org, Packagist,
  NuGet, RubyGems).
- `#![forbid(unsafe_code)]`; no git operations.
