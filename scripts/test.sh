#!/usr/bin/env bash
# Cross-platform check runner (Linux, macOS, and Windows via Git Bash).
#
# Runs the same gates as CI:
#   1. formatting
#   2. lints, warnings denied
#   3. tests (unit, integration, doc)
#   4. rustdoc, warnings denied
#   5. optional release build
#
# Usage:
#   scripts/test.sh            # debug gates
#   scripts/test.sh --release  # also build the release binary
#
# Environment:
#   CARGO_TARGET_DIR  reuse an existing target directory. On Windows/MSVC this
#                     is how a prebuilt `ring` is shared, since a direct C build
#                     can fail (see AGENTS.md).
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

usage() {
    cat <<'EOF'
Cross-platform check runner (Linux, macOS, Windows via Git Bash).

Runs formatting, lints (warnings denied), tests, rustdoc with warnings denied,
and an optional release build.

Usage:
  scripts/test.sh            # debug gates
  scripts/test.sh --release  # also build the release binary

Environment:
  CARGO_TARGET_DIR  reuse an existing target directory (e.g. a prebuilt
                    `ring` on Windows/MSVC, see AGENTS.md).
EOF
}

release=0
for arg in "$@"; do
    case "$arg" in
        --release) release=1 ;;
        -h | --help)
            usage
            exit 0
            ;;
        *)
            echo "unknown argument: $arg" >&2
            exit 2
            ;;
    esac
done

step() {
    printf '\n==> %s\n' "$*"
    "$@"
}

step cargo fmt --all --check
step cargo clippy --all-targets --all-features --locked -- -D warnings
step cargo test --all-targets --all-features --locked

printf '\n==> cargo doc --no-deps --locked (warnings denied)\n'
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked

if [ "$release" -eq 1 ]; then
    step cargo build --release --locked
fi

printf '\nAll checks passed.\n'
