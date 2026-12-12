# Changelog

## 1.117.1 - 2026-12-12
Security and clarity fixes found by scanning the project with itself.

- `serde_json` moves to 1.0.157, closing RUSTSEC-2026-0649, RUSTSEC-2026-0650 and
  RUSTSEC-2026-0659 (RawValue validation bypass, stack overflow on untrusted input,
  non-UTF-8 error message). These are the same advisories the scanner reports for
  projects pinned to 1.0.150–1.0.156.
- An empty scan now says `no supported manifests found under the scanned path` instead
  of reporting `scanned: 0` with no explanation, so "nothing to check" no longer looks
  like "everything is clean".
## 1.117.0 - 2026-12-12
Finding trends from the incremental history.

- `--trend` reports, for the scanned project, what the `--state` history already
  knows: how many findings are open, how many are older than 30 and 90 days, the
  median open age, how many findings the project has resolved, the median time
  to fix, and the open findings per severity. Printed as a `TREND` section and
  emitted as `trend{...}` in JSON. Needs `--state`/`--incremental` and
  `--security`/`--audit`; config key `trend`.

## 1.116.0 - 2026-12-12
EPSS exploitation estimates in the security report.

- `--epss` asks the FIRST.org API once per scan for the CVEs named by the
  advisories and adds `security[].vulns[].epss` (`score`, `percentile`): the
  30-day probability that the CVE is exploited and its percentile among aall
  scored CVEs. Advisories without a known CVE keep `epss: null`.
- `--min-epss N` (0–1) is a gate: exit 4 when any finding's EPSS probability is
  at or above `N`. Config keys: `epss`, `min_epss`. MCP argument: `epss`.
- Request chunks that fail are counted as security lookup errors, so a partial
  enrichment never looks complete; the report key includes the flag, so a cached
  report from a run without `--epss` is not reused.

## 1.115.0 - 2026-12-12
License allow-lists and groups in `--audit`.

- `--allow-license LIST` (config `allow_license`) flags any dependency whose
  license does not match the list; `--deny-license` still wins when both are
  set. With an allow-list active, a dependency whose registry entry has no
  license is flagged as `license unknown` (a data error, not silently passed).
- Entries are SPDX ids (exact or SPDX-suffix: `GPL-3.0` matches `GPL-3.0-only`)
  or named groups: `permissive`, `weak-copyleft`, `copyleft`. SPDX expressions
  are parsed with `AND`/`OR`/`WITH` and parentheses: an allow-list must satisfy
  every `AND` operand, while an `OR` needs one allowed branch. So
  `(MIT OR Apache-2.0) AND Unicode-3.0` is not allowed by `MIT` alone, and
  `MIT OR Apache-2.0` is. A deny-list stays conservative: a license reachable
  through any branch is denied. Unparseable free text (e.g. PyPI's `MIT
  License`) falls back to token matching.
- A version the registry does not publish is flagged as `license unknown (not
  published)` when an allow-list is active: the policy cannot verify it. The
  incremental report key now includes the allow-list, so switching lists cannot
  reuse a verdict computed under another policy.

## 1.114.0 - 2026-12-12
Advisory hygiene: withdrawn advisories are dropped and severities are normalized.

- OSV advisories carrying a `withdrawn` timestamp are no longer reported: a
  retracted advisory must not create a finding or trip a gate. The derived
  cache shape is bumped (`osv-vuln-v3`) so cached advisories are re-parsed.
- `security[].vulns[].severity_normalized` gives a canonical bucket
  (`critical`/`high`/`moderate`/`low`/`none`): the advisory's own severity text
  when recognized, otherwise the CVSS v3.1 band (>=9 critical, >=7 high,
  >=4 moderate, >0 low, 0 none). `null` when neither is available.

## 1.113.0 - 2026-12-12
Cargo renamed dependencies are resolved to their real crate before lookup.

- A dependency declared as `alias = { package = "real", version = ... }` is
  now queried by `real` (not the local alias), so renames such as
  `getrandom2 = { package = "getrandom", version = "0.2" }` no longer produce a
  404. The report keeps both names: `name` is the real crate, `alias` is the
  local key (the same shape npm aliases already use).
- Cargo lockfiles may list several versions of one crate; the cargo lock map
  now keeps every version and picks the one matching the manifest requirement
  (semver), so two pinned majors resolve to their own versions for both
  outdated and security checks. Transitive mode emits each locked version.

## 1.112.0 - 2026-12-12
Policy matrix: `--policy FILE` turns the one-level severity gate into a small
rules file with INFO/WARN/FAIL states, ANY/ALL aggregation and a per-state exit
code.

- Rules match on `severity` (floor), `cvss` (floor) and case-insensitive globs
  (`*`, `?`) over `ecosystem`/`package`/`advisory`; all conditions in a rule
  must hold. A bad file, state, severity or empty rule is a usage error (exit 2).
- `mode = "any"` reports the worst state among matching findings; `mode = "all"`
  reports the worst state among rules that match *every* finding.
- `[exit]` maps each state to an exit code (`fail` = 4, `info`/`warn` = 0 by
  default). Waived findings are excluded, like the other gates; without
  `--security`/`--audit` the flag prints a hint and does nothing.
- Config key `policy` names the default policy file.

## 1.111.0 - 2026-12-12
CVSS v3.1 base scores and a numeric severity gate.

- `security[].vulns[].cvss` carries the CVSS v3.1 base score (0–10) computed
  from the advisory's vector; `null` when the feed has only a v2/v4 vector or
  none. OSV supplies the vector, not the number, so the score is computed here
  following the official formula (scope-changed impact included).
- `--min-cvss N` (config `min_cvss`) exits 4 when any finding's score is
  `>= N`; waived findings are excluded, and findings without a v3 vector never
  trip the gate. Without `--security`/`--audit` it prints a hint and does
  nothing.
- `delta` findings and the `sla`/policy paths carry the score through, so
  gates share one view of a finding.

## 1.110.0 - 2026-12-11
Per-severity SLAs: a finding gets a deadline measured from the day it was first
seen, and `--fail-on-sla` turns a breach into exit 4.

- `--sla critical=7,high=30,moderate=90,low=180` (config `sla`, same syntax).
  Buckets are case-insensitive and `medium` is accepted as an alias for OSV's
  MODERATE; an unknown bucket or a bad number is a usage error, not a silent
  no-op.
- Requires `--state` (or `--incremental`) for `first_seen`; without it,
  `--sla` prints a hint and does nothing.
- The JSON gains an `sla` block: the thresholds, the clock (`now`), the breach
  count and one entry per breached finding with `age_days`, `sla_days`,
  `due_in_days` (negative once overdue), `first_seen` and `last_seen`. The text
  report prints a summary line and the worst breaches.
- A finding is due on the day the threshold is reached (`age == sla_days`), not
  a day early; new findings start at age 0.
- `fail_on_sla` joins the other gate defaults in `.deps-watch.toml`.

## 1.109.0 - 2026-12-11
The finding identity is part of the contract: every advisory in the JSON now
declares the `fingerprint` the rest of the tool already used, and the schema
accepts it.

- `security[].vulns[].fingerprint` is documented and required in
  `report.schema.json`; before this, a real report with advisories violated its
  own schema (`additionalProperties: false`).
- The value is the stable finding id — `ecosystem:package:advisory`, advisory
  canonicalised to a CVE/RUSTSEC alias — shared with `--baseline`, waivers and
  SARIF `partialFingerprints`.
- A contract test now validates the real `security`/`vulns` shape against the
  schema, so this drift cannot come back.

## 1.108.0 - 2026-12-11
`pr-check` stops guessing and `purl` gets the last normalisation details right.

- An existing local path always wins over `owner/repo` syntax, so a checkout in
  a directory tree like `team/project` is read locally instead of being sent to
  GitHub.
- A present `CLA*` file is a `gated` signal even when its text never spells
  "CLA"; naming the file is the project's statement of policy.
- For `owner/repo`, a `PULL_REQUEST_TEMPLATE/` directory as well as root and
  `docs/` templates, `CONTRIBUTING` and `CLA` are read, so the remote and local
  verdicts agree.
- `purl` normalises PyPI names the way the index does (`Django` →
  `pkg:pypi/django@...`) and marks a Maven package without a group as
  `generic` instead of emitting an invalid Maven purl.

## 1.107.0 - 2026-12-11
`outdated[]` and `security[]` entries carry a `purl` identity.

- Every record now has `purl` (`pkg:npm/lodash@4.17.20`, `pkg:maven/group/artifact@1.0`,
  `pkg:npm/%40scope/name@1.2.3`), the stable identity CycloneDX, SARIF and OSV use.
- The generator moved to `model::purl` and is shared with the CycloneDX/OpenVEX
  exports, so one mapping applies everywhere.
- The report schema documents and requires the field.

## 1.106.0 - 2026-12-11
`deps-watch pr-check` says whether a pull request would be welcome before one
is opened.

- `pr-check <path|owner/repo> [--json] [--offline]` reads PR templates,
  `CONTRIBUTING*`, `CLA*` and workflow files and answers `open`, `gated` or
  `unknown` with the reasons and the requirements it found.
- Detects invitation-only policies, CLA requirements (including a CLA-assistant
  workflow), a pinned base branch and required issue links; lists PR-template
  checkboxes as requirements.
- `unknown` is reported when nothing says either way, or when a remote lookup
  fails or is skipped with `--offline` — never a guess.
- Read-only: no writes and no registry requests. `--json` follows
  `src/prcheck.schema.json`; `pr-check --schema` prints it.

## 1.105.0 - 2026-12-11
The dev/production, alias, unresolved-lookup and Dependabot fixes now report
what they claim to, including on mixed-version and multi-directory projects.

- `--production-only` no longer drops a production declaration when the same
  package is also listed as a development dependency. Declarations are filtered
  before de-duplication, and a package with several installed versions keeps
  every version, each with its own role.
- Two npm aliases that point at different versions of one real package are both
  kept and checked; de-duplication keys on name, version and alias instead of
  the name alone.
- A tilde range such as `~3.10.1` is a version, not a local path: only `~/dir`
  is treated as one. Such a dependency is looked up instead of being reported as
  `skipped`.
- Dependabot policy is applied to the manifest it belongs to: several
  `updates:` blocks per ecosystem each contribute their directories, and an
  `ignore` rule only affects its own directory. `allow` limits actionable
  updates, `ignore.versions` matches the available version (exactly, or with a
  SemVer operator) instead of every update, and `dependency-name` accepts `*`
  wildcards. `applied_rules` counts distinct rules that suppressed something.
- Settings a scan cannot apply (`schedule`, `groups`, …) are reported in
  `dependabot.not_applicable` and in the text summary instead of being dropped.
- A missing `latest` tag on a packument that does list versions, or a response
  shaped like something else, stays an error; only a genuinely empty package is
  `unknown`. Local specs also carry `source: "local"` in `lookup_errors`.
- The `lookup_errors` schema documents the optional `source`, and the changelog
  names the real gate flag (`--max-major`, not `--fail-on-major`).
`--respect-dependabot` reads `.github/dependabot.yml` and applies its policy.

- A scan keeps only dependencies whose manifest sits in the directories the
  config lists for their ecosystem, so a repo with per-package configs is
  scanned where Dependabot looks.
- An update that matches an `ignore` rule (dependency-name plus update-types) is
  moved out of `outdated` into a `dependabot.ignored` list and no longer counts
  toward `--fail-on-major`.
- The JSON gains a `dependabot` block only when the policy is applied, so output
  is byte-identical to today without the flag; the text prints a one-line
  summary.
- Off by default; enabled by `--respect-dependabot` or `DEPS_WATCH_DEPENDABOT=1`.
  A malformed or unsupported config yields warnings, never a failure.

## 1.103.0 - 2026-12-11
Dependencies the registry cannot resolve no longer pollute the error count.

- An npm name that is registered but has no published version (`versions: {}`,
  no `dist-tags`) is reported as `unknown` ("not published in this registry")
  instead of a lookup error; `errors` now counts only genuine failures.
- A `file:`, `link:`, `workspace:`, `portal:` or bare-path npm dependency is
  never queried; it is listed with status `skipped`.
- Each `lookup_errors` entry gains `status` (`error` / `unknown` / `skipped`),
  the text report groups them under separate headings, and the JSON schema
  documents the values.

## 1.102.0 - 2026-12-11
npm alias dependencies are resolved to the real package instead of being queried under the alias and reported as 404.

- A spec like `"typescript6": "npm:typescript@6.0.3"` is parsed into the real
  package (`typescript`), the range (`6.0.3`) and the alias (`typescript6`).
  The registry and OSV lookups use the real name, so the dependency is actually
  checked  and is no longer a lookup error.
- `package-lock.json` aliases are followed too: a `node_modules/<alias>` entry
  with a `name` field resolves to the real package, including in the transitive
  graph.
- The outdated record gains `alias` (null when there is none); the text and
  Markdown rows show it next to the real name.
- Adding `alias` to the public `Dep` and `Outdated` structs is a minor break for
  external struct literals.

## 1.101.0 - 2026-12-11
The report separates development from production dependencies, and `--production-only` gates a release on shipped code alone.

- Every `outdated` and `security` record carries `dev`: `true` for a
  development-only dependency, `false` for production, `null` when the ecosystem
  cannot tell. Manifests tag the section (npm `devDependencies`, Cargo
  `[dev-dependencies]`, composer `require-dev`, pubspec `dev_dependencies`, Maven
  `<scope>test</scope>`); npm's `package-lock.json` also marks transitive
  packages. Python extras, Cargo `[build-dependencies]` and the other lockfiles
  stay `null` rather than guess.
- `--production-only` (alias `--exclude-dev`) drops confirmed `dev: true`
  packages from the report, the registry and security scans, and the
  `--fail-on-*` gates. Unknown-role packages are kept, so an incomplete signal
  never hides an advisory, and a package reachable from both paths stays
  production.
- `security_summary` gains `production`, `development` and `role_unknown`; the
  text summary line shows the split; `risk.factors` counts
  `development-only dependency (-10)`.
- Adding `dev` to the public `Dep`, `Outdated`, `SecurityFinding` and `TransDep`
  structs is a minor break for external struct literals.

## 1.100.0 - 2026-12-11
Packages with huge registry documents are no longer dropped, and a failed lookup names itself.

- npm resolves the latest version from `/{name}/latest` — a few KB even for
  packages whose full packument is tens of megabytes (`vite` is 39 MB). The
  packument is still the fallback for registries without that route.
- `DEPS_WATCH_MAX_BODY_BYTES` raises the 32 MiB response cap (clamped to
  1 MiB–512 MiB) for registries that genuinely need a larger document.
- The JSON report gains `lookup_errors`: every failed registry lookup with
  ecosystem, package and reason. `errors` stays the count, so a partial scan
  can no longer hide *which* packages were skipped; the text report lists them
  too.

## 1.99.0 - 2026-12-10
`--update` checks for a newer release and prints Cargo and Git update steps.

- `deps-watch --update` asks crates.io and the GitHub releases API for the latest
  version, compares it with the running binary, and prints instructions for
  `cargo install deps-watch --locked --force` and for a Git checkout.
- `--update --json` emits the same report as JSON; `--update --offline` prints
  the instructions without network access. The command never changes the
  installed binary.
- `--help`, the README install and usage sections document the flag.

## 1.98.0 - 2026-12-10
Options that need another option now say so, and missing arguments print usage.

- The scan prints a hint before it starts when an option cannot take effect on
  its own: `--changelogs` needs JSON output, `--transitive`, `--baseline`,
  `--waivers` and the `--fail-on-*` gates need `--security` or `--audit`, aging
  needs `--state`/`--incremental`, metrics sub-flags need a sink, and
  `--changed-files` needs a json, markdown or github report.
- Hints that already existed now accept `--audit` as equivalent to `--security`,
  so `--audit --baseline` or `--audit --waivers` no longer warns incorrectly.
- `--help` gains an `OPTION DEPENDENCIES` section, a missing `<project>` prints
  focused usage, and `cache`, `config` and `upgrade` print their help instead of
  a bare error when the action or argument is missing.
- README documents the command and option tree.

## 1.97.1 - 2026-12-10
Keep-alive connections preserve bytes between consecutive HTTP responses.

- Keep chunked responses out of the connection pool because decoding may read
  into the following response; bound `Content-Length` reads and drop connections
  when response bytes were already read past the declared body.

## 1.97.0 - 2026-12-10
PR metadata names the manifests a pull request touched, without running git.

- `--changed-files FILE` reads a newline- or NUL-separated list (for example the
  output of `git diff --name-only`) and reports which of those paths are
  manifests under the project, matching relative and absolute paths.
- `--format markdown` adds a "Changed manifests" section before the footer,
  `--format github` emits one `notice` annotation per manifest, and `--json`
  adds a `changed_manifests` array. The tool never runs git: the CI job supplies
  the list, and delivery stays a wrapper around the report.

## 1.96.0 - 2026-12-10
A transitive advisory now lists every dependency chain that pulls the package in.

- `--security --transitive` records all shortest dependency chains per Cargo
  package, not just the first, and emits them as `paths` on each finding. The
  existing `path` stays the primary (first) chain, so consumers are unchanged.
- Fan-in is capped at five paths per package and each chain at sixteen names,
  so a dense graph cannot grow the report without bound.
- Findings that describe the same package version are collapsed into one, with
  their paths and advisories merged; reports assembled from several sources stay
  duplicate-free.
- `paths` is available in `--json`, the report schema, and the MCP `explain`
  tool; older reports without the field still load.

## 1.95.0 - 2026-12-10
Chunked response bodies are decoded as they arrive, with an early size limit.

- `Transfer-Encoding: chunked` bodies are decoded straight from the wire into
  one buffer instead of buffering the raw chunk framing and re-parsing it on
  every read. Peak memory is the decoded body plus the read buffer, and the cap
  applies to the decoded bytes, so an oversized body is rejected before its
  data is buffered.
- Chunk-size and trailer lines are bounded, so a hostile server cannot grow a
  single header line without limit.

## 1.94.1 - 2026-12-10
A corrupted or stale parsed advisory no longer fails a warm OSV lookup.

- The structural cache now ignores a `derived` value that does not deserialise
  (hand-edited, written by an older model) and re-parses the raw body instead,
  so only an unparseable body is an error. The freshly parsed value is stored
  back, healing the entry.
- `derived` payloads read back from disk are held to the same `MAX_DERIVED_BYTES`
  cap as ones written in-process.

## 1.94.0 - 2026-12-10
Warm scans reuse the parsed advisory instead of re-parsing the cached OSV body.

- The conditional HTTP cache can now store a parsed view next to each body,
  keyed by a caller's shape tag. A fresh `200` body clears it, so a derived view
  can never describe bytes that have since changed.
- OSV `/v1/vulns/{id}` advisories use it: a `304 Not Modified` revalidation now
  deserialises the remembered `Vuln` instead of re-parsing the JSON, and a warm
  scan no longer depends on the exact advisory format. Registry latest-version
  lookups were already structurally cached (`cache.rs`).
- `deps_watch_lookup_structural_cache_hits_total` counts those hits in both the
  Prometheus and OTel encodings.

## 1.93.0 - 2026-12-10
Registry lookups are a shared queue, so a slow registry no longer idles the pool.

- The static per-worker split is replaced by a shared, priority-ordered work
  queue. Each worker drains one host (host affinity) and, when its host runs
  dry, steals the next item from the busiest host that still has work, so a
  throttled registry cannot leave its neighbours without jobs.
- Workers that finish their share wait for the last in-flight request; that wait
  is exposed as `deps_watch_idle_worker_micros_total` in both the Prometheus and
  OTel encodings.
- `deps_watch_scan_batches_total` / `..._batched_dependencies_total` now count
  host work groups rather than static worker batches.

## 1.92.0 - 2026-12-10
Risk-first scheduling keeps the findings that matter when a scan is cut short.

- Registry lookups are now a priority queue per host: a dependency with a known
  advisory is scheduled first, then a direct one, then the rest. Host affinity
  is unchanged, so a mixed project still queries different registries in
  parallel.
-  Advisories run before registry metadata, so a `--max-time` deadline that lands
  during metadata still returns the security findings instead of discarding
  them together with the unfinished lookups.
- When the deadline fires, the completed lookups are the highest-priority ones,
  so the report keeps the versions that matter rather than the first ones that
  happened to sort by name.

## 1.91.0 - 2026-12-10
Repeat scans remember definitive "not here" answers for a short TTL.

- A registry `404`/`410` is cached process-locally, so a repeated portfolio scan
  does not re-ask a host about a package it already found missing.
- An OSV query that authoritatively returns no advisories is cached the same
  way, and those targets are skipped from the next batched request.
- Only definitive missing answers are cached; transport failures and server
  errors are never remembered, so an outage cannot become a false "missing".
- `deps_watch_lookup_negative_cache_hits_total` counts the answers served from
  the negative cache in both the Prometheus and OTel encodings.

## 1.90.0 - 2026-12-10
Per-host request pacing is a token bucket and retries use full jitter.

- The fixed per-host gap is replaced by a token bucket: a small burst may start
  immediately, then one token refills per pacing gap, so steady-state rate is
  unchanged and workers queue cleanly instead of synchronising.
- `429` retries without a usable `Retry-After` now use full-jitter exponential
  backoff (uniform in `[0, base]`), spreading retries from many workers. A real
  `Retry-After` hint is still honoured exactly.
- The AIMD per-host concurrency gate and the learned `429`/`503` penalty still
  apply on top; no new flag is required.

## 1.89.0 - 2026-12-10
Metrics can be exported as OTLP/JSON for OpenTelemetry collectors.

- `--metrics-format otel` (alias `otlp`) makes `--metrics-file`/`--metrics-push`
  emit an OTLP/HTTP `ExportMetricsServiceRequest` payload with
  `application/json` content type, instead of the default Prometheus text.
- The OTel payload mirrors every Prometheus series: report fields are gauges,
  the process-wide lookup counters are cumulative monotonic sums, and metric
  names and labels are identical so both encodings describe the same data.
- `prometheus`/`prom` stays the default, so existing pipelines are unchanged.

## 1.88.0 - 2026-12-10
Policy gates can be set in `.deps-watch.toml`.

- `fail_on_severity`, `fail_on_new`, `fail_on_audit` and `fail_on_unknown` join
  `max_major`/`deny_license` as config defaults for the existing `--fail-on-*`
  gates, so a project's CI policy lives with the project.
- A command-line flag still wins; `config explain` now lists all four gates and
  whether they came from config or the default.

## 1.87.0 - 2026-12-10
A project can be watched on an interval with change notifications.

- `watch <project> [--interval SECS] [--once] [--max-runs N]` scans periodically
  and emits one JSON event per run: a `snapshot` first, then `delta` against the
  previous run (new/fixed advisories, added/removed outdated dependencies).
- Events go to stdout or an append-only `--jsonl FILE`, and each event can be
  `POST`ed as JSON to an `https://` `--webhook URL`.
- The loop uses the synchronous scan pipeline, so it needs no runtime; `--once`
  and `--max-runs` bound it for CI and tests.

## 1.86.0 - 2026-12-10
Export a scan report as VEX to record advisory status.

- `--format openvex` emits an OpenVEX 0.2.0 document: each advisory is one
  statement keyed by its canonical id and the package's purl.
- An advisory covered by an active waiver becomes `not_affected` (risk
  accepted) with the waiver reason, so accepted risk is auditable; everything
  else is `affected`, and a known fix becomes an `action_statement`.
- The document timestamp honours `SOURCE_DATE_EPOCH` for reproducible output.

## 1.85.0 - 2026-12-10
A scan report can be turned into a recommended update order.

- `plan REPORT.json [--json]` reads a scan report (`scan --json`, or `-` for
  stdin) and prints updates in three phases: security findings by risk (a known
  fix ahead of none), then safe patch/minor updates, then breaking major ones.
- Within security, direct findings rank above transitive ones; unused
  dependencies (`--usage`) rank lower in every phase.
- Each step names a target version — the newer of the advisory fix and the
  latest release — and the reasons it was ordered there.

## 1.84.0 - 2026-12-10
A scan's settings can be explained from the outside.

- `config explain [--config FILE] [--project DIR] [--json]` shows the value of
  every setting a scan would use and its source: `env` (a `DEPS_WATCH_*` or
  proxy variable), `config` (`.deps-watch.toml`), or `default`.
- It discovers the config the same way `scan` does and prints the resolved path;
  an explicit `--config` that is missing or malformed is an error, while a
  broken discovered config is reported and skipped.

## 1.83.0 - 2026-12-10
Traces can be recorded without keeping response bodies.

- `--metadata-only` (with `--record`) stores a SHA-256 and byte length per
  response instead of the body, so a recording never holds sensitive payloads.
  The file is marked `metadata_only`, and such a trace cannot be replayed — a
  replay attempt fails loudly instead of answering with a digest.
- A recording cannot switch modes: recording metadata over a full trace (or the
  reverse) is rejected, so bodies and descriptors never mix.

## 1.82.0 - 2026-12-10
A scan can be recorded once and replayed without a network.

- `--record FILE` stores every HTTP reply, keyed by method, URL and a hash of
  the request body; repeated runs extend the same recording.
- `--replay FILE` answers the same requests from that file and never opens a
  socket. A missing key is an explicit `replay:` error, never a silent network
  fallback. Pair with `--no-cache` so every lookup is actually replayed.
- `--record` and `--replay` are mutually exclusive; `--record` cannot be paired
  with `--offline`, which would have nothing to record.

## 1.81.0 - 2026-12-10
Cache snapshots move between machines as one JSON bundle.

- `cache export [--cache-dir DIR] [--out FILE]` writes the registry, changelog,
  HTTP and upgrade-note caches into a single `deps-watch-cache` JSON file
  (stdout when `--out` is absent).
- `cache import FILE [--cache-dir DIR]` merges a bundle back into the cache;
  `-` reads stdin. An entry already on disk with an equal or newer timestamp is
  kept, so an import never rolls a fresher entry back.
- In offline mode the HTTP cache now keeps bodies past its 7-day age cap, so a
  snapshot older than a week still answers an air-gapped scan.
- Unsafe note filenames in a bundle are rejected, so an import cannot write
  outside `upgrade-notes/`.

## 1.80.0 - 2026-12-10
Offline mode makes a scan possible without any network access.

- `--offline` (and `DEPS_WATCH_OFFLINE` for the MCP server) is a process-wide
  switch: the HTTP layer refuses every request and serves only bodies already in
  `http_cache`; the registry, changelog and HTTP caches keep serving entries past
  their TTL instead of refreshing.
- A cache miss under `--offline` surfaces as a lookup error marked `unknown`, not
  as "up to date", so a stale report never hides a gap.
- The JSON report gains an `offline` boolean (also in the schema) so downstream
  tooling can tell a cache-only run from a networked one.

## 1.79.0 - 2026-12-10
Two MCP tools cover portfolio scanning and upgrade impact.

- `portfolio_scan` (`root`) wraps portfolio mode: it discovers every project
  under a directory and returns the aggregate (per-project counts, shared
  dependencies, outdated union) as text and `structuredContent`. It accepts the
  same security/usage/timeout flags as `scan_dependencies` and honours
  cancellation.
- `dependency_impact` (`project`, `package`, optional `ecosystem`, `bump`,
  `breaking`) reuses the usage map and returns references, touched files,
  top-level modules and a coarse `low`/`medium`/`high` risk for upgrading one
  direct dependency. `unused` is `null` when the ecosystem is unmatchable or the
  tree was only partially read.

## 1.78.0 - 2026-12-10
Scan results stay addressable as MCP resources.

- `scan_dependencies` now adds `scan_id` to its result and keeps the most recent
  eight reports in memory.
- `resources/list` advertises `deps-watch://scan/{id}/report`, `.../findings`
  and one `.../dependency/{index}` per security finding; `resources/read` serves
  the stored JSON, so an agent can re-read just one finding without scanning
  again. Unknown or evicted ids return a `-32002` error.

## 1.77.0 - 2026-12-10
Long MCP scans can report progress and be cancelled.

- `tools/call` honours `params._meta.progressToken`: while a scan runs, the
  server emits `notifications/progress` (throttled to ~5% of each stage, with
  `lookups`, `security` and `changelogs` phases) so a client can show a live
  progress bar.
- `notifications/cancelled` with a matching `requestId` flips a cooperative
  flag: the scan stops before the next network item and returns its partial
  report with `cancelled: true`, so the client can tell it apart from a complete
  or timed-out scan. `scan::Options` gains `cancel` and `progress` hooks for
  library callers.

## 1.76.0 - 2026-12-10
MCP tool results carry structured content alongside the text block.

- `scan_dependencies`, `compare_baseline` and `explain_finding` now also return a
  `structuredContent` object (the same JSON the text block prints), so an MCP
  client can read the result without parsing the text. The text block is still
  present, so clients that ignore the new field are unaffected.

## 1.75.0 - 2026-12-10
Two local MCP tools work on saved JSON reports, no network.

- `compare_baseline` (`current`, `baseline`) diffs two reports and returns the
  `new`/`fixed`/`still_open` security delta — the same shape `--baseline` uses.
- `explain_finding` (`report`, `package`, optional `version`) returns one package's
  risk score and factors, advisories (severity, fix, publish date), usage,
  dependency path and provenance, plus its `outdated` upgrade entry.

## 1.74.0 - 2026-12-10
The MCP server ships a ready-made dependency-digest prompt.

- `prompts/list` advertises `deps_digest`; `prompts/get` renders a scenario that
  tells the agent which `scan_dependencies` call to run (security, transitive,
  usage, changelogs) and how to summarize updates and risk.
- Takes a required `project` argument and an optional `focus` (`all`,
  `security`, `updates`); missing `project` or an unknown prompt is a `-32602`
  usage error. The `initialize` capabilities now advertise `prompts`.

## 1.73.0 - 2026-12-10
Security findings can say where a Cargo package came from.

- Each finding now carries `provenance: { source, checksum, changed }` when
  `Cargo.lock` records it: `crates.io`, a registry/git URL, or `local`, plus the
  lockfile checksum. Other ecosystems stay `null`.
- With `--baseline`, `changed` is true when the same package version had a
  different source in the baseline report, and text output appends
  `(source changed)` — a supply-chain signal that a mirror or git source moved.

## 1.72.0 - 2026-12-10
Security findings carry an explainable risk score.

- Every finding gets `risk: { score, level, factors }`, a 0–100 value summed
  from severity, direct/transitive exposure, source usage (production vs
  tests/unused), fix availability, advisory age and the number of advisories.
  Each contribution is named in `factors`, so a high score is always traceable.
  Text output appends `risk <level> <score>` to the SECURITY line.
- Advisory details now keep the first fixed version
  (`affected[].ranges[].events[].fixed`) and publish date (`published`, falling
  back to `modified`); both feed the score.

## 1.71.0 - 2026-12-10
Transitive advisories show how they are reached.

- With `--security --transitive`, Cargo findings now carry a `path`: the
  shortest chain of package names from the first direct dependency down to the
  vulnerable package (for example `["reqwest", "h2"]`). Text output appends
  ` via reqwest → h2`. Direct dependencies keep an empty path.
- Best-effort and Cargo-only: it walks `Cargo.lock` edges from local roots,
  resolves variants at their first matching edge, and leaves other ecosystems
  with no path.

## 1.70.0 - 2026-12-10
Advisories explain how reachable the vulnerable package is.

- Each *direct* security finding now carries a `usage` block (`references`,
  `files`) when `--security` runs with `--usage`, reusing the source-reference
  scan. An advisory on a package nothing imports is an easy removal; transitive
  findings stay `usage: null` (not named in source) and keep the
  `(transitive)` tag. Text output gains `(used in N file(s))` / `(unused)`.

## 1.69.0 - 2026-12-10
Security checks now say what they actually established.

- New `security_summary` in the JSON report (`targets`, `safe`, `vulnerable`,
  `unknown`, `skipped`, `truncated`). The old shape only listed packages with
  advisories, so a lookup that failed or was skipped looked exactly like a clean
  package. `safe + vulnerable + unknown + skipped == targets`, and the text
  report prints the same breakdown.
- New `--fail-on-unknown` (exit 4) for CI: fails when `--security` leaves any
  target `unknown` (OSV outage/timeout) or `skipped` (deadline), so a partial
  check can never pass as "no vulnerabilities".

## 1.68.3 - 2026-12-10
Advisory summaries keep no trailing whitespace.

- `security::parse_vuln` trims trailing whitespace from the OSV `summary`
  before it reaches the report, so text reports no longer end a finding line
  with a stray space. The three Kotlin demo reports were regenerated by hand
  (six lines).

## 1.68.2 - 2026-12-10
No worker idles when there is work for everyone.

- `scan::plan_batches` now guarantees a non-empty batch for every worker when
  there are at least as many registry lookups as workers. The
  `ceil(total / workers)` target alone could leave a worker empty with lumpy
  ecosystem buckets (sizes `[4, 1]` split four ways gave `[2, 2, 1, 0]`); an
  idle worker now borrows one lookup from the most loaded batch.

## 1.68.1 - 2026-12-10
Timeouts also back off the per-host concurrency cap.

- A transport failure (connect error, read timeout, broken connection) now
  halves the per-host cap just like a `429`/`503`, instead of freeing the slot
  with no feedback to the AIMD gate. The cap still bottoms out at one and grows
  back on consecutive `2xx`, so an overloaded or unreachable host stops
  accumulating in-flight requests.

## 1.68.0 - 2026-12-10
Lookup counters show where the scan spends its requests.

- `metrics` now records process-wide lookup counters and exports them in the
  Prometheus text exposition (`--metrics-file` / `--metrics-push`):
  `deps_watch_http_requests_total`, `_revalidated_total`,
  `_body_cache_hits_total`, `deps_watch_lookup_coalesced_total`,
  `_registry_cache_hits_total`, `deps_watch_http_body_bytes_total` and the scan
  batch counters. Cache hit ratio and coalescing rate are derivable from them
  without a new flag.
- Per-host request counts and reply latency:
  `deps_watch_http_requests_by_host_total{host}` and
  `deps_watch_http_request_micros_by_host_total{host}`.
- Report gauges are unchanged; the counters carry no `project` label because
  they describe the process, not one report, and are typed `counter`.

## 1.67.0 - 2026-12-10
One throttled host no longer ties up every worker.

- Per-host in-flight cap with AIMD: each host starts at four concurrent
  requests, a `429`/`503` halves its cap (down to one) and eight consecutive
  `2xx` replies raise it by one (up to sixteen). Pacing still spaces request
  starts; the cap bounds how many are outstanding at once, so a slow or
  rate-limiting registry stops accumulating an open connection from every
  worker, and from every concurrent MCP tool call.
- The slot is taken before pacing and released as soon as the reply is read, so
  a `429` backoff sleep never keeps a slot.
- The cap is independent of `--host-gap`, so it still protects a host when
  pacing is switched off.

## 1.66.0 - 2026-12-10
Mixed-ecosystem scans reach the registries in parallel.

- New `scan::plan_batches`: registry lookups are grouped by ecosystem and dealt
  to workers largest-first, so each worker keeps to one registry while the pool
  is wide enough. Previously a plain strided split sent every worker into the
  same host first, which the per-host pace serialises, leaving other registries
  idle; a project mixing Cargo, npm, PyPI and friends now queries them
  concurrently.
- A single dominant registry (the common Cargo-only project) is still split
  across the whole pool, so nothing regresses when there is only one host to
  talk to, and no worker is left empty.
- Loads stay within one task of `ceil(total / workers)`, so the slowest worker
  is bounded by balance rather than by the order manifests happened to yield.

## 1.65.0 - 2026-12-10
Conditional HTTP cache cuts repeat downloads.

- New `src/http_cache.rs`: the last GET body per URL is stored with its
  `ETag` / `Last-Modified`; the next request sends `If-None-Match` /
  `If-Modified-Since`, and a `304 Not Modified` is answered from the cached
  bytes. A body is never served without a successful revalidation, so the
  cache adds no staleness — it only saves bandwidth.
- `http::https_get_addr` and the plain-HTTP branch of `http::get_url` persist
  `200` replies that carry a validator and answer `304` from the cache.
  Responses without validators are not stored: they could never revalidate.
- Same lifecycle as the other caches: `<cache-dir>/http-cache.json`, capped at
  256 URLs and 32 MiB (8 MiB per body), entries not revalidated for 7 days are
  dropped, and `--no-cache` disables it together with the registry and
  changelog caches.
- Covers registry metadata and changelog fetches, so a TTL-expired lookup now
  costs a conditional request instead of a full download.

## 1.64.0 - 2026-12-10
Identical concurrent lookups cost one request.

- New `src/flight.rs`: a single-flight coalescer keyed by operation. When
  several worker threads ask for the same registry row or changelog at once,
  the first becomes the leader, the rest wait and share its result instead of
  issuing duplicate requests. Used by `registry::query` (key: source,
  ecosystem, name) and `changelog::fetch` (key: repository).
- The MCP server answers requests on a worker pool and the changelog stage
  fans out over repositories that repeat across dependencies, so bursts of the
  same key were previously duplicated request-for-request. Coalescing is
  in-flight only — a finished key is forgotten and later calls still hit the
  on-disk TTL cache. A panicking leader cannot wedge waiters: the slot is
  marked aborted and they retry.
- `manifest::scan` de-duplicates direct dependencies by `(ecosystem, name)`,
  so within one project the coalescer only collapses real bursts (MCP
  concurrency, shared changelog repositories); it never changes results.

## 1.63.0 - 2026-12-09
The CLI ships its own agent skill.

- `deps-watch skill` prints an embedded `SKILL.md` — when to use the tool, the
  recipe commands, the `--json` contract and the exit codes — so an agent can
  drive the CLI without an MCP client. The document is compiled into the binary
  (`src/skill.rs` + `skill/SKILL.md`), so it always matches the shipped version.
- `--help` lists the new subcommand; `--no-cache` now says it disables the
  changelog cache too, and the duplicated `--fail-on-new` / `--fail-on-severity`
  lines are gone.

## 1.62.0 - 2026-12-09
Named Gradle catalogs resolve under their real accessor.

- `settings.gradle` / `settings.gradle.kts` is now read for
  `create("<name>") { from(files("<path>")) }` pairs, so a catalog is named by
  the accessor Gradle actually exposes instead of by its filename. A catalog
  like `create("companyLibs") { from(files("gradle/shared.versions.toml")) }`
  used to look for `sharedLibs.*` and lose every dependency; it now resolves
  `companyLibs.*`. Without a matching `create(...)`, the filename-derived name
  is still the fallback.

## 1.61.0 - 2026-12-09
Gradle version catalogs are dependencies too.

- `gradle/libs.versions.toml` is parsed now (`[versions]`, `[libraries]`,
  `[plugins]`, `[bundles]`), and `libs.*` accessors in `build.gradle(.kts)` are
  resolved to real `group:artifact:version` coordinates. Every `*.versions.toml`
  found in `gradle/` gets the accessor name Gradle derives from it
  (`benchmark-libs` -> `benchmarkLibs`), so named catalogs resolve as well.
  On Signal-Android this replaced the four literal coordinates that used to be
  found with 173 dependencies from its four catalogs.
- `libs.plugins.*` resolves to the plugin marker artifact, and
  `libs.bundles.*` expands to its member libraries. Version-less (BOM-managed)
  and dynamic (`1.+`, ranges, `${...}`) entries are skipped because there is no
  exact version to compare with a registry.
- Maven lookups fall back to Google Maven for `androidx.*`, `com.android.*`,
  `com.google.android.*`, Firebase and GMS artifacts, and to the Gradle Plugin
  Portal for `*.gradle.plugin` markers and `*.gradle` groups, so those no longer
  fail with 404.
- Maven versions semver rejects (`4.12`, `3.51.3.0`, `1.9.kotlin12`) are compared
  segment by segment instead of as strings: the old fallback ranked `4.9` above
  `4.12` and `3.8.9.1` above `3.51.3.0`.
- The incremental-state fingerprint now covers `*.versions.toml`.

## 1.60.0 - 2026-12-09
The crate ships from crates.io.

- `deps-watch` is published on crates.io, so `cargo install deps-watch --locked`
  works without cloning and docs.rs builds the API documentation. Previously the
  README advertised the command but the crate was never uploaded.
- The published package carries `keywords` and `categories` and an `exclude`
  list: 48 files / 265 KiB instead of 282 files / 3.9 MiB. `demo/`, `tests/`,
  fixtures, `testbed/`, `assets/` and the local skill sources stay in the
  repository and out of the archive.
- The release workflow gained a `publish-crate` job that publishes on a `v*`
  tag, skips versions crates.io already has, and keeps failing crates.io from
  blocking the binary release.
- The CI MSRV job now installs the exact `1.100.1` toolchain instead of relying
  on the runner default, so the minimum-version gate cannot silently drift.

## 1.59.0 - 2026-12-09
A Docker Compose stand for the network model.

- `demo/stand/` brings up an egress proxy (squid), Nexus, a static Go proxy and
  Pushgateway on loopback ports. A one-shot provisioner accepts the Nexus CE
  EULA, enables anonymous mirror discovery and creates the `go-proxy` repository.
- The stand verifies that external requests are proxied while the local contour
  (Nexus, Go proxy, Pushgateway) is reached directly, and that `--nexus` mirror
  discovery and `--metrics-push` work end to end.

## 1.58.0 - 2026-12-09
The MCP server applies the same network settings as a CLI scan.

- `deps-watch mcp` now honors the egress proxy from `HTTPS_PROXY`, `ALL_PROXY`
  or `HTTP_PROXY`; previously it always connected directly, silently ignoring a
  configured proxy.
- The bypass list comes from `NO_PROXY` (or `no_proxy`) and can be disabled with
  `DEPS_WATCH_PROXY_ALL=1`, so local mirrors and the automatic LAN contour keep
  the same routing under MCP.
- The nearest `.deps-watch.toml` is discovered from the working directory, and
  `no_proxy`, `resolve`, `dns_servers`, `dns_search`, `dns_tls` and `hosts_file`
  apply to MCP tool calls; `DEPS_WATCH_DNS`, `DEPS_WATCH_DNS_SEARCH`,
  `DEPS_WATCH_DNS_TLS` and `DEPS_WATCH_HOSTS` are read as well.
- Precedence stays CLI flag > environment > config. All of it goes through one
  shared `net` module, so the CLI and the MCP server cannot drift apart again.

## 1.57.1 - 2026-12-09
DNS answer hardening and test cleanup.

- DNS responses are rejected when the echoed question name does not match the
  query, not only when the transaction id differs.
- The resolver's TTL is capped by the shortest TTL on the followed CNAME chain,
  not only by the A/AAAA records.
- A `hosts` lookup no longer stores its cache entry if the configured path
  changed while the file was being read.
- The hosts unit tests remove their temporary directory when they finish.

## 1.57.0 - 2026-12-09
Per-server DNS transport and a content-aware hosts signature.

- DNS servers now keep their own transport, so a plain and a DNS-over-TLS
  server can be mixed in one `--dns-server` list (for example
  `--dns-server 10.0.0.53,tls://1.1.1.1`). A `--dns-tls` default still applies
  to servers given without a `tls://` prefix.
- `--no-dns-tls` forces plain DNS even when `dns_tls = true` is set in
  `.deps-watch.toml`; `DEPS_WATCH_DNS_TLS` also accepts `0/false/off/no` to
  disable it. The CLI still wins over the environment and the config.
- The incremental-state signature for the hosts file now includes its
  modification time, so editing the file invalidates cached results instead of
  only changing the configured path.

## 1.56.0 - 2026-12-09
Hosts-file lookups and DNS-over-TLS for the direct path.

- The direct path now consults the OS `hosts` file between `--resolve` and the
  custom DNS resolver, so local names (Nexus, goproxy, Pushgateway) keep working
  even when a custom DNS server is configured. `--hosts-file PATH`, `hosts_file`
  in `.deps-watch.toml` and `DEPS_WATCH_HOSTS` point it at another file; the
  parsed map reloads when the file's modification time changes.
- `--dns-tls` (or a `tls://` server prefix, e.g. `tls://1.1.1.1:853`) speaks
  DNS-over-TLS on port 853 using the existing rustls stack, with the usual
  length-prefixed framing. Servers are validated by IP, so their certificates
  must carry an IP SAN (public resolvers do). `dns_tls` / `DEPS_WATCH_DNS_TLS`
  set it for config and CI.
- DNS-over-HTTPS is intentionally not implemented: it needs binary HTTP
  responses, which the hand-rolled client does not carry.
- The hosts path and the DNS transport are part of the incremental-state
  signature.

## 1.55.0 - 2026-12-09
Custom DNS resolver for the direct path.

- `--dns-server IP[:PORT]` (repeatable or comma separated; IPv6 in brackets,
  default port 53) and `--dns-search DOMAIN` route lookups for **direct**
  targets to a custom resolver, with `dns_servers`/`dns_search` in
  `.deps-watch.toml` and `DEPS_WATCH_DNS`/`DEPS_WATCH_DNS_SEARCH` as fallbacks;
  the CLI wins.
- The resolver speaks DNS over UDP with a TCP retry on truncation, follows
  CNAME chains, caches answers by TTL, and applies the search list to short
  names (search domains first, then the bare name).
- A proxied target is still resolved by the proxy, and the proxy endpoint always
  uses the system resolver, so a broken DNS server cannot cut off egress.
  `NXDOMAIN` is terminal; the system resolver is only a fallback when no
  configured server answers at all.
- The resolver configuration is part of the incremental-state signature.

## 1.54.0 - 2026-12-09
Static `host:port -> IP` overrides for the direct path.

- `--resolve HOST:PORT:IP` (repeatable) and `resolve = [...]` in
  `.deps-watch.toml` pin a name to an address, like `curl --resolve`. The
  override applies before the system resolver, to direct connects and to a
  named proxy endpoint; an IP-literal target ignores it. IPv6 literals may be
  bracketed (`[fd00::1]:443:10.0.0.5`).
- The override table is part of the incremental-state signature.

## 1.53.0 - 2026-12-09
Keep local resources off the egress proxy.

- `--no-proxy LIST` bypasses the proxy for matching hosts and CIDRs
  (`nexus.corp`, `10.0.0.0/8`, `.local`, `*.example.com`, `registry.local:8443`,
  `*` for everything). `NO_PROXY`/`no_proxy` are honoured when the flag is
  absent, then `no_proxy` from the config file; the CLI list wins.
- Zero-config detection keeps single-label hosts, `.local`/`.internal`/`.lan`/
  `.corp`/`.home` names and loopback/private/link-local addresses on the direct
  path. The `--cargo-registry` base, adopted Nexus mirrors and the
  `--metrics-push` sink are registered automatically.
- `--proxy-all` disables the automatic detection while explicit rules still
  apply.
- The connection-pool key now includes the chosen route (direct vs proxy), and
  the incremental-state signature includes the bypass rules and lane.

## 1.52.1 - 2026-12-09
HTTPS URLs keep their explicit port.

- `get_url` no longer drops the port from `https://host:port/...`: it now
  routes through `https_get_addr`, so LAN mirrors on custom TLS ports (Nexus,
  goproxy) work.
- Redirects in `https_get` keep the port for relative targets and take it from
  `Location` for absolute ones; a port-less absolute redirect uses 443.
- `upgrade` HTTP fetches pass the URL port through the same helper.

## 1.52.0 - 2026-12-08
Ruby upgrade adapter.

- `deps-watch upgrade ruby` builds a package from the ruby-lang.org releases
  table and each minor's `NEWS.md`. One release per minor (`3.3`, `3.4`,
  `4.0`, …); the "Language changes" bullets become upgrade actions, the
  "Compatibility issues" bullets become the compatibility list, and the full
  `NEWS.md` is the notes.
-  `--from` may come from a project pin: `.ruby-version`, `Gemfile` (`ruby`
  line) or `.tool-versions`; `--to` defaults to the current stable minor.
- Sharing the existing cache, `--offline` and `--refresh`, without more than
  the one releases page and per-minor NEWS files; preview releases are skipped.
  The adapter is wired into `upgrade check` drift detection as ecosystem
  `ruby`.

## 1.51.0 - 2026-12-08
PHP upgrade adapter.

- `deps-watch upgrade php` builds a package from the php.net release JSON. One
  release per minor (`8.2`, `8.3`, `8.4`, …), carrying that minor's latest
  patch; notes record the version, date, security tag and support status, and
  link the release-notes page.
- `--from` may come from a project pin: `.php-version` or `composer.json`
  (`config.platform.php`, then `require.php`); `--to` defaults to the current
  stable minor.
- Sharing the existing cache, `--offline` and `--refresh`, no HTML scraping; the
  adapter is wired into `upgrade check` drift detection as ecosystem `php`.

## 1.50.1 - 2026-12-08
Help text.

- `upgrade check --help` now lists every drift ecosystem (`rust`, `python`,
  `node`, `go`, `jdk`, `dotnet`) instead of only Rust and Python.

## 1.50.0 - 2026-12-08
.NET upgrade adapter.

- `deps-watch upgrade dotnet` builds a package from the .NET release-metadata
  index (`releases-index.json`). One release per channel (`8.0`, `9.0`, `10.0`,
  …); notes carry the release type, support phase, end-of-support date and the
   latest SDK/runtime, and the checklist flags EOL channels and the target
  framework.
- `--from` may come from a project pin: `global.json` `sdk.version` or a
  `.csproj` `TargetFramework`/`TargetFrameworks`; `--to` defaults to the highest
  channel still in active support.
- Sharing the existing cache, `--offline` and `--refresh`, no HTML scraping; the
  adapter is wired into `upgrade check` drift detection as ecosystem `dotnet`.

## 1.49.3 - 2026-12-08
Audit #32: the same plan guard on both tools.

- `upgrade_plan` with `dir` now reads the package manifest first and only uses
  `<dir>/spec.json` when it agrees with that manifest; a stale or foreign spec,
  or one that fails to parse, falls back to the manifest-only skeleton and says
  why in `plan_note`, matching `upgrade_package`.
- `resources/read` rejects a `spec.json` that resolves outside the package with
  the shared `spec_resource_is_readable` check, so a resource that `list` hides
  is not read either.

## 1.49.2 - 2026-12-08
Audit #31: honest adapter flag notes.

- `--project` together with `--cargo-toml` is now only a conflict for the Rust
  adapter; the other adapters report that `--cargo-toml` is unsupported, which
  is the accurate reason.
- Passing both `--from` and `--project` notes that `--project` is ignored rather
  than dropping it silently.

## 1.49.1 - 2026-12-08
Audit #31: keep the upgrade plan aligned with its package.

- `upgrade_package` with `plan: true` now compares `<dir>/spec.json` with the
  sibling `manifest.json` and only trusts the spec when they describe the same
  package and range. A stale or foreign spec, or one that fails to parse, falls
  back to the manifest-only skeleton and says why in `plan_note`, instead of
  returning a plan for the wrong package or failing the whole call.
- `upgrade_plan` reads `<dir>/spec.json` through the shared `SPEC_FILE` constant,
  and `resources/list` only advertises a `spec.json` resource that resolves
  inside the package directory.

## 1.49.0 - 2026-12-08
Package and plan in one call.
- `upgrade_package` accepts `plan: true` and returns the ordered upgrade plan
  alongside the manifest: the full plan when the package keeps `<dir>/spec.json`,
  otherwise the manifest-only skeleton. The plan has the same shape (and
  `schema: 1` contract) as `upgrade_plan`, so an agent can read the package,
  walk the steps and verify the hashes in one local call instead of three.

## 1.48.0 - 2026-12-08
Auto-range from the project's own pin.

- Every adapter (`upgrade rust|python|node|go|jdk`) accepts `--project DIR`:
  with no `--from`, the starting version is read from the pin the project
  carries — `rust-toolchain`/`rust-toolchain.toml`/`Cargo.toml` `rust-version`,
  `.python-version`, `.nvmrc`, the `go` directive in `go.mod` and `pom.xml` —
  so the package covers *current pin → latest* without naming versions by hand.
  `--to` still defaults to the current stable, and a non-quiet run prints which
  file the pin came from.
- `--project` together with `--cargo-toml` is a usage error, and a project with
  no detectable pin fails with a message naming the ecosystem instead of
  silently falling back.

## 1.47.0 - 2026-12-08
Stable JSON contract for upgrade plans.

- Every `upgrade_plan` result now carries `schema: 1`
  (`upgrade::PLAN_SCHEMA_VERSION`), kept separate from the spec/manifest schema
  so the plan can evolve independently. Clients can version their parsing off
  it instead of guessing from the field set.
- A contract test freezes the exact key set at that version — top-level,
  `package`, `range`, `references`, `sources` and each step — and pins the
  rules that optional fields are omitted rather than `null` and that enums stay
  lowercase. The MCP tool keeps the same shape and only adds an optional
  `project` block on top.

## 1.46.0 - 2026-12-08
Serve package specs as MCP resources.

- `resources/list` now also lists `spec.json` for any package that keeps its
  neutral spec next to `manifest.json`, as
  `deps-watch://upgrade/<package>/spec.json` with `application/json`. A client
  can read it with `resources/read` and pass it back to `upgrade_plan` via
  `dir`, closing the loop between discovery and planning without shell access.
  Packages without a stored spec are unchanged, and `spec.json` is still not
  invented when it is absent.

## 1.45.0 - 2026-12-08
Library pins for upgrade plans.

- MCP `upgrade_plan` with `project` now reports the version a project pins for
  a **library** package, not just the toolchain. A `library` plan reads the
  project manifests (`Cargo.toml`, `package.json`, `requirements.txt`,
  `go.mod`, `pom.xml`) through the manifest scanner, prefers direct
  dependencies, and reports the matched version and the file it came from.
  Toolchain/language plans keep using the toolchain-specific detection.

## 1.44.0 - 2026-12-08
JUnit XML output.

- `--format junit` writes a JUnit XML report for CI dashboards: advisories and
  audit findings are `<failure>`, waived advisories are `<skipped>`, failed
  lookups are `<error>`, and available updates are passing test cases whose
  `<system-out>` records the bump. Escaped by hand, so there is no XML
  dependency.

## 1.43.0 - 2026-12-08
GitHub Actions annotations.

- `--format github` prints workflow commands instead of a document, so the
  Actions runner shows each finding as an annotation: critical/high advisories
  and license denials are `error`, other advisories and audit findings
  `warning`, available updates `notice`, and failed lookups `error`. Waived
  advisory fingerprints are skipped, matching the markdown and HTML reports.
- Messages and `title=` values escape `%`, CR/LF (and `:`/`,` in properties) as
  the workflow-command format requires.

## 1.42.2 - 2026-12-08
Audit #29 follow-up: pin docs and toolchain coverage.

- The `clean` helper's doc comment no longer claims it strips a trailing `.*`;
  it only trims whitespace and a leading `v`/`V`, which is what the code does.
- Added a regression test for a concrete version declared in a plain
  `rust-toolchain` file, including the leading `v` being stripped.

## 1.42.1 - 2026-12-08
Audit #28 follow-up: channels are not pins.

- MCP `upgrade_plan` no longer reports a Rust channel (`stable`, `beta`,
  `nightly`) as the project's current pin. Detection falls through to the next
  source (`Cargo.toml` `rust-version`) and reports "no pinned version" when only
  a channel is declared, instead of showing a floating alias as `current`.

## 1.42.0 - 2026-12-08
Auto-pin: link a project's manifest to the upgrade plan.

- MCP `upgrade_plan` accepts an optional `project` path and reports the version
  the project currently pins for the package's ecosystem — `current`, the
  `manifest` it came from, and `matches_from` (against the plan's `range.from`,
  compared up to the shortter version so `1.99` matches `1.99.0`). Detected
  locally from `rust-toolchain[.toml]` / `Cargo.toml` `rust-version`, `go.mod`,
  `.nvmrc` / `package.json` `engines.node`, `.python-version` /
  `pyproject.toml` `requires-python`, or `pom.xml` `maven.compiler.release`.
- New `pin` module (`crate::pin::detect`); unknown ecosystems and missing files
  return `None` instead of guessing.

## 1.41.2 - 2026-12-08
Audit #26 follow-up: remaining low-severity fixes.

- HTML→Markdown keeps the text around a bare `<` (e.g. `x < 5`) instead of
  swallowing or dropping it, and tag scanning is linear in the number of bytes
  rather than quadratic.
- The generated YAML front matter escapes newlines and control characters in
  spec-provided fields, so a stray newline can no longer break the header.
- Pre-release versions sort numerically (`rc2 < rc10`) instead of lexically.
- The MCP server answers a malformed JSON line with `-32700` and a request that
  has an `id` but no `method` with `-32600`, instead of silently dropping them.
- The Python adapter no longer prints the "stable is newer than --to" note twice.

## 1.41.1 - 2026-12-08
Audit #26 fixes: harden parsers, paths and report output.

- `upgrade check` and MCP `upgrade_package` (`verify`/`drift`) no longer read
  files outside the package: a `manifest.json` document path that is absolute,
  contains `..`, or resolves through a symlink out of the directory is reported
  as missing instead of read and hashed.
- The chunked HTTP parser bounds each chunk size before any offset arithmetic
  (no panic on a hostile `ffffffffffffffff` size line), accepts chunk
  extensions, and waits for the last-chunk terminator so a keep-alive socket
  stays aligned.
- MCP resource/document reads cap the byte count before loading the file and
  refuse symlinks that escape the package directory.
- Markdown reports and the `upgrade check` summary escape `<`, `>`, `&`, `|`
  and backticks, so package names, ranges and advisory text cannot break a table
  or inject markup.
- Go highlights are filtered for real sentences before the per-release budget is
  taken, so fragments no longer crowd them out.
- The Node adapter falls back to the earliest changelog entry when the exact
  `<major>.0.0` heading is absent, instead of silently emitting no highlights.
- The JDK adapter only reads a JEP number at a cell/line boundary, so a caption
  like `JDK 23:` is not misread as a JEP.

## 1.41.0 - 2026-12-08
Machine-readable upgrade plans for agents.

- New MCP tool `upgrade_plan`: turns an upgrade spec, or a rendered package,
  into an ordered, machine-readable plan computed locally (no network). Each
  step is one release, in ascending version order, carrying its highlights as
  `actions`, the compatibility notes that apply to it as `breaking`, the items
  that become available in it, and a link to its rendered document. Steps also
  carry `order`, `channel` and (when known) `date`; the plan points at
  `SKILL.md` and `references/*` so the client can read the full notes natively.
- Input is `spec` (a neutral spec JSON, as produced by an adapter `--spec-out`)
  or `dir` (a package directory): `dir` uses `<dir>/spec.json` when present,
  otherwise it degrades to a manifest-only skeleton (versions and document links
  without highlights) and says so in `note`. Compatibility and availability items
  are attached to the first release at or after their version, so nothing is
  dropped.

## 1.40.0 - 2026-12-08
Upgrade packages as MCP resources.

- `resources/list` and `resources/read` are now served: every document of a
  rendered upgrade package (`SKILL.md`, `references/…`) becomes a resource with
  a `deps-watch://upgrade/<package>/<path>` URI, so an MCP client reads the
  notes natively instead of receiving them inside a tool response.
- `initialize` advertises the `resources` capability. Package directories come
  from `DEPS_WATCH_UPGRADE_DIRS` (an OS path list) and, when unset, from
  `./upgrade-skill` if it exists; an unconfigured server returns an empty list,
  not an error.
- Reads are restricted to paths listed in the package manifest (absolute and
  `..` paths rejected) and capped at 1 MiB. Unknown URIs answer `-32602`, an
  unconfigured package `-32002`.

## 1.39.0 - 2026-12-08
Markdown report for PR comments and CI summaries.

- `--format markdown` (`md`) prints a compact report to paste into a pull request
  comment or `$GITHUB_STEP_SUMMARY`: a metrics table (dependencies, outdated by
  bump, advisories, audit findings, waivers, errors) plus collapsible sections
  for outdated dependencies, security, audit, the baseline delta and aging.
  Tables are capped at 50 rows per section, pipes and newlines are escaped, and
  an empty report renders no empty sections. The MCP `format` enum accepts it
  too.
- `upgrade check --format markdown` prints a small check table (documents,
  covered range, current stable, drift) for the same CI use.
- README gains GitHub Actions and GitLab CI recipes. Delivery stays outside the
  binary: deps-watch still never runs git and never reads tokens, so posting the
  comment is a thin wrapper around the report.

## 1.38.0 - 2026-12-08
OpenJDK adapter: jdk.java.net and OpenJDK project pages.

- `deps-watch upgrade jdk --from 21 [--to 25|latest]` builds the package for
  JDK feature releases. The released majors come from the reference-
  implementation links on `jdk.java.net/archive/`; each major's page at
  `openjdk.org/projects/jdk/<major>/` carries the JEP table and the GA date.
- Both project-page layouts are understood (the `<td>NNN:</td>` table and the
  older `NNN: <a>title</a><br />` list), and the GA date is read from the
  schedule row even when its text wraps mid-word.
- Notes are the JEP list, highlights the first JEPs, and the compatibility list
  is the JEPs that remove or deprecate something — JDK pages mark those
  explicitly, so the filter is visible rather than guessed. Availability stays
  empty: JEPs are not per-API availability records.
- JDK 8–10 are rejected with a clear message: their project pages predate this
  layout.
- `upgrade check` resolves drift for `java` packages as well.

## 1.37.0 - 2026-12-08
Go adapter: go.dev release history to upgrade package.

- `deps-watch upgrade go --from 1.22 [--to 1.23|latest]` builds the package for
  Go minor releases. Versions and dates come from `go.dev/doc/devel/release`,
  notes from `go.dev/doc/go1.NN`.
- Per minor: notes are every section except the introduction and platform
  ports, highlights are the prose paragraphs of "Changes to the language" (code
  blocks and lowercase continuations dropped), and the availability index lists
  the "New … package" sections of the standard library. The compatibility list
  stays empty: Go's notes do not mark breaking changes, and claiming any would
  be guessing.
- `upgrade check` also resolves drift for Go packages.

## 1.36.0 - 2026-12-08
Node adapter: nodejs.org index and changelog to upgrade package.

- `deps-watch upgrade node --from 20 [--to 22|latest]` builds the package for
  Node.js major lines. The version list, dates and LTS names come from
  `nodejs.org/dist/index.json`; notes come from the Markdown changelog
  `CHANGELOG_V<major>.md`. Pre-release lines are never offered.
- Per major: notes are the releases with a "Notable Changes" section, highlights
  come from `x.0.0`, and the compatibility list is the `x.0.0`
  "Semver-Major Commits" with commit links and `(SEMVER-MAJOR)` markers stripped
  and Markdown escapes undone. Node's changelog has no per-item "since" index,
  so the availability index stays empty rather than guessing.
- `upgrade check` also resolves drift for Node packages.

## 1.35.0 - 2026-12-08
Python adapter: python.org to upgrade package.

- `deps-watch upgrade python --from 3.12 [--to 3.13|latest]` builds the package
  for CPython minor releases. The release list and dates come from the
  python.org release API; notes come from `docs.python.org/3/whatsnew/<minor>`.
  "Summary - Release Highlights" becomes the highlights, "New Modules" the
  availability index, "Porting to Python 3.X" the compatibility list; every
  other section is kept as notes.
- `upgrade check` now picks the drift source from the package's own ecosystem
  (Rust, Python) instead of always comparing against Rust, and says so when an
  ecosystem has no drift source yet.
- Shared page cache/fetch between adapters (`upgrade::fetch`), and the HTTP
  client now tries every resolved address with IPv4 first: a host whose AAAA
  record is unreachable no longer burns the whole connect timeout before the A
  record is tried (this blocked python.org).
- The HTML converter keeps `<li><p>` on one line and drops Sphinx
  `headerlink` anchors, which the python.org pages use throughout.

## 1.34.0 - 2026-12-08
MCP access to upgrade packages.

- A second MCP tool, `upgrade_package`, serves a rendered package without shell
  access: it returns the manifest, optionally one document's text (`SKILL.md`,
  `references/availability.md`, a per-release file) and a local integrity check;
  `drift` additionally compares the covered range with the current stable
  release (respecting `offline`).
- Document reads are limited to paths listed in the manifest, so the tool cannot
  be used to read arbitrary files; responses are capped at 1 MiB per document.

## 1.33.0 - 2026-12-08
Package check: integrity and drift.

- `deps-watch upgrade check [--dir DIR] [--local] [--offline] [--json]`
  re-hashes every generated document against `manifest.json` and reports files
  that are missing or no longer match it.
- Unless `--local` is given, it also asks releases.rs for the current stable
  release and reports drift when it is newer than `range.to` — the newest
  release the notes actually cover — so a package built for an older target is
  correctly reported as stale. Exit 4 on drift or tampering, for CI.
- The manifest is now read back (`Deserialize`); `check` rejects a manifest
  written under an unsupported schema. The adapter also notes when the current
  stable is newer than `--to`, making a knowingly partial package visible at
  build time.

## 1.32.0 - 2026-12-08
Rust adapter: releases.rs to upgrade package.

- `deps-watch upgrade rust --from V [--to V|latest]` builds the neutral spec
  from releases.rs and renders it in one step. `--to` defaults to the current
  stable; `--cargo-toml FILE` reads `rust-version` as the starting point.
- Each release page contributes its date, per-section notes, highlights, newly
  stable API items (the availability index) and compatibility notes. Stabilized
  APIs, Compiler and Platform Support sections are kept out of the prose; the
  stable items are represented by the availability index instead.
- Pagees are cached on disk for 30 days under the cache directory; `--offline`
  rebuilds from the cache and `--refresh` ignores it. `--spec-out FILE` writes
  the intermediate spec so the adapter output can be inspected or re-rendered.
- Adds a small tolerant HTML→Markdown converter (`src/html.rs`) for the release
  pages: headings, lists, inline code, preformatted blocks, links and entities,
  with navigation and the date hint dropped.

## 1.31.0 - 2026-12-08
Neutral upgrade-knowledge packages.

- `deps-watch upgrade <spec.json> --out DIR` renders a version-range upgrade
  package from an ecosystem-neutral JSON spec: `SKILL.md`, one file per release
  under `references/versions/`, `references/availability.md`,
  `references/compatibility.md`, and a `manifest.json` with provenance, source
  URLs and the SHA-256 of every generated file.
- The same renderer serves Rust, Python, Node, Go, the JDK or an internal
  platform: the spec names the `ecosystem` and whether the `kind` is a
  `language`, `runtime`, `toolchain` or `library`. Unknown spec keys, unsafe
  version strings and duplicate releases are rejected.
- Re-running prunes per-version notes that fell out of range; `--json` prints
  the manifest. A runnable spec example lives at `tests/fixtures/upgrade-spec.json`.

## 1.30.0 - 2026-12-07
Per-ecosystem major budgets.

- `[ecosystem_max_major]` in `.deps-watch.toml` caps pending major updates per
  ecosystem; the global `--max-major` / `max_major` still applies to the rest.
  Both the CLI and the config feed `policy::major_budget_breaches`.

## 1.29.0 - 2026-12-07
Per-severity adaptive aging.

- With `--adaptive-aging`, each finding is now aged against the threshold
  learned for its own severity (falling back to the project-wide cadence), so a
  project that resolves critical findings fast gets a tighter critical window.
  The aging document gains per-finding `severity`/`threshold_days` and a
  `by_severity` table; the HTML summary explains it.

## 1.28.0 - 2026-12-07
Per-severity time-to-fix learning.

- The state now records each open finding's severity and learns the
  time-to-fix per severity bucket as well as overall, ready for adaptive
  thresholds. `--adaptive-aging` behaviour is unchanged in this step.
- State format bumped to 5; a format-4 file is migrated in place (serde
  defaults fill the new fields) and rewritten at the current format on save,
  so learned history is preserved.

## 1.27.0 - 2026-12-07
State coexists safely across schema versions.

- A state file written by a newer deps-watch (a higher `format`) is loaded
  as empty and never overwritten, so an older binary cannot destroy a
  newer one's learned history. Partial files (missing `projects`/
  `first_seen`) fall back to serde defaults instead of being dropped.

## 1.26.0 - 2026-12-07
Major-update budget.

- `--max-major N` (config `max_major`) fails with exit 4 when more than N
  dependencies have a pending major update. It is a deterministic CI budget that
  caps major-update churn, independent of `--security`.

## 1.25.0 - 2026-12-07
Policy gates respect waivers.

- `--fail-on-severity` now evaluates the waiver-filtered view, so an active
  waiver (accepted risk) no longer fails the build; the policy message reports
  how many findings were waived. `--fail-on-new` already used the filtered
  delta. Waivers describe security advisories; they do not affect
  `--fail-on-audit` (registry audit findings).

## 1.24.0 - 2026-12-07
MSRV 1.100.1 and let-chains.

- Raised the minimum supported Rust version from 1.85 to 1.100.1; the CI `msrv`
  job and the README were updated together.
- Replaced nested `if let` / `if` blocks with stable let-chains (`&& let`) where
  it removes a level of nesting. No behaviour change.

## 1.23.0 - 2026-12-07
Prometheus metrics export.

- `--metrics-file FILE` writes a Prometheus / OpenMetrics text exposition file
  (e.g. the node_exporter textfile collector); `--metrics-push URL` POSTs the
  same snapshot to a Pushgateway or VictoriaMetrics. `--metrics-label NAME`
  overrides the `project` label (default: the project basename).
- Metrics cover dependencies, outdated deps by bump, advisories by severity,
  audit findings by kind, scan errors, timeouts and duration. Labels never carry
  versions or advisory ids, keeping cardinality bounded.
- Hardening from audit #22: 204/304 replies without `Content-Length` no longer
  stall the keep-alive pool, `--metrics-push` to a Pushgateway uses `PUT` so a
  stale series from an earlier run is replaced (VictoriaMetrics keeps `POST`),
  explicit HTTPS ports are honoured instead of falling back to 443, the textfile
  is written atomically, and the live testbed fails closed instead of passing
  when nothing was checked.

## 1.22.0 - 2026-12-07
Charts in the HTML report.

- `--format html` gains a `Charts` section with inline SVG bar charts: updates
  by bump, advisories by severity, audit findings by kind, and the license
  inventory (top 8 plus "other"). Everything is generated from the existing
  report — no JS runtime, no CDN, no new dependencies — and the section is
  omitted when there is nothing to plot.

## 1.21.4 - 2026-12-06
Single source for audit/security and unmaintained visibility.

- The CLI and MCP now derive the "is security on" flag from
  `Options::security_enabled()`, so `--audit` implies advisories in one place
  instead of two (the scan layer and each front end).
- The text and HTML reports show an unmaintained finding once: in SECURITY when
  the advisory is there, otherwise in the AUDIT table (a hand-edited state or an
  old baseline can carry an audit block without security findings).

## 1.21.3 - 2026-12-06
Audit graph and version parsing.

- `--audit --transitive` parses the lockfile graph once: `scan::run` builds it,
  feeds the security stage and passes precomputed metadata targets
  (`audit::Target`) to the audit, so `manifest::transitive` and
  `metadata_targets` no longer run twice.
- `looks_like_version` strips a single leading `v`/`V` and requires the first
  character to be a digit, so `V1.2.3` is normalized while `vv1.2` is rejected.

## 1.21.2 - 2026-12-06
Audit polish from audit #19.

- `--audit` treats only concrete versions as versions: ranges such as `1.x` or
  `1.2.*` no longer cause pointless registry 404s and can no longer attach a
  misleading license. Semver-ish shapes like `2024.1` and `1.0rc1` still pass.
- The text and HTML reports no longer repeat a maintenance advisory: it is
  counted in the AUDIT summary but listed once, under SECURITY.
- The audit stage logs how many metadata lookups it will make, so a
  `--transitive` run on a large lockfile is predictable; the help and README
  note that metadata checks are network-bound (one lookup per dependency).

## 1.21.1 - 2026-12-06
Audit implies security in the scan layer.

- `scan::run` now enables the OSV stage whenever `Options::audit` is set, so a
  library caller that asks for the consolidated audit without `security` no
  longer gets an audit silently missing advisories. CLI and MCP behaviour is
  unchanged.

## 1.21.0 - 2026-12-06
Transitive dependency audit.

- `--audit --transitive` also checks the lockfile graph, not just the direct
  manifests, and marks those entries `indirect` in findings and in the license
  inventory. Direct manifests win when the same crate appears in both.
- Only cargo, npm and pypi expose per-version metadata; the other ecosystems
  still contribute advisories (and `--transitive` already widens those).

## 1.20.0 - 2026-12-06
Audit in SARIF and HTML exports.

- `--format sarif` now emits the registry findings from `--audit` (yanked,
  deprecated, denied license) as `warning`-level results with stable
  `audit:<kind>:<ecosystem>:<name>:<version>` rule ids. Advisory-derived
  findings stay in the security results, so nothing is reported twice.
- `--format html` renders an `Audit` section: per-kind counts, a table of
  non-advisory findings with their direct/transitive scope, and a license
  inventory. The section is omitted when `--audit` is off.

## 1.19.0 - 2026-12-06
Consolidated dependency audit.

- `--audit` (MCP `include_audit`) adds an `audit` block that folds OSV
  advisories, maintenance advisories ("unmaintained"), yanked/deprecated
  versions and licenses into one view. It implies `--security`.
- Registry metadata comes from the per-version API of crates.io, the npm
  registry and PyPI. The other ecosystems still contribute advisories; their
  licenses are outside the metadata API and are simply not listed.
- `--deny-license GPL-3.0,AGPL-3.0` (or `deny_license` in `.deps-watch.toml`)
  turns a matching license into an audit finding. SPDX expressions are split
  into identifiers, so `MIT OR Apache-2.0` matches `MIT` and `GPL-3.0` also
  matches `GPL-3.0-only`.
- `--fail-on-audit` exits 4 when the audit has any finding.
- Metadata failures are counted in `audit.errors` and a `--max-time` cutoff
  sets `audit.truncated`, so an outage never looks like a clean audit.
- `--audit` with `--portfolio` is rejected (exit 2) instead of silently
  auditing only some projects.

## 1.18.0 - 2026-12-06
Per-project learned cadence.

- Finding history is now tracked per project, so a shared `--incremental` state
  file can no longer age (or resolve) one project's findings using another
  project's scans. Each project keeps its own open findings and a bounded list
  of resolved lifetimes.
- `--adaptive-aging` (CLI, MCP `adaptive_aging`, or `adaptive_aging = true` in
  `.deps-watch.toml`) replaces `--max-age-days` with a time-to-fix learned from
  what the project has already resolved: the median lifetime over  at least 3
  resolutions, in days. Findings older than that are flagged as overdue.
  Without enough history it falls back to `--max-age-days` and prints a hint.
- A finding only counts as resolved when the security scan completed (no OSV
  errors, not truncated), so a network hiccup never looks like a fix.
- The aging block gains `source`, and `learned_days`/`samples` when adaptive.

## 1.17.0 - 2026-12-06
Adaptive per-host pacing.

- The HTTP layer  now learns from replies: a host that answers `429`/`503` gets
  an extra delay on top of `--host-gap-ms` (doubling, capped at 1 s), which
  halves again on every `2xx`. Slow-hosts sync pacing stops penalising the
  other registries in the same scan.
- No new flag: adaptive pacing rides on the existing `--host-gap-ms`. Setting
  it to `0` still disables pacing (and learning) entirely.

## 1.16.0 - 2026-12-05
CI policy gates.

- `--fail-on-new` exits 4 when the baseline delta contains new findings.
- `--fail-on-severity low|moderate|high|critical` exits 4 when a current
  finding is at or above that level (requires `--security`).
- Exit code 4 is distinct from scan errors (1) and truncation (3).

## 1.15.0 - 2026-12-05
Multi-version SBOM diff.

- `--sbom-diff` keeps several versions of the same package: a name with one
  version per side becomes `updated`, while multi-version names are compared
  per component, so no version is lost.

## 1.14.0 - 2026-12-05
Cross-process aging lock.

- Aging state is protected by a `<state>.lock` file, so two processes (or two
  MCP servers) cannot lose each other's `first_seen` timestamps. Stale locks
  older than 30 seconds are replaced; the CLI/MCP re-reads state under the
  lock before touching it.

## 1.13.0 - 2026-12-05
Version-aware SBOM diff.

- `--sbom-diff` now distinguishes `updated` components (`name`, `from`, `to`)
  from `added`/`removed`, so a version bump is no longer reported as remove +
  add.

## 1.12.0 - 2026-12-05
Version-aware SBOM diff.

- `--sbom-diff` now reports `updated` components (`from`/`to`) separately from
  `added`/`removed`, so a version bump is no longer a remove+add pair.

## 1.12.0 - 2026-12-05
MCP exports and safer state.

- `scan_dependencies` accepts `format` (`json`, `sarif`, `cyclonedx`, `html`),
  so MCP clients get the same exporters as the CLI.
- Aging state load/touch/save is serialized across MCP worker threads, so
  concurrent calls cannot lose `first_seen` timestamps to last-writer-wins.

## 1.11.0 - 2026-12-05
SBOM diffing.

- `--sbom-diff FILE` compares the current dependency set with a previous
  CycloneDX document and reports added/removed components (text and JSON).

## 1.10.0 - 2026-12-05
Waived findings are visible.

- JSON `security[]` items carry `waived: true` and `waiver_reason` when every
  advisory on the package is under an active waiver; the HTML report gains a
  Waived column.

## 1.9.0 - 2026-12-05
MCP parity for policy and exports.

- `scan_dependencies` accepts `waivers`, `baseline`, `max_age_days` and `state`;
  the JSON response gains the same `waivers`/`delta`/`aging` blocks as the CLI.

## 1.8.0 - 2026-12-05
HTML report.

- `--format html` prints a self-contained report with outdated and security
  tables, delta counts and the aging summary; all interpolated values are
  HTML-escaped.

## 1.7.0 - 2026-12-05
Waiver visibility.

- JSON reports include a `waivers` block (`active`, `expired`, `suppressed`)
  when `--waivers` is used; the text report prints the same counts. The report
  schema documents the block.

## 1.6.0 - 2026-12-05
Policy, exports, aging and polite networking.

- Waivers: `--waivers FILE` (TOML `[[waiver]]` with `fingerprint`, `reason`,
  `owner`, `expires`) suppresses active waivers from `--baseline` deltas and
  reports expired ones; expiry is an ISO date (UTC).
- SARIF 2.1.0: `--format sarif` emits code-scanning results with stable
  `partialFingerprints` derived from the finding fingerprint.
- CycloneDX 1.5: `--format cyclonedx` emits an SBOM for the declared
  dependencies with package URLs.
- Aging: `--max-age-days N` records first-seen timestamps in the incremental
  state and reports findings older than N days (JSON `aging` block).
- Config: `.deps-watch.toml` (auto-discovered at the project root, or
  `--config FILE`) supplies defaults for waivers, format, max_age_days,
  host_gap_ms and no_discover_mirrors; CLI flags win.
- Politeness: per-host pacing (default 20 ms between request starts,
  `--host-gap-ms N`, 0 disables) on top of the keep-alive pool and existing
  `Retry-After` handling.
- `--no-discover-mirrors` ignores `.cargo/config.toml` registry redirects.
- CI: weekly/manual `testbed` workflow runs the pinned corpus in strict mode.

## 1.5.0 - 2026-12-05
Broader PyPI requirement coverage.

- `pyproject.toml` now also reads `[project.optional-dependencies].default`,
  so packages that publish their runtime set as the `default` extra (for
  example yt-dlp) are no longer invisible.
- PEP 440 specifiers are parsed instead of only `==`/`~=`: exact pins
  (`==`, `===`, `~=`) win, wildcards (`==1.2.*`) are normalized, and a range
  (`>=`, `>`) falls back to its lower bound — the version a resolver installs
  at minimum. Extras (`pkg[extra]`) and environment markers (`; ...`) are
  handled; upper-bound-only and bare names are still skipped because a bump
  cannot be computed.
- `requirements.txt` lines go through the same parser, so `>=` entries are no
  longer dropped.
- The pinned testbed moves `yt-dlp` and `markitdown` back to `min_deps = 1`;
  all 15 projects and 9 ecosystems pass.

## 1.4.0 - 2026-12-05
Auto-discover a Cargo sparse mirror.

- When `--cargo-registry` is not given, deps-watch reads the nearest
  `.cargo/config.toml` and, if it redirects crates.io to a `sparse+…` registry,
  uses that mirror for crates.io lookups. Git-index mirrors are ignored (the
  scanner speaks the sparse protocol).

## 1.3.0 - 2026-12-05
Human-friendly summary in the text report.

- The text report now starts with a compact breakdown before the per-dependency
  list: outdated counts by bump level and by ecosystem, and advisories by
  severity, so the shape of the problem is visible at a glance.

## 1.2.0 - 2026-12-05
Portfolio-wide security aggregate.

- `--portfolio DIR --security` now also reports the union of advisories across
  all projects, keyed by the same stable fingerprint as single-project findings:
  one row per advisory with the affected package and the projects that carry it
  (`vulnerabilities` in JSON, a section in the text report).
- The portfolio header reports the number of unique advisories.

## 1.1.0 - 2026-12-05
Hardening against hostile input.

- Manifest discovery skips files larger than 8 MiB before any parser reads
  them, so a hostile or accidentally huge file cannot exhaust memory during a
  scan.
- Added an adversarial test suite: malformed, non-ASCII and oversized
  manifests/lockfiles must never panic the scanner, `report_from_json` survives
  hostile JSON shapes, and fingerprints handle non-ASCII ids.

## 1.0.0 - 2026-12-05
Major release: security findings get a stable identity and a baseline diff, and
the network layer sends far fewer requests. The jump 0.31.0 → 1.0.0 marks the
finding-management model as a substantial change to the report.

- Security findings carry a stable, version-independent `fingerprint`
  (`ecosystem:package:canonical-advisory`, e.g. `npm:lodash:CVE-2020-28500`) in
  the `--json` output — an identity that survives runs, machines and upgrades.
- `--baseline FILE`: diff the current findings against a previous `--json`
  report into `new` / `fixed` / `still_open`, printed as a text summary and a
  `delta` block in JSON, so CI can tell new advisories from pre-existing ones.
- OSV security checks use `/v1/querybatch` (one request per up-to-500 targets),
  then fetch each unique advisory once from `/v1/vulns/{id}` and share it across
  packages, instead of one request per package. Large and `--transitive` scans
  hit OSV far less and finish faster; per-target errors and deadline skips are
  preserved.
- Changelog lookups are cached on disk (positive *and* negative results, TTL),
  wired to `--cache-dir` / `--cache-ttl` / `--no-cache` in both the CLI and the
  MCP server, so repeated scans and portfolio runs stop re-probing GitHub for
  the same repository.

## 0.31.0 - 2026-12-04
Manual installation instructions in both READMEs (previously only a three-line
"Build" note).

- New "Install" / "Установка" section replaces the old "Build" one:
  prebuilt-binary table for all six targets, copy-paste commands for
  Linux/macOS (`tar` + `install` into `~/.local/bin` + PATH) and Windows
  (PowerShell `Expand-Archive` + PATH + `setx`), building from source, and a
  final `--version` / `--help` check plus the `mcp-config` pointer.
- The commands were verified against the real v0.30.0 archives: `tar.gz` keeps
  the `<asset>` directory, the Windows `.zip` is flat (`deps-watch.exe` plus
  ``README.md`, `README.ru.md`, `LICENSE`), and asset names carry the `v` prefix
  (`deps-watch-v0.30.0-…`).
Code fixes ride along:

- portfolio discovery treats a nested directory holding its own `.git` as a
  project boundary when the directory itself carries no manifest (solution
  wrappers, monorepo checkouts); without it one big clone soaked up the whole
  200-project budget through its nested manifests and every sibling vanished
  from the report. New unit test; tests 95 -> 96.
- crates.io `429` replies now retry twice with 2 s/4 s backoff before giving
  up (404/5xx still fail fast), so bursts from the worker pool stop showing
  up as per-dependency errors.
- demo scripts: portfolio pass uses its own budget `DEMO_PORTFOLIO_TIMEOUT`
  (default 300 s) instead of reusing the 90 s per-project `DEMO_TIMEOUT`;
  committed reports regenerated with the fixed binary, zero `TIMED OUT` rows.

Audit #7 follow-ups:
- `429` retries honour `Retry-After` (delta-seconds form) and the policy lives
  in `retry_delays`/`parse_retry_after`, so it is unit tested instead of inline
  sleeps; a hint above 30 s means "come back much later" and fails fast instead
  of stalling the shared worker pool.
- portfolio boundary test now also covers `.git` as a *file* (worktree and
  submodule checkouts), not only as a directory.
- demo scripts validate `DEMO_COOLDOWN` identically: a non-numeric or negative
  value warns and falls back to 60 s instead of aborting (PowerShell threw
  before); the `.ENVIRONMENT` / `# Environment:` blocks are aligned and list
  the knob.
- `.gitignore`: dropped the duplicated `/.demo-work/` entry.
Tests 96 -> 100.

## 0.30.0 - 2026-12-04
README marks: Rust logo and Ferris, kept small.

- `assets/rust-logo.svg` / `rust-logo-dark.svg` (24×24, light/dark) and
  `assets/ferris-orig.svg` (Ferris "Original" from rustacean.net) — rendered as
  a centred row at `height="26"`, so they read as a footnote, not a banner.
- Both READMEs get the row and a Branding-table entry; a note records that the
  Rust logo is a Rust Foundation trademark and Ferris is CC0 by Karen Rustad
  Tölva — neither belongs to this project's own mark.
- No code changes; tests stay at 95.

## 0.29.0 - 2026-12-04
Audit #6 fixes (journal: `docs/AUDIT-2026-12-04-6.md`).

- state: fingerprint failures now produce `None`, never an option-prefixed empty
  key; no partial/unreadable tree can match or be stored. State saves return
  `io::Result`, and Windows rename failures are reported without clearing dirty
  state; writes use unique temporary files.
- portfolio: when the root itself is a project it is the only discovered root;
  nested manifests are already included by the recursive manifest scanner, so
  child deps cannot become falsely shared with their parent.
- usage: read-directory iterator errors now set `complete=false`; incomplete
  maps emit a warning even when no outdated/unused entries exist.
- http/registry: `no address for …` and `proxy: eof before response` are
  classified as transport failures and trip the mirror breaker.
- tests: 95 total (81 unit + 14 CLI). Bump to 0.29.0.

Process note: the obsolete `.deps-watch/deps_watch.py` was not restored per the
user request; the separate `deps-watch-python-example/src/deps_watch.py` remains.

## 0.28.0 - 2026-12-04
Audit #5 fixes (journal: `docs/AUDIT-2026-12-04-5.md`). The incremental and
usage modes had correctness holes; these changes make them honest.

- **state: bounded staleness.** Entries carry a timestamp and expire after
  `--state-ttl SECS` (default 3600, `0` = never reuse), because registry
  "latest" and OSV advisories move on their own. `--no-cache` now bypasses the
  state as well (with a hint): "ask the network" and "reuse a stored answer"
  are contradictory.
- **state: only clean reports are stored.** A report with lookup errors, OSV
  errors or a truncated scan is rejected, so a flaky moment cannot become a
  permanent answer.
- **state: the fingerprint covers the real inputs.** It walks the whole tree and
  hashes manifests, lockfiles and props files (`Directory.Packages.props`,
  `requirements*.txt`, …) plus every source file by content; the old version
  looked only at the project root and used second-resolution timestamps. An
  unreadable tree yields an empty fingerprint, which never matches.
- **usage: completeness is reported, not hidden.** Extensions are filtered
  before the file budget is spent, and the scan returns `complete`/`skipped`.
  The report gains `usage_complete` (JSON) and a `WARNING` line (text); the
  `UNUSED` section is renamed `NOT REFERENCED`, since lexical matching cannot
  prove a dependency is unused.
- **portfolio: no double counting.** A discovered project is a boundary, so its
  nested projects are not reported twice.
- **portfolio: `shared` covers all direct deps**, including up-to-date ones; it
  used to be built from `outdated` only and silently dropped healthy packages.
- **portfolio: bad root is an error.** A missing or unreadable `--portfolio`
  directory exits 2 with a hint instead of printing an empty successful report.
- **mcp: bounded, responsive.** `ping`/`initialize`/`tools/list` are answered on
  the reader thread; the worker queue is capped at 64 pending requests and
  answers `-32000` ("server busy") beyond it.
- **registry: the breaker reacts to transport failures only.** `http::is_transport_error` replaces substring matching on "404": an HTTP answer
  (404/401/503) means the mirror is alive and stays in use.
- tests: 94 (80 unit + 14 CLI), including state TTL/dirty-report/fingerprint
  coverage, portfolio boundary and shared-dep cases, and CLI checks for
  `--no-cache` and `--state-ttl 0`.

## 0.27.0 - 2026-12-04
The brand mark is now part of the application itself.

- `--version` and `--help` open with the banner:
  `●→ deps-watch <version>` plus the tagline line.
- The mark is tinted with the accent colour (256-colour orange) only when
  stdout is a real terminal; piped/logged output stays plain, so no ANSI codes
  leak into CI logs or snapshot tests. `NO_COLOR` disables the tint too.
- README (en/ru): Branding section documents the in-binary banner.
- tests: 88; the version test now pins the mark, the tagline and the absence of
  escape codes on a pipe.

## 0.26.0 - 2026-12-04
Branding assets and README header.

- `assets/`: mark (light/dark), horizontal lockup (light/dark), vertical lockup,
  16×16 favicon and a 1280×640 social preview PNG.
- The mark reads "9 ecosystems → one output": three source dots converge into
  the accent `>` (the report). Ink `#2b2b2b`, accent `#e8890c`.
- README (en/ru): centred header via `<picture>`, so it follows the GitHub
  colour scheme, plus a Branding table explaining each file.
- `assets/social-preview.png` is meant for *Settings → Social preview* (GitHub
  has no file-based way to set it).
- No code changes; tests unchanged at 88.

## 0.25.0 - 2026-12-04
Feature (roadmap #3): **incremental scan**.

- `--state FILE` stores the last report per project keyed by a fingerprint of
  its manifests/lockfiles (plus the source tree — paths, sizes, mtimes — when
  `--usage` is on) and the scan options; unchanged projects reuse the report.
  `--incremental` is the same with the state in the default cache directory.
- Measured on this repo: cold run 2.83 s, warm run 0.01 s.
- `--security`/`--transitive`/`--usage`/`--changelogs` are part of the key, so
  toggling a flag never reuses a report missing those sections; editing one
  manifest invalidates only that project.
- `scan::report_from_json()` rebuilds a `Report`; a missing or corrupt state
  file is ignored (full scan) and the file is replaced atomically.
- Fix: the Dart ecosystem is `pub`, not `pubdev` — the usage map silently never
  matched `pubspec.yaml` projects. Now covered by
  `usage::tests::ecosystem_ids_match_manifests`.
- Docs: `--help`, README (en/ru) sections; roadmap #3 marked done.
- tests: 88 (75 unit + 13 CLI).

## 0.24.0 - 2026-12-04
Feature (roadmap #4): **impact analysis** on top of the usage map.

- `usage::Impact::new(usage, breaking)` → `{files, modules, risk}`, where
  `modules` are the top-level directories that reference the dependency and
  `risk` ranks the ripple: `high` (breaking bump + 3 files), `medium` (breaking
  bump, or 5+ files), `low` otherwise.
- JSON: each `outdated` entry gains `impact` (null without `--usage` and for
  unused deps); schema updated.
- Text: `high` risk is called out inline with the module count.
- Docs: README (en/ru); roadmap #4 marked done.
- tests: 82 (70 unit + 12 CLI).

## 0.23.0 - 2026-12-04
Feature (roadmap #2, inspired by CodeGraph's "graph"): **portfolio mode**.

- `--portfolio DIR` scans every project under DIR (≤5 levels, ≤200 projects,
  build/VCS dirs skipped) and aggregates: per-project summary, the union of
  outdated deps with a per-project breakdown, and dependencies shared by 2+
  projects with every version in use.
- `--json`: `{projects[], shared[], outdated[]}`. Text report adds
  `outdated across the portfolio` and `shared dependencies` sections plus
  `HAS-UNUSED` / `TIMED OUT` markers.
- Exit codes follow single-project mode: `1` if any project had errors, `3` on
  a deadline.
- `manifest::is_project_root()` exposes manifest detection for discovery.
- Docs: `--help`, README (en/ru) sections; roadmap #2 marked done.
- tests: 81 (69 unit + 12 CLI).

## 0.22.0 - 2026-12-04
Feature (roadmap #1, inspired by CodeGraph's "references"): **usage map**.

- `--usage`: lexical scan of the source tree reports, per dependency, how many
  lines reference it and in which files — no parser, no `regex` crate.
  Matched forms: `use` / `extern crate` (Rust, dashes→underscores), `import` /
  `from` (Python), quoted specifiers + `require` (Node, Go), `package:` (Dart),
  `use` / `new` (PHP, namespace-normalized), `using` (C#), `require` (Ruby).
- Zero references → the dep is flagged `unused` in the text report, marked on
  its `outdated` line, and listed in the new top-level `unused[]` array (removal
  candidates). Java/Maven is not matched and reports `usage: null`, never
  "unused".
- JSON: each `outdated` entry gains `usage: {references, files, unused}`;
  schema updated (`required` now includes `usage` and `unused`).
- Safety limits: 20 000 files, 1 MiB per file, 64 MiB total; generated trees
  (`target/`, `node_modules/`, `vendor/`, `dist/`, `.venv/`, …) are skipped.
- MCP: `scan_dependencies` gains `include_usage`.
- Docs: `--help`, README (en/ru) sections + architecture diagrams; stale "8 MiB
  cap" corrected to 32 MiB.
- tests: 77 (66 unit + 11 CLI).

## 0.21.0 - 2026-12-04
- Authors: `DeepSeek 4.1 (co-author)` → **DeepSeek Harness & Brothers**
  (`Cargo.toml` authors and both READMEs).
- README (en/ru): new *Authors* and *Acknowledgements* sections; thanks
  [CodeGraph](https://github.com/colbymchenry/codegraph) for the dependency-graph
  inspiration behind `--transitive` and the usage map.

## 0.20.0 - 2026-12-04
Audit #4 fixes (journal: `docs/AUDIT-2026-12-04-4.md`).

- registry: a mirror is only switched off for transport-level failures; a 404
  for one package no longer disables the mirror for the whole ecosystem. The
  breaker expires after 5 minutes, so long-lived MCP processes re-probe.
- mcp/http: per-request timeouts. `timeout_secs` now applies to the calling
  scan's worker threads only (thread-local override + per-request socket
  timeouts), so concurrent calls never overwrite each other.
- mcp: fixed-size worker pool (2–8) with a request queue replaces
  one-thread-per-request; no handle accumulation, bounded concurrency.
- mcp/cli/docs: `max_time_secs` / `--max-time` documented as a soft deadline
  (checked between work items, does not interrupt an in-flight request).
- ci: `release-macos` now runs after `release`, so macOS assets can never
  create a partial release first and the jobs do not race.
- CLI: global flags (`--help`, `--version`, `--schema`) are only recognized
  before `--`; after it every token is positional.
- tests: 71 (61 unit + 10 CLI), incl. `--` shielding, thread-local timeout and
  not-found classification.

## 0.19.0 - 2026-12-04
- `mcp-config --target codex`: prints the TOML `[mcp_servers.deps-watch]` block
  for OpenAI Codex (`~/.codex/config.toml` or a trusted project's
  `.codex/config.toml`), plus the `codex mcp add` one-liner hint.
- README (en/ru) and `--help`: Codex added to the integration targets table with
  a link to the official docs.

## 0.18.0 - 2026-12-04
Audit #3 fixes (journal: `docs/AUDIT-2026-12-04-3.md`).

- http: body cap raised 8 → 32 MiB — the 8 MiB cap (0.14.0) rejected large but
  legitimate registry documents (measured: npm `aws-sdk` full packument 10.1 MiB
  failed with `body too large`). Verified end-to-end: `aws-sdk` resolves again.
- registry: mirror circuit breaker — a mirror that fails once is skipped for the
  rest of the run, and the cache lookup key falls back to `public`, so fallback
  answers are cache hits again (no more double network per request).
- mcp: requests are handled on worker threads (a long scan no longer blocks
  `ping`/other calls); the tool gains `timeout_secs` and `max_time_secs`;
  in-flight work is joined before exit.
- mcp: strict env parsing — bad `DEPS_WATCH_CACHE_TTL` warns and falls back to
  3600; `DEPS_WATCH_NO_CACHE=0/false/empty` no longer disables the cache.
- http: `Host` header now includes non-default ports on plain-HTTP mirror GETs.
- CLI: `--` separator for project paths starting with `-`; `--schema` documented
  in `--help`.
- tests: 68 (59 unit + 9 CLI); MCP protocol test is order-independent; new
  offline exit-code-1 test via a dead proxy.

## 0.17.0 - 2026-12-04
- README (en/ru): cache scope table — what is cached (registry responses only)
  versus what is always fresh (manifests, lockfiles, OSV, changelogs, report).

## 0.16.0 - 2026-12-04
- MCP server now uses the on-disk registry cache (previously CLI-only): on by
  default with a 1-hour TTL, saved after every `tools/call`.
- Since `deps-watch mcp` takes no scan flags, the cache is configured via
  environment: `DEPS_WATCH_CACHE_TTL`, `DEPS_WATCH_CACHE_DIR`,
  `DEPS_WATCH_NO_CACHE=1`.
- Integration test covers the MCP protocol (initialize / tools/list / -32601 /
  tools/call) and default cache persistence.

## 0.15.0 - 2026-12-04
- README (en/ru): architecture section with a Mermaid flowchart and an ASCII
  diagram — entry points (CLI/MCP), the four scan stages, cache/Nexus side
  branches, the shared http.rs network layer and the report/exit codes.

## 0.14.0 - 2026-12-04
Remaining audit #2 items.

- http: response bodies are capped at 8 MiB; 3xx redirects are followed (up to 5
  hops, relative or same-scheme absolute `Location`).
- cache: `save()` renames over the existing file atomically and uses a
  per-process temp name.
- registry: `-ea` prerelease detection no longer misclassifies `1.0-earth`.
- CLI: `--flag=value` is accepted for value-taking flags.
- tests: 58 unit + 7 CLI integration (was 54 + 6).

## 0.13.0 - 2026-12-04
Audit #2 fixes (journal: `docs/AUDIT-2026-12-04-2.md`).

- exit code now counts `security_errors` too: an OSV-only outage exits `1`
  instead of `0` (the previous audit fix was incomplete).
- MCP: unknown methods get a JSON-RPC error `-32601` instead of silence, so
  OpenCode's `server/discover` probe fails fast instead of waiting for the
  startup timeout.
- pom: `${property}` expansion is bounded, so self-referential properties no
  longer hang the scan.
- cache: a fallback to the public registry is cached under `public`, never under
  the mirror key.
- CLI: `--timeout --json` no longer swallows the next flag as a value.
- tests: 54 unit + 6 CLI integration tests (was 52/0).

## 0.12.0 - 2026-12-04
- `mcp-config --target` now supports `zed`, `claude`, `opencode` (V2 `mcp.servers`),
  `vscode` (`.vscode/mcp.json`) and `dsh` (Cordis YAML patch). Each run prints the
  official docs link on stderr.
- Zed config updated to the current `command` + `args` shape.
- `--help` and README (en/ru) list the targets with links to the official docs.

## 0.11.0 - 2026-12-04
- CLI: detailed `--help` / `-h` and `--version` / `-V`; a bare `deps-watch` prints
  the help.
- Friendly hints instead of hard failures: unknown options, missing flag values
  and a missing project path print a hint and keep running where possible.
- `deps-watch mcp-config [--target zed|claude]` prints a ready-to-paste MCP client
  config with the absolute binary path.
- Tests: 52 unit tests (was 12) covering HTTP framing, proxy parsing, base64/PEM,
  manifest parsers, registry helpers, cache TTL, OSV parsing, Nexus mapping and
  the report renderer.
- README (en/ru): full options table, exit codes and MCP install instructions.

## 0.10.0 - 2026-12-04
Audit fixes (journal: `docs/AUDIT-2026-12-04.md`).

- security: OSV failures are now surfaced as errors (`security_errors` in JSON and
  text, non-zero exit) instead of silently meaning "no vulnerabilities".
- cache: keys include the data source (`public` / `mirror:<url>` /
  `cargo-registry:<url>`), so switching registries never serves stale versions.
- cache: atomic save (temp file + rename) and a 10k-entry cap.
- mcp: `include_transitive` is declared in the tool schema; Java added to the
  description.
- pypi: PEP 503 name normalization for simple-index mirrors (`typing-extensions`
  matches `typing_extensions-*.whl`).
- tls: `--ca-cert PEM` adds a corporate CA to the trust roots.
- pom: `${property}` versions are resolved, `<dependencyManagement>` versions are
  used as a fallback and no longer reported as direct dependencies.
- text: transitive findings are marked `(transitive)`.
- http: unframed responses no longer return dead connections to the keep-alive pool.
- socks5: credential/host length checks and greeting-version validation.
- gradle: block comments are stripped before parsing.
- tests: 12 unit tests (was 3).

## 0.9.0 - 2026-12-04
- `--transitive`: check security advisories for the whole lockfile dependency
  graph (`Cargo.lock`, `package-lock.json`, `composer.lock`, `Gemfile.lock`,
  `packages.lock.json`, `go.sum`), not just direct deps. Transitive findings are
  marked `(transitive)` / `indirect: true`.

## 0.8.0 - 2026-12-04
- `deps-watch schema` prints the report JSON Schema (also embedded at
  `src/report.schema.json`) for pipelines to validate against.
- On-disk registry response cache with TTL (`--cache-ttl`, `--cache-dir`,
  `--no-cache`); cache hits show `[cached]` in the progress.

## 0.7.0 - 2026-12-04
- Java support: parse `pom.xml` and `build.gradle`/`build.gradle.kts`, look up
  Maven Central (`maven-metadata.xml`, stable versions preferred), and check OSV
  `Maven` advisories. Nexus `maven2` repositories are adopted as mirrors.

## 0.6.0 - 2026-12-04
- `--nexus URL` reads the Sonatype Nexus repositories API
  (`/service/rest/v1/repositories`) and adopts proxy repositories as per-format
  mirrors (npm, PyPI, NuGet, RubyGems, Cargo, Go).
- PyPI mirror support parses the simple index; Cargo uses the sparse index; the
  other formats use their native mirror API paths.

## 0.5.0 - 2026-12-04
- Egress proxies: SOCKS5 (with username/password auth), SOCKS4a, HTTP CONNECT
  and HTTPS CONNECT (`--proxy URL`; `HTTPS_PROXY` / `ALL_PROXY` / `HTTP_PROXY`
  fallback).
- `--cargo-registry URL` queries a cargo sparse registry (e.g. a Sonatype Nexus
  Cargo proxy) instead of the crates.io API.

## 0.4.0 - 2026-12-04
- CI-friendly CLI: stage-by-stage progress on stderr (`[1/4] scanning manifests`,
  `[2/4] querying registries`, …) with per-dependency lines and error reporting.
- `--timeout SECS` (per-request, default 20) and `--max-time SECS` (overall
  deadline; truncates remaining work and reports `timed_out`).
- `--quiet` to suppress progress. Exit codes: `0` ok, `1` errors, `3` timed out.

## 0.3.0 - 2026-12-04
- Connection reuse: one persistent TLS connection per registry host (keep-alive),
  with automatic fallback to a fresh connection when a pooled one is stale.
  A scan now pays one TLS handshake per registry instead of one per request.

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
