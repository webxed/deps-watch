#!/bin/sh
# Provision the demo Nexus without the web UI.
#
# deps-watch discovers mirrors by calling GET /service/rest/v1/repositories with
# no credentials, so the stand has to (1) allow anonymous read of that API and
# (2) create a "go" proxy repository that points at the static goproxy service.
#
# Runs as a one-shot compose service (curlimages/curl) with the nexus-data
# volume mounted read-only to read the first-start admin password. Safe to
# re-run: an already-existing repository is treated as success.

set -eu

NEXUS="${NEXUS_URL:-http://nexus:8081}"
PW_FILE="${NEXUS_PASSWORD_FILE:-/nexus-data/admin.password}"
REPO="${GO_REPO_NAME:-go-proxy}"
UPSTREAM="${GO_UPSTREAM:-http://goproxy:80}"

say() { printf '%s %s\n' "[nexus-provision]" "$*"; }

wait_http() {
    url="$1"
    i=0
    while [ "$i" -lt 150 ]; do
        if curl -fsS -o /dev/null "$url" 2>/dev/null; then
            return 0
        fi
        i=$((i + 1))
        sleep 2
    done
    return 1
}

say "waiting for Nexus at $NEXUS (first boot can take 1-2 min)"
if ! wait_http "$NEXUS/service/rest/v1/status"; then
    say "Nexus did not become ready; giving up"
    exit 1
fi

i=0
while [ ! -s "$PW_FILE" ]; do
    i=$((i + 1))
    if [ "$i" -ge 90 ]; then
        say "admin.password not found at $PW_FILE; giving up"
        exit 1
    fi
    sleep 2
done

PASS="$(cat "$PW_FILE")"
AUTH="admin:$PASS"
JSON='Content-Type: application/json'

# Nexus Community Edition (3.77+) blocks component downloads until an admin
# accepts the EULA. Read the disclaimer, flip "accepted" to true and post it
# back verbatim (the text contains non-ASCII quotes, so keep the bytes intact).
say "accepting the Community Edition EULA"
if curl -fsS -u "$AUTH" "$NEXUS/service/rest/v1/system/eula" -o /tmp/eula.json 2>/dev/null \
    && [ -s /tmp/eula.json ]; then
    sed 's/"accepted"[[:space:]]*:[[:space:]]*false/"accepted":true/' /tmp/eula.json > /tmp/eula-ok.json
    CODE=$(curl -s -o /tmp/eula-out -w '%{http_code}' -u "$AUTH" \
        -H 'Content-Type: application/json; charset=UTF-8' -X POST \
        --data-binary @/tmp/eula-ok.json "$NEXUS/service/rest/v1/system/eula")
    case "$CODE" in
        2*) say "EULA accepted" ;;
        *)  say "warning: EULA POST returned HTTP $CODE"; cat /tmp/eula-out 2>/dev/null || true ;;
    esac
else
    say "note: no EULA API (older Nexus); nothing to accept"
fi

say "enabling anonymous access"
curl -fsS -u "$AUTH" -H "$JSON" -X PUT \
    "$NEXUS/service/rest/v1/security/anonymous" \
    -d '{"enabled":true,"userId":"anonymous","realmName":"NexusAuthorizingRealm"}' \
    >/dev/null 2>&1 || say "warning: could not enable anonymous access"

# New Nexus installs enable SSRF protection, which rejects a repo whose remote
# resolves to a private Docker-network IP. Allowlist the goproxy host (it must
# resolve to a private IP).
say "allowlisting the goproxy host in SSRF protection"
curl -fsS -u "$AUTH" -H "$JSON" -X PUT \
    "$NEXUS/service/rest/v1/security/ssrf-protection" \
    -d '{"enabled":true,"allowedIPs":[],"allowedDomains":["goproxy"]}' \
    >/dev/null 2>&1 || say "warning: could not update SSRF protection"

PAYLOAD="$(cat <<EOF
{
  "name": "$REPO",
  "online": true,
  "storage": {"blobStoreName": "default", "strictContentTypeValidation": true},
  "proxy": {"remoteUrl": "$UPSTREAM", "contentMaxAge": 1440, "metadataMaxAge": 1440},
  "negativeCache": {"enabled": true, "timeToLive": 1440},
  "httpClient": {"blocked": false, "autoBlock": true}
}
EOF
)"

say "creating go proxy repository '$REPO' -> $UPSTREAM"
# Nexus uses "go" as the format id; fall back to "golang" on older/newer builds.
for FMT in go golang; do
    CODE=$(curl -s -o /tmp/repo.out -w '%{http_code}' -u "$AUTH" -H "$JSON" \
        -X POST "$NEXUS/service/rest/v1/repositories/$FMT/proxy" -d "$PAYLOAD")
    case "$CODE" in
        2*)
            say "repository created (format=$FMT)"
            FMT_OK="$FMT"
            break
            ;;
        404)
            continue
            ;;
        *)
            if grep -qi 'already' /tmp/repo.out 2>/dev/null; then
                say "repository already exists"
                FMT_OK="$FMT"
                break
            fi
            say "create with format=$FMT failed (HTTP $CODE):"
            cat /tmp/repo.out 2>/dev/null || true
            ;;
    esac
done
[ "${FMT_OK:-}" ] || { say "could not create the repository"; exit 1; }

say "verifying anonymous discovery"
if curl -fsS "$NEXUS/service/rest/v1/repositories" -o /tmp/repos.json 2>/dev/null; then
    say "repositories visible without credentials:"
    grep -o '"name":"[^"]*"' /tmp/repos.json || true
else
    say "warning: anonymous discovery still denied — deps-watch --nexus may not see mirrors"
fi

say "done"
