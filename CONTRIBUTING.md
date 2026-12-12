# Contributing to deps-watch

Thanks for taking the time. Small, focused changes land fastest.

## Build and test

```bash
cargo build --release
bash scripts/test.sh        # fmt, clippy, tests, docs
```

Windows has two extra entry points: `scripts\test.cmd` (cmd) and `scripts/test.ps1`
(PowerShell). Add `--release` / `-Release` for a release build.

A direct `cargo build` can fail on the C code in `ring` on MSVC; use the scripts above,
which set the right toolchain flags.

## What a pull request should contain

- **One change per pull request.** Unrelated refactors and formatting sweeps make review
  expensive.
- **A test that fails without the fix** when you fix a bug.
- **No version bump for documentation.** `Cargo.toml` moves only when the binary's
  behaviour changes; a `docs:` commit leaves the version and the changelog alone.
- **Changelog entry** for anything a user can observe, in `CHANGELOG.md`, under the
  version being prepared.
- **English** for code, comments, commit messages and pull-request text.

Commit subjects follow `type: summary` (`feat:`, `fix:`, `docs:`, `ci:`, `test:`), at most
50 characters, no trailing period.

## Before opening

- Search existing issues and pull requests first.
- Run the checks above locally; there is no hidden CI magic that will fix formatting.
- If the change adds a flag or output field, run `cargo run -- --help` and
  `cargo run -- schema` and include the new surface in the README section that documents it.
- If the change touches the MCP server, verify `cargo run -- mcp` still answers
  `initialize` and `tools/list`.

## Reporting a security problem

Do not open a public issue. See [SECURITY.md](SECURITY.md).
