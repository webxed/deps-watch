#!/usr/bin/env bash
# Materialize the pinned coverage corpus into testbed/corpus/.
#
# Usage:
#   testbed/fetch.sh                 # every project
#   testbed/fetch.sh --only axios    # a comma-separated subset
#   testbed/fetch.sh --force         # re-download even if the ref matches
#
# Downloads a source tarball for the exact commit pinned in projects.tsv
# (codeload.github.com), so no git history is needed and a fetch is
# reproducible. Existing checkouts are reused unless --force is given.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

projects="testbed/projects.tsv"
corpus="testbed/corpus"
refs="$corpus/.refs"
only=""
force=0

while [ "$#" -gt 0 ]; do
    case "$1" in
        --only)
            [ "$#" -ge 2 ] || {
                echo "--only needs a value" >&2
                exit 2
            }
            only="$2"
            shift 2
            ;;
        --force)
            force=1
            shift
            ;;
        -h | --help)
            sed -n '2,12p' "$0"
            exit 0
            ;;
        *)
            echo "unknown argument: $1" >&2
            exit 2
            ;;
    esac
done

mkdir -p "$corpus" "$refs"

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
while IFS='|' read -r slug repo ref ecosystem subdir source min_deps note; do
    case "$slug" in
        '' | '#'*) continue ;;
    esac
    if [ -z "$repo" ] || [ -z "$ref" ] || [ -z "$ecosystem" ] || [ -z "$subdir" ]; then
        echo "malformed projects.tsv line for '$slug'" >&2
        exit 1
    fi
    in_only "$slug" || continue

    dest="$corpus/$slug"
    marker="$refs/$slug"
    if [ "$force" -eq 0 ] && [ -f "$marker" ] && [ "$(cat "$marker")" = "$ref" ]; then
        echo "cached   $slug ($ref)"
        continue
    fi

    echo "fetching $slug ($repo @ ${ref:0:12})"
    tmp="$corpus/.$slug.tar.gz"
    url="https://codeload.github.com/$repo/tar.gz/$ref"
    if ! curl -fsSL --retry 5 --retry-delay 2 --connect-timeout 20 --max-time 600 -o "$tmp" "$url"; then
        echo "FAILED to download $slug" >&2
        rm -f "$tmp"
        failed=1
        continue
    fi
    rm -rf "$dest"
    mkdir -p "$dest"
    # Some repositories carry symlinks into submodule paths that GitHub
    # tarballs do not include; that must not abort the fetch, because the
    # manifests we scan are regular files.
    if ! tar -xzf "$tmp" -C "$dest" --strip-components=1 2>"$corpus/.$slug.tar.log"; then
        echo "warning: tar reported errors for $slug; continuing" >&2
    else
        rm -f "$corpus/.$slug.tar.log"
    fi
    rm -f "$tmp"
    printf '%s\n' "$ref" >"$marker"
    echo "unpacked $slug -> $dest"
done <"$projects"

if [ "$failed" -ne 0 ]; then
    echo "some projects failed to download; re-run to retry" >&2
    exit 1
fi
echo "corpus ready in $corpus"
