#!/usr/bin/env bash
# deps-watch demo: clone a handful of top-starred projects (shallow, no history)
# and exercise every mode, writing reports into demo/reports/.
#
# Usage:
#   ./demo/demo.sh                        # full run
#   ./demo/demo.sh --no-clone             # reuse clones in the work dir
#   ./demo/demo.sh --only rust-codex      # run a subset (comma-separated)
#
# Environment:
#   DEPS_WATCH_BIN          explicit binary (default: newest of target/release|debug)
#   DEMO_WORK               clone directory (default: <repo>/.demo-work)
#   DEMO_TIMEOUT            per-run --max-time seconds (default: 90)
#   DEMO_PORTFOLIO_TIMEOUT  portfolio pass --max-time seconds (default: 300)
#   DEMO_COOLDOWN           pause before the portfolio pass, seconds (default: 60)
#
# Two deliberate design points:
#
#  * Modes run separately. `--usage` walks the whole source tree and, on a large
#    repository, would spend the entire --max-time budget and starve the
#    registry/OSV stages — that is how the first dry run produced reports
#    claiming "0 outdated" with no lookups at all.
#  * Reports are sanitized. deps-watch records the project by the path it was
#    given, so a raw report leaks this machine's directory layout. Each report is
#    rewritten so the clone directory becomes `owner/repo@<commit>`: readers see
#    which project at which commit was measured, not where the demo unpacked it.
#    Per-step timings go to each project's timings.txt.

set -uo pipefail

DEMO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$DEMO_DIR/.." && pwd)"
REPORTS="$DEMO_DIR/reports"
WORK="${DEMO_WORK:-$REPO_ROOT/.demo-work}"
# deps-watch resolves the clone to a native path (`C:/Users/...`) while Git Bash
# keeps the work dir POSIX (`/c/Users/...`). Convert it so the sanitizer below
# actually matches; on POSIX hosts cygpath is absent and nothing changes.
if command -v cygpath >/dev/null 2>&1; then
  WORK="$(cygpath -m "$WORK")"
elif printf '%s' "$WORK" | grep -Eq '^/[A-Za-z]/'; then
  # Git Bash drive path (/c/...) but no cygpath: the sanitizer would match the
  # POSIX spelling while reports carry the native one, leaking machine paths.
  echo "warning: cygpath not found and WORK looks like a Git Bash path ($WORK); reports may keep machine paths" >&2
fi
TIMEOUT="${DEMO_TIMEOUT:-90}"
PORTFOLIO_TIMEOUT="${DEMO_PORTFOLIO_TIMEOUT:-300}"
NO_CLONE=0
ONLY=""
while [ $# -gt 0 ]; do
  case "$1" in
    --no-clone) NO_CLONE=1 ;;
    --only) ONLY="${2:-}"; shift ;;
    *) echo "unknown argument: $1 (supported: --no-clone, --only slug[,slug])" >&2; exit 1 ;;
  esac
  shift
done

# `timeout` is coreutils; macOS may only have `gtimeout`, or neither.
with_timeout() {
  local secs="$1"; shift
  if command -v timeout >/dev/null 2>&1; then timeout "$secs" "$@"; return $?; fi
  if command -v gtimeout >/dev/null 2>&1; then gtimeout "$secs" "$@"; return $?; fi
  "$@"
}

# Newest of the two builds: a stale release binary would demo an older tool.
find_bin() {
  if [ -n "${DEPS_WATCH_BIN:-}" ] && [ -x "$DEPS_WATCH_BIN" ]; then echo "$DEPS_WATCH_BIN"; return; fi
  local newest="" newest_ts=0 ts candidate
  for candidate in "$REPO_ROOT/target/release/deps-watch" "$REPO_ROOT/target/debug/deps-watch"; do
    [ -x "$candidate" ] || continue
    ts=$(stat -c %Y "$candidate" 2>/dev/null || stat -f %m "$candidate" 2>/dev/null || echo 0)
    if [ "$ts" -ge "$newest_ts" ]; then newest="$candidate"; newest_ts="$ts"; fi
  done
  if [ -n "$newest" ]; then echo "$newest"; return; fi
  command -v deps-watch 2>/dev/null || true
}

# Milliseconds since epoch (best effort; seconds if bash < 5).
now_ms() {
  if [ -n "${EPOCHREALTIME:-}" ]; then
    local t="${EPOCHREALTIME/,/.}"
    local s="${t%.*}" f="${t#*.}"
    echo "$(( s * 1000 + 10#${f:0:3} ))"
  else
    echo "$(date +%s)000"
  fi
}

BIN="$(find_bin)"
if [ -z "$BIN" ]; then
  echo "deps-watch binary not found. Build it first: cargo build --release" >&2
  exit 1
fi

mkdir -p "$REPORTS" "$WORK"
echo "binary: $BIN"
VERSION_LINE="$("$BIN" --version | head -1)"
VERSION_SHORT="$(echo "$VERSION_LINE" | awk '{print $NF}')"
echo "$VERSION_LINE"

# slug|name|ecosystem|url[|profile] — one project per ecosystem, from the
# Top-100 by stars; Signal-Android adds Gradle version-catalog coverage.
# An optional fifth field `full` adds the latest-feature showcase (audit report
# formats, changelogs, metrics) on top of the standard modes.
PROJECTS=(
  "rust-codex|openai/codex|Rust|https://github.com/openai/codex"
  "python-yt-dlp|yt-dlp/yt-dlp|Python|https://github.com/yt-dlp/yt-dlp"
  "javascript-react|react/react|JavaScript|https://github.com/react/react"
  "typescript-excalidraw|excalidraw/excalidraw|TypeScript|https://github.com/excalidraw/excalidraw"
  "go-ollama|ollama/ollama|Go|https://github.com/ollama/ollama"
  "dart-flutter|flutter/flutter|Dart|https://github.com/flutter/flutter"
  "csharp-powertoys|microsoft/PowerToys|C#|https://github.com/microsoft/PowerToys"
  "java-hello-algo|krahets/hello-algo|Java|https://github.com/krahets/hello-algo"
  "kotlin-signal-android|signalapp/Signal-Android|Kotlin|https://github.com/signalapp/Signal-Android"
  "php-composer|composer/composer|PHP|https://github.com/composer/composer"
  "ruby-sinatra|sinatra/sinatra|Ruby|https://github.com/sinatra/sinatra"
  "javascript-omniroute|cheaper-inference/OmniRoute|JavaScript|https://github.com/cheaper-inference/OmniRoute|full"
)

if [ -n "$ONLY" ]; then
  filtered=()
  IFS=',' read -r -a want <<< "$ONLY"
  for entry in "${PROJECTS[@]}"; do
    for w in "${want[@]}"; do
      [ "${entry%%|*}" = "$w" ] && { filtered+=("$entry"); break; }
    done
  done
  if [ ${#filtered[@]} -eq 0 ]; then
    echo "no demo project matches --only '$ONLY'" >&2
    exit 1
  fi
  PROJECTS=("${filtered[@]}")
fi

# A full run rebuilds every report from scratch. An --only run must keep the
# other projects' reports, so it clears just the slugs it will rewrite.
if [ -n "$ONLY" ]; then
  for entry in "${PROJECTS[@]}"; do
    rm -rf "${REPORTS}/${entry%%|*}"
  done
else
  rm -rf "$REPORTS"/*
fi

SUMMARY="$REPORTS/summary.txt"
{
  echo "deps-watch demo - $(date -u '+%Y-%m-%dT%H:%M:%SZ')"
  echo "$VERSION_LINE"
  echo
  printf '%-22s %-11s %10s %5s %9s %7s %7s %7s %8s %8s\n' \
    project ecosystem commit deps outdated vulns unused errors truncated secs
} > "$SUMMARY"

# ---- helpers --------------------------------------------------------------

jnum() { grep -o "\"$2\": [0-9]*" "$1" 2>/dev/null | head -1 | grep -o '[0-9]*$'; }
jcount() { grep -o "$2" "$1" 2>/dev/null | wc -l | tr -d ' '; }
# Truncation is per-stage: usage/transitive/incremental passes can hit the
# budget while report.json stays complete. Any artifact carrying
# `"timed_out": true` (JSON) or the text `TIMED OUT` marker counts.
jtrunc() {
  local dir="$1" f
  for f in report.json usage.json transitive.txt incremental-cold.txt incremental-warm.txt; do
    if grep -qE '"timed_out": true|TIMED OUT' "$dir/$f" 2>/dev/null; then
      echo yes
      return
    fi
  done
  echo no
}

# Count the elements of a top-level JSON array by key (`"outdated": [` -> N), or
# return the number if the key holds a scalar (portfolio.json). String values are
# skipped, so braces inside advisory text or URLs cannot skew the depth count.
jarrlen() {
  local file="$1" key="$2"
  [ -f "$file" ] || { echo '-'; return; }
  awk -v want="\"${key}\": " '
    { buf = buf $0 "\n" }
    END {
      pos = index(buf, want)
      if (pos == 0) { print 0; exit }
      i = pos + length(want)
      while (substr(buf, i, 1) ~ /[ \t\r\n]/) i++
      c = substr(buf, i, 1)
      if (c ~ /[0-9]/) {
        num = ""
        while (substr(buf, i, 1) ~ /[0-9]/) { num = num substr(buf, i, 1); i++ }
        print num + 0; exit
      }
      if (c != "[") { print 0; exit }
      depth = 0; count = 0; instr = 0; esc = 0; n = length(buf)
      for (i = i + 1; i <= n; i++) {
        c = substr(buf, i, 1)
        if (instr) {
          if (esc) esc = 0
          else if (c == "\\") esc = 1
          else if (c == "\"") instr = 0
          continue
        }
        if (c == "\"") { instr = 1; continue }
        if (c == "{")      { if (depth == 0) count++; depth++ }
        else if (c == "[") { depth++ }
        else if (c == "}") { depth-- }
        else if (c == "]") { if (depth == 0) break; depth-- }
      }
      print count
    }
  ' "$file"
}

# Strip the clone directory from a report file, in place.
#
# The path segments stay literal, but each separator is allowed to match a *run*
# of separators: JSON doubles backslashes (`C:\\Users`), plain text uses one, and
# POSIX paths use forward slashes. The ERE stops right after the slug, so a
# relative tail survives: `.../<slug>/Cargo.lock` -> `owner/repo@commit/Cargo.lock`.
# The `I` flag covers case-insensitive hits on case-insensitive filesystems.
# Mirror export::html esc(): & < > " ' become HTML entities. Used to build a
# second sanitizer regex for report.html, where paths are entity-escaped.
html_escape() {
  printf '%s' "$1" | sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g' -e 's/"/\&quot;/g' -e "s/'/\&#39;/g"
}

sanitize_file() {
  local file="$1" work_dir="$2" slug="$3" label="$4"
  [ -f "$file" ] || return 0
  local wk sl rx
  wk=$(printf '%s' "$work_dir" | sed -e 's/[][\\.^$*+?(){}|]/\\&/g' -e 's#/#([\\/]+)#g')
  sl=$(printf '%s' "$slug" | sed -e 's/[][\\.^$*+?(){}|]/\\&/g')
  rx="${wk}[\\/]+${sl}"
  sed -i.bak -E "s|${rx}|${label}|gI" "$file" 2>/dev/null || { rm -f "${file}.bak"; return 0; }
  rm -f "${file}.bak"
  # HTML export escapes paths through esc() (& -> &amp;, < -> &lt;, ...), so
  # the raw-work regex above misses them. Repeat with the escaped spelling.
  case "$file" in
    *.html)
      local hw hs
      hw=$(html_escape "$work_dir")
      hs=$(html_escape "$slug")
      wk=$(printf '%s' "$hw" | sed -e 's/[][\\.^$*+?(){}|]/\\&/g' -e 's@/@([\\/]+)@g')
      sl=$(printf '%s' "$hs" | sed -e 's/[][\\.^$*+?(){}|]/\\&/g')
      rx="${wk}[\\/]+${sl}"
      sed -i.bak -E "s|${rx}|${label}|gI" "$file" 2>/dev/null || { rm -f "${file}.bak"; return 0; }
      rm -f "${file}.bak"
      ;;
  esac
}

# Same separator-flexible matching, but for the bare work dir (no slug): any
# leftover reference becomes a neutral placeholder instead of a local path.
sanitize_dir_ref() {
  local file="$1" work_dir="$2"
  [ -f "$file" ] || return 0
  local wk
  wk=$(printf '%s' "$work_dir" | sed -e 's/[][\\.^$*+?(){}|]/\\&/g' -e 's#/#([\\/]+)#g')
  sed -i.bak -E "s|${wk}|<workspace>|gI" "$file" 2>/dev/null || { rm -f "${file}.bak"; return 0; }
  rm -f "${file}.bak"
}

# Rewrite any absolute path ending in this binary's name to the bare command.
# Mirrors demo.ps1: POSIX or Windows separators, optional drive letter, optional
# `.exe`. perl supplies the lookahead so `deps-watch-rs` mid-path is untouched.
# Without perl the pass is skipped with a warning: a demo must not ship this
# machine's paths silently.
sanitize_bin_ref() {
  local file="$1"
  [ -f "$file" ] || return 0
  if ! command -v perl >/dev/null 2>&1; then
    echo "warning: perl not found — $file may keep this machine's binary path" >&2
    return 0
  fi
  perl -i -pe 's{(?:[A-Za-z]:)?[\\/]+[^\n"]*?deps-watch(?:\.exe)?(?![A-Za-z0-9._/-])}{deps-watch}g' \
    "$file" || return 0
}

# Run one step; time it, append stderr to the per-project log, record timing and
# the exit code. Sets STEP_SECS for the caller's running total. Never aborts.
run_step() {
  local label="$1" stdout="$2" stderr_log="$3" timings="$4"
  shift 4
  printf '### %s\n' "$label" >> "$stderr_log"
  local start end code secs
  start=$(now_ms)
  "$BIN" "$@" 1> "$stdout" 2>> "$stderr_log"
  code=$?
  end=$(now_ms)
  secs=$(( (end - start) / 1000 ))
  STEP_SECS=$secs
  printf '%-20s %8s s   exit %s\n' "$label" "$secs" "$code" >> "$timings"
  printf '  %-20s %7s s\n' "$label" "$secs"
}

# ---- main loop ------------------------------------------------------------

for entry in "${PROJECTS[@]}"; do
  IFS='|' read -r slug name eco url feat <<< "$entry"
  dest="$WORK/$slug"
  out="$REPORTS/$slug"
  mkdir -p "$out"
  stderr_log="$out/stderr.log"
  timings="$out/timings.txt"
  : > "$timings"
  printf 'project: %s\n' "$name" > "$stderr_log"
  echo "== $slug ($eco) [$name]"
  total=0

  # ---- clone (shallow, no history) ----
  if [ "$NO_CLONE" -eq 0 ] && [ ! -d "$dest/.git" ]; then
    rm -rf "$dest"
    start=$(now_ms)
    # --depth 1: latest snapshot only; --single-branch: one ref.
    with_timeout 600 git clone --depth 1 --single-branch --quiet "$url" "$dest" \
      2> "$out/clone.log"
    code=$?
    end=$(now_ms)
    secs=$(( (end - start) / 1000 ))
    total=$((total + secs))
    printf '%-20s %8s s   exit %s\n' 'clone (depth 1)' "$secs" "$code" >> "$timings"
    printf '  %-20s %7s s\n' 'clone (depth 1)' "$secs"
    if [ "$code" -ne 0 ]; then
      echo "  clone failed (see clone.log)"
      printf '%-22s %-11s %10s\n' "$slug" "$eco" clone-failed >> "$SUMMARY"
      continue
    fi
  fi
  if [ ! -d "$dest" ]; then
    echo "  not cloned; skipping"
    printf '%-22s %-11s %10s\n' "$slug" "$eco" missing >> "$SUMMARY"
    continue
  fi

  # ---- identify the exact snapshot ----
  commit="$(git -C "$dest" rev-parse HEAD 2>/dev/null)"
  commit_date="$(git -C "$dest" log -1 --format=%cs 2>/dev/null)"
  short="${commit:0:8}"
  label="$name@$short"

  # ---- the modes, each with its own budget ----
  run_step 'report-json' "$out/report.json" "$stderr_log" "$timings" \
    "$dest" --json --security --max-time "$TIMEOUT" --timeout 15
  total=$((total + STEP_SECS))

  run_step 'report-text' "$out/report.txt" "$stderr_log" "$timings" \
    "$dest" --security --max-time "$TIMEOUT" --timeout 15
  total=$((total + STEP_SECS))

  # self-contained HTML report (no assets, no CDN) for the browser
  run_step 'report-html' "$out/report.html" "$stderr_log" "$timings" \
    "$dest" --security --format html --max-time "$TIMEOUT" --timeout 15
  total=$((total + STEP_SECS))

  run_step 'usage-json' "$out/usage.json" "$stderr_log" "$timings" \
    "$dest" --json --usage --max-time "$TIMEOUT" --timeout 15
  total=$((total + STEP_SECS))

  # transitive graph — only for lockfiles under the 300 KB demo limit
  lock_bytes=0
  for lf in Cargo.lock package-lock.json yarn.lock pnpm-lock.yaml go.sum \
            composer.lock Gemfile.lock pubspec.lock; do
    [ -f "$dest/$lf" ] && lock_bytes=$((lock_bytes + $(wc -c < "$dest/$lf")))
  done
  if [ "$lock_bytes" -gt 0 ] && [ "$lock_bytes" -lt 300000 ]; then
    run_step 'transitive' "$out/transitive.txt" "$stderr_log" "$timings" \
      "$dest" --security --transitive --max-time "$TIMEOUT" --timeout 15
    total=$((total + STEP_SECS))
  elif [ "$lock_bytes" -ge 300000 ]; then
    printf '%-20s %8s      skipped (lockfile %s B)\n' 'transitive' '-' "$lock_bytes" >> "$timings"
    printf '  %-20s %7s\n' 'transitive' 'skipped'
    echo "skipped: lockfile is $lock_bytes bytes (over the 300 KB demo limit)" \
      > "$out/transitive.skipped.txt"
  else
    printf '%-20s %8s      skipped (no recognised lockfile)\n' 'transitive' '-' >> "$timings"
    printf '  %-20s %7s\n' 'transitive' 'skipped'
    echo 'skipped: no lockfile the demo recognises in this clone' \
      > "$out/transitive.skipped.txt"
  fi

  # incremental: the cold run stores state, the warm run must reuse it
  state_file="$out/incremental-state.json"
  run_step 'incremental-cold' "$out/incremental-cold.txt" "$stderr_log" "$timings" \
    "$dest" --state "$state_file" --security --max-time "$TIMEOUT" --timeout 15
  total=$((total + STEP_SECS))
  run_step 'incremental-warm' "$out/incremental-warm.txt" "$stderr_log" "$timings" \
    "$dest" --state "$state_file" --security --max-time "$TIMEOUT" --timeout 15
  total=$((total + STEP_SECS))
  rm -f "$state_file"

  # ---- latest-feature showcase (project entries marked `full`) ------------
  # One --audit pass drives the newest report formats and the metrics sink;
  # the changelog fetcher runs on top of the standard JSON report.
  if [ "$feat" = 'full' ]; then
    changed="$out/changed-files.txt"
    printf 'package.json\npackage-lock.json\n' > "$changed"

    run_step 'audit-json' "$out/audit.json" "$stderr_log" "$timings" \
      "$dest" --audit --json --metrics-file "$out/metrics.prom" \
      --max-time "$TIMEOUT" --timeout 15
    total=$((total + STEP_SECS))

    run_step 'audit-openvex' "$out/audit.openvex.json" "$stderr_log" "$timings" \
      "$dest" --audit --format openvex --max-time "$TIMEOUT" --timeout 15
    total=$((total + STEP_SECS))

    run_step 'audit-cyclonedx' "$out/audit.cyclonedx.json" "$stderr_log" "$timings" \
      "$dest" --audit --format cyclonedx --max-time "$TIMEOUT" --timeout 15
    total=$((total + STEP_SECS))

    run_step 'audit-junit' "$out/audit.junit.xml" "$stderr_log" "$timings" \
      "$dest" --audit --format junit --max-time "$TIMEOUT" --timeout 15
    total=$((total + STEP_SECS))

    run_step 'audit-markdown' "$out/audit.md" "$stderr_log" "$timings" \
      "$dest" --audit --format markdown --changed-files "$changed" \
      --max-time "$TIMEOUT" --timeout 15
    total=$((total + STEP_SECS))

    run_step 'audit-github' "$out/audit.github.txt" "$stderr_log" "$timings" \
      "$dest" --audit --format github --changed-files "$changed" \
      --max-time "$TIMEOUT" --timeout 15
    total=$((total + STEP_SECS))

    run_step 'changelogs-json' "$out/changelogs.json" "$stderr_log" "$timings" \
      "$dest" --json --changelogs --max-time "$TIMEOUT" --timeout 15
    total=$((total + STEP_SECS))
  fi

  # ---- sanitize: reports name the project, not this machine's directory ----
  for f in report.json report.txt report.html usage.json transitive.txt \
           incremental-cold.txt incremental-warm.txt audit.json audit.openvex.json \
           audit.cyclonedx.json audit.junit.xml audit.md audit.github.txt \
           changelogs.json metrics.prom stderr.log; do
    sanitize_file "$out/$f" "$WORK" "$slug" "$label"
  done

  # The metrics sink echoes its own absolute path; neutralize the reports prefix.
  sanitize_dir_ref "$out/stderr.log" "$REPORTS"

  # ---- metadata + timings ----
  cat > "$out/meta.json" <<EOF
{
  "project": "$label",
  "repository": "$url",
  "ecosystem": "$eco",
  "commit": "$commit",
  "commit_date": "$commit_date",
  "deps_watch": "$VERSION_SHORT"
}
EOF
  printf '%-20s %8s s   total\n' 'total' "$total" >> "$timings"

  printf '%-22s %-11s %10s %5s %9s %7s %7s %7s %8s %8s\n' \
    "$slug" "$eco" "$short" \
    "$(jnum "$out/report.json" total)" \
    "$(jarrlen "$out/report.json" outdated)" \
    "$(jarrlen "$out/report.json" security)" \
    "$(jarrlen "$out/usage.json" unused)" \
    "$(jnum "$out/report.json" errors)" \
    "$(jtrunc "$out")" \
    "$total" >> "$SUMMARY"
done

# ---- portfolio over the clones (or just the selected one) ------------------
PORTFOLIO_ROOT="$WORK"
if [ -n "$ONLY" ]; then
  IFS='|' read -r first_slug _rest <<< "${PROJECTS[0]}"
  PORTFOLIO_ROOT="$WORK/$first_slug"
fi
echo "== portfolio"
# Registry rate limits: crates.io answers 429 under a burst fired right
# after the per-project passes. Cool down before the portfolio pass;
# DEMO_COOLDOWN seconds (default 60, 0 disables).
# A bad DEMO_COOLDOWN must not abort the demo: fall back to 60 s and say so,
# exactly like demo.ps1. awk compares, so fractional seconds work too.
COOLDOWN="${DEMO_COOLDOWN:-60}"
case "$COOLDOWN" in
  '' | . | *. | *..* | *[!0-9.]*)
    echo "   DEMO_COOLDOWN is not a non-negative number; using default 60s" >&2
    COOLDOWN=60
    ;;
esac
if awk "BEGIN { exit !($COOLDOWN > 0) }"; then
  echo "   cooling down ${COOLDOWN}s before portfolio pass"
  sleep "$COOLDOWN"
fi
portfolio_timings="$REPORTS/timings.txt"
: > "$portfolio_timings"
portfolio_stderr="$REPORTS/portfolio.stderr.log"
printf '## portfolio + extras\n' > "$portfolio_stderr"
portfolio_total=0

run_step 'portfolio-json' "$REPORTS/portfolio.json" "$portfolio_stderr" "$portfolio_timings" \
  --portfolio "$PORTFOLIO_ROOT" --json --security --max-time "$PORTFOLIO_TIMEOUT" --timeout 15
portfolio_total=$((portfolio_total + STEP_SECS))

run_step 'portfolio-text' "$REPORTS/portfolio.txt" "$portfolio_stderr" "$portfolio_timings" \
  --portfolio "$PORTFOLIO_ROOT" --security --max-time "$PORTFOLIO_TIMEOUT" --timeout 15
portfolio_total=$((portfolio_total + STEP_SECS))

# Portfolio rows reference every clone dir; relabel each one individually.
for entry in "${PROJECTS[@]}"; do
  IFS='|' read -r slug name _eco _url <<< "$entry"
  [ -d "$WORK/$slug" ] || continue
  commit="$(git -C "$WORK/$slug" rev-parse --short=8 HEAD 2>/dev/null)"
  label="$name@$commit"
  for f in "$REPORTS/portfolio.json" "$REPORTS/portfolio.txt"; do
    sanitize_file "$f" "$WORK" "$slug" "$label"
  done
done

# Neutralize any leftover work-dir reference in the portfolio outputs.
for f in "$REPORTS/portfolio.json" "$REPORTS/portfolio.txt" "$portfolio_stderr"; do
  sanitize_dir_ref "$f" "$WORK"
done

# ---- extras: integration config, schema, help -----------------------------
run_step 'mcp-config-zed' "$REPORTS/mcp-config-zed.json" "$portfolio_stderr" "$portfolio_timings" \
  mcp-config --target zed
run_step 'mcp-config-codex' "$REPORTS/mcp-config-codex.toml" "$portfolio_stderr" "$portfolio_timings" \
  mcp-config --target codex
run_step 'schema' "$REPORTS/report.schema.json" "$portfolio_stderr" "$portfolio_timings" schema
run_step 'help' "$REPORTS/help.txt" "$portfolio_stderr" "$portfolio_timings" --help
run_step 'version' "$REPORTS/version.txt" "$portfolio_stderr" "$portfolio_timings" --version
run_step 'update-json' "$REPORTS/update.json" "$portfolio_stderr" "$portfolio_timings" --update --json

# mcp-config echoes this binary's absolute path — machine-specific noise in a
# shared report. Rewrite it to the bare command name; hints that already say
# `deps-watch` are unaffected (sanitize_bin_ref matches paths, not bare words).
# The per-project logs are absent from the list on purpose: only mcp-config
# calls `current_exe()`, so nothing else can print this machine's layout.
for f in mcp-config-zed.json mcp-config-codex.toml portfolio.stderr.log; do
  sanitize_bin_ref "$REPORTS/$f"
done

printf '%-20s %8s s   total\n' 'total' "$portfolio_total" >> "$portfolio_timings"

echo
echo "done — reports in $REPORTS"
cat "$SUMMARY"
