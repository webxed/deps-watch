# deps-watch — announcement texts (en)

Updated for 1.115.0. Every number is checkable in `portfolio/README.md`.

## Short social post (X / Bluesky / Mastodon)

```
deps-watch: dependency audit for 9 ecosystems in one 5.7 MB binary — no git, no daemon.

Outdated packages, OSV advisories, license allow-lists with real SPDX parsing, and
`pr-check`: would this project accept a pull request at all?

MCP server included, so an agent can run the scan itself.
https://github.com/webxed/deps-watch
```

## Reddit / HN body

I maintain deps-watch, a single-binary dependency audit for nine ecosystems (npm, PyPI,
Cargo, Go, Maven, RubyGems, NuGet, Composer, Pub). No git, no daemon, no account — it reads
manifests and asks public registries.

What it does beyond a version list:

- advisories from OSV for the versions actually in use, including the transitive graph;
- `--production-only` drops development dependencies, so a test runner advisory does not
  look like a runtime one;
- license policy with SPDX parsing: `(MIT OR Apache-2.0) AND Unicode-3.0` is not allowed by
  `MIT` alone, and a package without license metadata is `license unknown`, not "fine";
- `pr-check` reads a project's PR template, CONTRIBUTING and CLA files and says whether a
  pull request would be accepted, before one is written;
- `upgrade` renders a knowledge package with release notes, breaking changes and a plan for
  language-version migrations, not just dependency bumps.

Portfolio as proof: 233 public repositories scanned, 26,530 dependencies, 3,618 packages
with advisories, refreshed from CI with the published binary.

https://github.com/webxed/deps-watch

Feedback welcome, especially on ecosystems where the manifest parser guesses too much.

## Why we do this

We are not building another updater; we are trying to make dependency hygiene boring. Every
package left on a version with a known advisory is an easy foothold, and most of them close with
a one-line bump. If that makes the open internet a little harder to break into, the tool paid
for itself.
