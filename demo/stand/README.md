# Network stand: proxy, Nexus, Go proxy, Pushgateway

A reproducible Docker Compose stand for the network model deps-watch implements:
**external registries go through the egress proxy; the local contour is reached
directly.** It also exercises `--nexus` mirror discovery and `--metrics-push`.

```
        host                              containers
        deps-watch scan
            |
            |  HTTPS_PROXY -> 3128
            +---------------------------> squid  -------------------> api.osv.dev, external registries
            |                             (logged in /var/log/squid/access.log)
            |
            |  direct (bypass) -> 8081
            +---------------------------> nexus --- http ---> goproxy:80  (Go proxy upstream)
            |
            |  direct (bypass) -> 9091
            +---------------------------> pushgateway
```

Only external traffic shows up in the squid access log. Requests to Nexus, the Go
proxy and Pushgateway go straight to their ports, which is exactly the bypass
behaviour the scan should demonstrate.

## Services

| Service | Host endpoint | Purpose |
|---|---|---|
| `squid` | `127.0.0.1:3128` | egress HTTP/HTTPS proxy (CONNECT tunnel + access log) |
| `goproxy` | `127.0.0.1:18080` | static files: a tiny Go module proxy and a cargo sparse index |
| `nexus` | `127.0.0.1:8081` | mirror discovery (`/service/rest/v1/repositories`) |
| `nexus-provision` | one-shot | accepts the EULA, enables anonymous read, creates the `go-proxy` repository |
| `pushgateway` | `127.0.0.1:9091` | `--metrics-push` target |

All published ports bind to `127.0.0.1`, so the stand is not an open proxy.

## Run

```bash
docker compose -f demo/stand/docker-compose.yml up -d

# First boot of Nexus takes 1-2 minutes. The one-shot provisioner waits for it,
# accepts the Community Edition EULA, enables anonymous read and creates the
# "go" proxy repository pointing at the static goproxy service.
docker compose -f demo/stand/docker-compose.yml logs -f nexus-provision
# ...wait for: [nexus-provision] done
```

Then run a scan from the repository root. Point external traffic at squid and
keep the local services on the bypass list:

```bash
export HTTPS_PROXY=http://localhost:3128
export HTTP_PROXY=http://localhost:3128
export NO_PROXY=localhost,127.0.0.1

BIN=./target/release/deps-watch   # or target/debug/deps-watch

# Go: example.com/stand resolves through Nexus -> goproxy:80 -> v1.2.3
$BIN scan demo/stand/sample/go \
  --nexus http://localhost:8081 \
  --metrics-push http://localhost:9091/metrics/job/deps-watch \
  --security

# Cargo: stan 0.1.0 resolves through the standalone sparse index to 1.2.3
$BIN scan demo/stand/sample/cargo \
  --cargo-registry http://localhost:18080/cargo
```

Expected Go output:

```
nexus: N repositories, adopting M mirrors
  go <- http://localhost:8081/repository/go-proxy
  [go] example.com/stand: v0.0.0 -> v1.2.3
metrics: pushed to http://localhost:9091/metrics/job/deps-watch
```

Expected Cargo output: `stan: 0.1.0 -> 1.2.3`.

## Verify the network model

```bash
# 1. External traffic was proxied (OSV calls from the --security pass):
docker compose -f demo/stand/docker-compose.yml exec -T squid \
  tail /var/log/squid/access.log | grep api.osv.dev

# 2. Local services never reach the proxy (count should be 0):
docker compose -f demo/stand/docker-compose.yml exec -T squid \
  grep -c localhost /var/log/squid/access.log

# 3. Snapshots landed in Pushgateway:
curl -s http://localhost:9091/metrics | grep deps_watch_

# 4. Nexus discovery without credentials (what --nexus does):
curl -s http://localhost:8081/service/rest/v1/repositories
```

`--security` needs internet for the "external through squid" leg. Offline, the
scan still completes and the local bypass legs (Nexus, goproxy, Pushgateway)
work, but the squid log stays empty.

## How provisioning works

`nexus-provision.sh` runs as a one-shot `curlimages/curl` service with the
`nexus-data` volume mounted read-only. It:

1. waits for `/service/rest/v1/status`;
2. accepts the Community Edition EULA via `POST /service/rest/v1/system/eula`
   (Nexus CE 3.77+ blocks component downloads until then);
3. enables anonymous access so unauthenticated mirror discovery works;
4. allowlists the `goproxy` host in `PUT /service/rest/v1/security/ssrf-protection`
   (new Nexus installs reject proxy remotes that resolve to private Docker IPs);
5. creates the `go-proxy` repository (`POST /service/rest/v1/repositories/go/proxy`)
   pointing at `http://goproxy:80`.

It is idempotent: re-running reports "repository already exists".

## Teardown

```bash
# Stop the stack, keep the provisioned Nexus volume (fast restart):
docker compose -f demo/stand/docker-compose.yml down

# Wipe Nexus data and its generated admin password:
docker compose -f demo/stand/docker-compose.yml down -v
```

## Notes

- The `goproxy` container serves files from `goproxy/root/`. `example.com/stand/@latest`
  answers the Go proxy query, and `cargo/st/an/stan` is the cargo sparse index for
  `stan` (path shape: `st/an/stan`).
- `nexus` also discovers the image's built-in `maven-central` and `nuget.org-proxy`
  repositories; only the `go` mirror is relevant to the samples here.
- If host port 18080 is taken, change the `goproxy` mapping in `docker-compose.yml`
  and the `--cargo-registry` URL.
