#!/usr/bin/env bash
# Run deps-watch against the materialized testbed corpus.
#
# Usage:
#   testbed/run.sh                          # current binary, default label
#   testbed/run.sh --label 1.x              # explicit output label
#   testbed/run.sh --bin ./old/deps-watch --label 0.31  # compare another build
#   testbed/run.sh --only axios,ollama      # a comma-separated subset
#   testbed/run.sh --security               # also query OSV advisories
#
# Each project is scanned with --json into testbed/out/<label>/<slug>.json;
# stderr and a meta file land next to it. The corpus must be fetched first
# (testbed/fetch.sh).
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

projects="testbed/projects.tsv"
corpus="testbed/corpus"
bin=""
label=""
only=""
max_time=120
security=0
strict=0

while [ "$#" -gt 0 ]; do
    case "$1" in
        --bin)
            [ "$#" -ge 2 ] || { echo "--bin needs a value" >&2; exit 2; }
            bin="$2"
            shift 2
            ;;
        --label)
            [ "$#" -ge 2 ] || { echo "--label needs a value" >&2; exit 2; }
            label="$2"
            shift 2
            ;;
        --only)
            [ "$#" -ge 2 ] || { echo "--only needs a value" >&2; exit 2; }
            only="$2"
            shift 2
            ;;
        --max-time)
            [ "$#" -ge 2 ] || { echo "--max-time needs a value" >&2; exit 2; }
            max_time="$2"
            shift 2
            ;;
        --security)
            security=1
            shift
            ;;
        --strict)
            strict=1
            shift
            ;;
        -h | --help)
            sed -n '2,13p' "$0"
            exit 0
            ;;
        *)
            echo "unknown argument: $1" >&2
            exit 2
            ;;
    esac
done

if [ -z "$bin" ]; then
    bin="${DEPS_WATCH_BIN:-}"
fi
crate_version="$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' Cargo.toml | head -1)"
if [ -z "$bin" ]; then
    target_base="${CARGO_TARGET_DIR:-target}"
    candidates=(
        "$target_base/release/deps-watch"
        "$target_base/release/deps-watch.exe"
        "$target_base/debug/deps-watch"
        "$target_base/debug/deps-watch.exe"
        target/release/deps-watch
        target/release/deps-watch.exe
        target/debug/deps-watch
        target/debug/deps-watch.exe
    )
    first=""
    for candidate in "${candidates[@]}"; do
        [ -x "$candidate" ] || continue
        [ -n "$first" ] || first="$candidate"
        if [ -n "$crate_version" ] && "$candidate" --version 2>/dev/null | grep -q " $crate_version"; then
            bin="$candidate"
            break
        fi
    done
    [ -n "$bin" ] || bin="$first"
fi
if [ -n "$bin" ] && [ -n "$crate_version" ]; then
    got="$("$bin" --version 2>/dev/null | head -1 || true)"
    case "$got" in
        *" $crate_version"*) ;;
        *)
            echo "warning: $bin reports '$got', Cargo.toml says $crate_version" >&2
            echo "         pass --bin PATH to choose a matching build" >&2
            ;;
    esac
fi
if [ -z "$bin" ] || [ ! -x "$bin" ]; then
    echo "deps-watch binary not found; build it or pass --bin PATH" >&2
    exit 1
fi

version="$("$bin" --version 2>/dev/null | head -1 || true)"
if [ -z "$label" ]; then
    label="$(printf '%s' "$version" | awk '{print $NF}')"
    [ -n "$label" ] || label="local"
fi

out="testbed/out/$label"
mkdir -p "$out"
{
    echo "deps-watch testbed run"
    echo "version: ${version:-unknown}"
    echo "binary: $bin"
    echo "label: $label"
    echo "date: $(date -u '+%Y-%m-%dT%H:%M:%SZ')"
} >"$out/meta.txt"

in_only() {
    [ -z "$only" ] && return 0
    local want
    IFS=',' read -r -a want <<<"$only"
    local w
    for w in "${want[@]}"; do
        [ "$w" = "$1" ] && return 0
    done
    return 1
}

failed=0
partial=0
ran=0
while IFS='|' read -r slug repo ref ecosystem subdir source note; do
    case "$slug" in
        '' | '#'*) continue ;;
    esac
    in_only "$slug" || continue

    root="$corpus/$slug"
    [ -d "$root" ] || { echo "skip $slug (not fetched)" >&2; continue; }
    if [ "$subdir" != "." ]; then
        root="$root/$subdir"
    fi

    args=("$root" "--json" "--max-time" "$max_time")
    if [ "$security" -eq 1 ]; then
        args+=("--security")
    fi

    if "$bin" "${args[@]}" >"$out/$slug.json" 2>"$out/$slug.stderr.log"; then
        bytes="$(wc -c <"$out/$slug.json" | tr -d ' ')"
        printf 'ok   %-18s %8s bytes\n' "$slug" "$bytes"
    else
        code=$?
        bytes="$(wc -c <"$out/$slug.json" 2>/dev/null | tr -d ' ' || true)"
        [ -n "$bytes" ] || bytes=0
        if [ "$bytes" -gt 0 ] && [ "$code" -eq 1 ]; then
            printf 'partial %-18s exit 1, %s bytes (see %s)\n' \
                "$slug" "$bytes" "$out/$slug.stderr.log" >&2
            partial=$((partial + 1))
            if [ "$strict" -eq 1 ]; then
                failed=1
            fi
        else
            printf 'FAIL %-18s exit %s (see %s)\n' "$slug" "$code" "$out/$slug.stderr.log" >&2
            failed=1
        fi
    fi
    ran=$((ran + 1))
done <"$projects"

if [ "$ran" -eq 0 ]; then
    echo "no corpus projects found for this selection; run testbed/fetch.sh" >&2
    exit 1
fi

echo "results in $out"
if [ "$partial" -gt 0 ]; then
    echo "$partial project(s) finished with registry errors (partial reports)" >&2
fi
[ "$failed" -eq 0 ]
