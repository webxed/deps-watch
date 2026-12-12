//! deps-watch CLI.

use std::io::IsTerminal;

/// Brand mark: three sources converging into one output (see `assets/`).
const MARK: &str = "●→";
/// One-line tagline under the banner.
const TAGLINE: &str = "9 ecosystems · no git · one binary · CLI + MCP server";

/// Accent colour for the mark, applied only when stdout is a real terminal and
/// the user has not opted out (NO_COLOR). Piped output stays plain, so logs,
/// greps and snapshot tests never see escape codes.
fn mark() -> String {
    let tty = std::io::stdout().is_terminal();
    let no_color = std::env::var_os("NO_COLOR").is_some();
    if tty && !no_color {
        format!("\x1b[38;5;208m{MARK}\x1b[0m")
    } else {
        MARK.to_string()
    }
}

/// Write `contents` to `path` via a sibling temp file and a rename, so a
/// concurrent reader (the node_exporter textfile collector) never observes a
/// truncated or half-written file while it is being rewritten.
fn write_atomic(path: &str, contents: &str) -> std::io::Result<()> {
    let target = std::path::Path::new(path);
    let dir = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(std::path::Path::to_path_buf)
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let file_name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "metrics".to_string());
    let tmp = dir.join(format!(".{file_name}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, contents)?;
    match std::fs::rename(&tmp, target) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// `●→ deps-watch <version>` plus the tagline.
fn print_banner() {
    println!("{} deps-watch {}", mark(), env!("CARGO_PKG_VERSION"));
    println!("   {TAGLINE}");
}

const HELP: &str = "\
deps-watch — find dependency updates and security advisories for a project.

USAGE
  deps-watch [scan] <project> [options]
  deps-watch mcp                                start the MCP server on stdin/stdout
  deps-watch mcp-config [--target T]            print a ready-to-paste client config
  deps-watch schema                             print the report JSON Schema
  deps-watch skill                              print this binary's agent SKILL.md
  deps-watch cache export|import                move the on-disk caches as one JSON bundle
  deps-watch config explain                     show effective settings and their sources
  deps-watch plan REPORT.json [--json]          recommend an update order from a scan report
  deps-watch watch <project> [--interval S]      scan periodically and emit JSONL deltas
  deps-watch upgrade <spec.json> [--out DIR]    render an upgrade-knowledge package
  deps-watch pr-check <path|owner/repo> [--json]
                                                would a pull request here be welcome?
  deps-watch --update [--json]                  check for a newer release and print update steps
  deps-watch --help | -h
  deps-watch --version | -V

OPTIONS
  --json               machine-readable report on stdout (progress stays on stderr)
  --changelogs         fetch changelogs for outdated dependencies (JSON output)
  --security           check OSV.dev advisories for the current versions
  --baseline FILE      diff security findings against a previous --json report
  --waivers FILE       suppress waived fingerprints from the delta and the
                       --fail-on-new/--fail-on-severity gates
                       (TOML: fingerprint, reason, owner, expires)
  --format FMT         output format: text (default), json, sarif, cyclonedx,
                       html, markdown (PR comment / CI step summary), github
                       (Actions annotations), junit (JUnit XML), openvex (VEX)
  --max-age-days N     flag findings older than N days (needs --state)
  --adaptive-aging     learn each project's time-to-fix and flag overdue findings
  --trend              show open-finding trends from the --state history
  --sla SPEC           per-severity SLA, e.g. critical=7,high=30,moderate=90,low=180
                       (needs --state); reported as `sla{}` and checked by
                       --fail-on-sla
  --fail-on-sla        exit 4 when a finding is past its severity SLA
  --min-cvss N         exit 4 when a finding's CVSS v3.1 base score is >= N
  --epss               attach FIRST.org EPSS exploitation estimates to advisories
  --min-epss N         exit 4 when a finding's EPSS probability is >= N (0-1)
                       (needs --security or --audit)
  --policy FILE        policy matrix (info/warn/fail rules over severity, cvss,
                       package/advisory globs); exit code per state
                       (needs --security or --audit)
  --audit              consolidated audit: advisories, yanked/deprecated versions,
                       licenses (implies --security; metadata: cargo, npm, pypi)
                       network-bound: one metadata lookup per dependency
                       with --transitive: check the whole lockfile graph too
  --deny-license LIST  with --audit: flag licenses matching LIST (comma-separated)
  --allow-license LIST with --audit: flag licenses NOT matching LIST
                       (SPDX ids or groups: permissive, weak-copyleft, copyleft)
  --fail-on-audit      exit 4 when --audit reports any finding
  --production-only    report only production dependencies (alias --exclude-dev):
                       drop confirmed dev-only packages from the report and the
                        --fail-on-* gates; unknown-role packages are kept
  --respect-dependabot honour .github/dependabot.yml (directories, ignore and
                       allow rules, incl. ignore versions); off unless set or
                       DEPS_WATCH_DEPENDABOT=1
  --metrics-file FILE  write a metrics exposition file (node_exporter textfile)
  --metrics-push URL   POST the exposition to a Pushgateway / VictoriaMetrics URL
  --metrics-label NAME value of the `project` metric label (default: basename)
  --metrics-format FMT metrics encoding for --metrics-file/push: prometheus
                       (default) or otel (OTLP/JSON)
  --sbom-diff FILE     compare current deps with a previous CycloneDX file
  --changed-files FILE manifests changed in this pull request (newline- or
                       NUL-separated, as from `git diff --name-only`); names
                       them in markdown, annotations and JSON. `-` = stdin
  --fail-on-new        exit 4 when --baseline reports new findings
  --fail-on-severity L exit 4 when a finding is at/above L (low|moderate|high|critical)
  --fail-on-unknown    exit 4 when --security leaves a check unknown or skipped
  --config FILE        read defaults from .deps-watch.toml
  --max-major N        exit 4 when more than N major updates are pending
  --host-gap-ms N      minimum gap between requests to one host (default 20)
  --no-discover-mirrors  ignore .cargo/config.toml registry redirects
  --transitive         also check the whole lockfile graph (needs --security or
                       --audit; slower)
  --usage              map where each dependency is imported/used in the code;
                       deps with zero references are flagged `unused`
                       (Rust/Python/Node/Dart/Go/PHP/C#/Ruby; Java is skipped)
  --portfolio DIR      scan every project under DIR and aggregate: shared deps,
                       union of outdated versions, per-project summary
  --state FILE         incremental state: skip projects whose manifests (and
                       sources, with --usage) are unchanged since the last run
  --incremental        same, with the state file in the default cache directory
  --state-ttl SECS     reuse window for stored reports (default 3600; 0 = never
                       reuse), because registry versions and OSV advisories move
  --timeout SECS       per-request timeout, connect+read+write (default 20)
  --max-time SECS      soft overall deadline, checked between work items;
                       remaining work is truncated (exit 3)
  --proxy URL          egress proxy: socks5://, socks4a://, http://, https://
                       credentials inline: socks5://user:pass@host:1080
  --no-proxy LIST      hosts reached directly, bypassing the proxy:
                       nexus.corp,10.0.0.0/8,.local,*.example.com:8443
  --proxy-all          proxy every host; disable automatic LAN detection
  --resolve HOST:PORT:IP  static IP for a direct connect (like curl --resolve);
                       repeatable, e.g. nexus.corp:443:10.0.0.5
  --dns-server IP[:PORT]  custom DNS for direct connects (repeatable or comma
                       separated; IPv6 in brackets; default port 53)
  --dns-search DOMAIN     search suffix for short names (comma separated),
                       e.g. corp.local
  --dns-tls            use DNS-over-TLS (port 853) for the servers above;
                       a server may also be given as tls://1.1.1.1
  --no-dns-tls         force plain DNS even if dns_tls is set in the config
  --hosts-file PATH    hosts file for direct connects (default: OS hosts)
  --ca-cert PEM        extra CA bundle for TLS (corporate CA)
  --cargo-registry URL cargo sparse registry, e.g. a Nexus Cargo proxy
  --nexus URL          discover mirrors from a Sonatype Nexus instance
  --no-cache           disable the on-disk registry and changelog caches
  --offline            use only local caches and never touch the network;
                       a cache miss is a lookup error, not `up to date`
  --record FILE        save every network response to FILE for later replay
  --metadata-only      with --record, store a digest and size instead of bodies
  --replay FILE        answer requests from a recording; a miss is an error
                       (pair with --no-cache so every lookup is replayed)
  --cache-ttl SECS     cache TTL in seconds, 0 disables (default 3600)
  --cache-dir DIR      cache directory (default: OS cache dir)
  --quiet, -q          suppress progress output
  --help, -h           show this help
  --version, -V        show the version
  --update             check crates.io and GitHub for a newer release, then
                       print cargo and git update instructions (--json for a
                       machine-readable report; --offline skips the network)
  --schema             alias for the `schema` subcommand
  --                   treat all following tokens as positional (project path)

OPTION DEPENDENCIES
  Some options only take effect together with another option or a report format.
  The tool prints a hint when one is used alone instead of ignoring it silently:
  --changelogs            needs --json (or --format json)
  --transitive            needs --security or --audit
  --fail-on-severity L    needs --security or --audit
  --fail-on-unknown       needs --security or --audit
  --fail-on-new           needs --baseline
  --baseline FILE         needs --security or --audit
  --waivers FILE          needs --security or --audit
  --max-age-days N        needs --state or --incremental
  --adaptive-aging        needs --state or --incremental
  --trend                 needs --state or --incremental (and --security/--audit)
  --sla SPEC              needs --state and --security/--audit
  --fail-on-sla           needs --sla
  --min-cvss N            needs --security or --audit
  --min-epss N            needs --security or --audit
  --policy FILE           needs --security or --audit
  --deny-license LIST     needs --audit
  --allow-license LIST    needs --audit
  --fail-on-audit         needs --audit
  --changed-files FILE    reported by json, markdown and github formats
  --metrics-label NAME    needs --metrics-file or --metrics-push
  --metrics-format FMT    needs --metrics-file or --metrics-push
  --metadata-only         needs --record

ENVIRONMENT
  HTTPS_PROXY / ALL_PROXY / HTTP_PROXY   proxy used when --proxy is absent
  NO_PROXY / no_proxy   hosts reached without the proxy (when --no-proxy is absent)
  DEPS_WATCH_DNS        DNS servers for direct connects (when --dns-server is absent)
  DEPS_WATCH_DNS_SEARCH search domains for short names (when --dns-search is absent)
  DEPS_WATCH_DNS_TLS    1/true/on enables DNS-over-TLS, 0/false/off disables
                       (when --dns-tls/--no-dns-tls is absent)
  DEPS_WATCH_HOSTS      hosts file for direct connects (when --hosts-file is absent)
  DEPS_WATCH_OFFLINE    1/true/on runs the MCP server offline (CLI uses --offline)

EXIT CODES
  0  success
  1  some lookups failed (registry or OSV)
  2  invalid usage / bad arguments
  3  --max-time deadline truncated the scan
  4  a policy gate failed, or `upgrade check` found drift/tampering

CACHE SNAPSHOTS
  deps-watch cache export [--cache-dir DIR] [--out FILE]
      Write the registry, changelog, HTTP and upgrade-note caches to one JSON
      bundle (stdout without --out); ship it to an air-gapped host or CI.
  deps-watch cache import FILE [--cache-dir DIR]
      Merge a bundle into the cache directory; `-` reads stdin. Equally or newer
      local entries are kept. Pair with `scan --offline` to scan without network.

MCP
  deps-watch mcp                         serve MCP over stdio (tool: scan_dependencies)
  deps-watch mcp-config [--target T]     print a ready-to-paste client config
    T = zed (default) | claude | opencode | vscode | codex | dsh (YAML patch)

  Config docs:
    zed       https://zed.dev/docs/ai/mcp
    claude    https://modelcontextprotocol.io/quickstart/user
    opencode  https://opencode.ai/docs/mcp-servers
    vscode    https://code.visualstudio.com/docs/agent-customization/mcp-servers
    codex     https://developers.openai.com/codex/mcp
    dsh       https://github.com/deepseek-ai/deepseek-harness

UPGRADE KNOWLEDGE
  deps-watch upgrade <spec.json> [--out DIR] [--json]
      Render a neutral upgrade package from an adapter-produced JSON spec:
      SKILL.md, references/versions/<v>.md, availability, compatibility and
      manifest.json with SHA-256 of every file. DIR defaults to ./upgrade-skill.
      --json prints the manifest instead of a one-line summary.
  deps-watch upgrade rust [--from V] [--to V|latest] [--cargo-toml FILE]
                          [--out DIR] [--spec-out FILE] [--project DIR]
                          [--offline] [--refresh] [--cache-dir DIR] [--json]
                          [--quiet]
      Build the Rust package from releases.rs. --from is the version being
      left, or read from the project's pin with --project DIR (rust-toolchain,
      rust-toolchain.toml, Cargo.toml rust-version) or from one file with
      --cargo-toml; --to defaults to the current stable. Pages are cached for
      30 days; --offline rebuilds from the cache and --refresh bypasses it.
  deps-watch upgrade python [--from V] [--to V|latest] [--project DIR]
                          [--out DIR] [--spec-out FILE] [--offline]
                          [--refresh] [--cache-dir DIR] [--json] [--quiet]
      Build the CPython package from python.org release data and the
      What's New pages. Versions are minors (3.12 -> 3.13); --from may come
      from .python-version with --project DIR, and --to defaults to the
      current stable minor.
  deps-watch upgrade node [--from V] [--to V|latest] [--project DIR]
                          [--out DIR] [--spec-out FILE] [--offline]
                          [--refresh] [--cache-dir DIR] [--json] [--quiet]
      Build the Node.js package from the nodejs.org index and the Markdown
      changelog. Versions are majors (20 -> 22); --from may come from .nvmrc
      with --project DIR, and --to defaults to the current stable major.
  deps-watch upgrade go [--from V] [--to V|latest] [--project DIR]
                          [--out DIR] [--spec-out FILE] [--offline]
                          [--refresh] [--cache-dir DIR] [--json] [--quiet]
      Build the Go package from go.dev release history and release notes.
      Versions are minors (1.22 -> 1.23); --from may come from the go.mod
      directive with --project DIR, and --to defaults to the current stable
      minor.
  deps-watch upgrade jdk [--from V] [--to V|latest] [--project DIR]
                          [--out DIR] [--spec-out FILE] [--offline]
                          [--refresh] [--cache-dir DIR] [--json] [--quiet]
      Build the OpenJDK package from jdk.java.net and the OpenJDK project
      pages (JEPs + GA date). Versions are feature releases (21 -> 25); --from
      may come from pom.xml with --project DIR, and --to defaults to the
      current released JDK.
  deps-watch upgrade dotnet [--from V] [--to V|latest] [--project DIR]
                          [--out DIR] [--spec-out FILE] [--offline]
                          [--refresh] [--cache-dir DIR] [--json] [--quiet]
      Build the .NET package from the dotnet release-metadata index. Versions
      are channels (8.0 -> 10.0); --from may come from global.json or a
      .csproj TargetFramework with --project DIR, and --to defaults to the
      highest channel still in active support.
  deps-watch upgrade php [--from V] [--to V|latest] [--project DIR]
                          [--out DIR] [--spec-out FILE] [--offline]
                          [--refresh] [--cache-dir DIR] [--json] [--quiet]
      Build the PHP package from the php.net release JSON. Versions are minors
      (8.1 -> 8.4); --from may come from .php-version or composer.json with
      --project DIR, and --to defaults to the current stable minor.
  deps-watch upgrade ruby [--from V] [--to V|latest] [--project DIR]
                          [--out DIR] [--spec-out FILE] [--offline]
                          [--refresh] [--cache-dir DIR] [--json] [--quiet]
      Build the Ruby package from the ruby-lang.org releases table and each
      minor's NEWS.md. Versions are minors (3.3 -> 4.0); --from may come from
      .ruby-version or Gemfile with --project DIR, and --to defaults to the
      current stable minor.
  deps-watch upgrade check [--dir DIR] [--local] [--offline] [--json]
      Verify a rendered package: re-hash every document against manifest.json
      and compare its newest release with the current stable (unless --local).
      Drift uses the package's own ecosystem (rust, python, node, go, jdk,
      dotnet, php, ruby).
      Exit 0 ok, 1 error, 4 stale or tampered (CI gate).

EXAMPLES
  deps-watch .
  deps-watch . --json --security
  deps-watch . --security --transitive --changelogs
  deps-watch . --nexus https://nexus.corp --ca-cert /etc/ssl/corp.pem
  deps-watch . --proxy socks5://user:pass@proxy:1080
  deps-watch mcp-config --target zed
  deps-watch skill
  deps-watch --update
  deps-watch upgrade rust.json --out ./upgrade-skill
";

fn print_help() {
    print_banner();
    println!();
    print!("{HELP}");
}

fn docs_url(target: &str) -> Option<&'static str> {
    match target {
        "zed" => Some("https://zed.dev/docs/ai/mcp"),
        "claude" => Some("https://modelcontextprotocol.io/quickstart/user"),
        "opencode" => Some("https://opencode.ai/docs/mcp-servers"),
        "vscode" => Some("https://code.visualstudio.com/docs/agent-customization/mcp-servers"),
        "codex" => Some("https://developers.openai.com/codex/mcp"),
        "dsh" => Some("https://github.com/deepseek-ai/deepseek-harness"),
        _ => None,
    }
}

/// Escape a path as a TOML basic string body.
fn toml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            _ => out.push(c),
        }
    }
    out
}

fn print_mcp_config(args: &[String]) {
    let known = ["zed", "claude", "opencode", "vscode", "codex", "dsh"];
    let mut target = "zed";
    for (i, a) in args.iter().enumerate() {
        if let Some(v) = a.strip_prefix("--target=") {
            target = v;
            break;
        }
        if a == "--target" {
            match args.get(i + 1) {
                Some(v) => target = v.as_str(),
                None => {
                    eprintln!("hint: --target expects one of {known:?}; using zed");
                }
            }
            break;
        }
    }
    if !known.contains(&target) {
        eprintln!("hint: unknown --target `{target}`; using zed (known: {known:?})");
        target = "zed";
    }
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "deps-watch".to_string());
    let cfg = match target {
        "claude" => serde_json::json!({
            "mcpServers": {
                "deps-watch": { "command": exe, "args": ["mcp"] }
            }
        }),
        "opencode" => serde_json::json!({
            "$schema": "https://opencode.ai/config.json",
            "mcp": {
                "servers": {
                    "deps-watch": { "type": "local", "command": [exe, "mcp"] }
                }
            }
        }),
        "vscode" => serde_json::json!({
            "servers": {
                "deps-watch": { "type": "stdio", "command": exe, "args": ["mcp"] }
            }
        }),
        "codex" => {
            // Codex reads TOML: ~/.codex/config.toml (global) or .codex/config.toml (project).
            println!(
                "[mcp_servers.deps-watch]\ncommand = \"{}\"\nargs = [\"mcp\"]",
                toml_escape(&exe)
            );
            eprintln!(
                "hint: merge into ~/.codex/config.toml, or run: codex mcp add deps-watch -- {} mcp",
                exe
            );
            if let Some(u) = docs_url(target) {
                eprintln!("hint: config docs for {target}: {u}");
            }
            return;
        }
        "dsh" => {
            // DSH config is a Cordis patch, not JSON.
            let yaml = format!(
                "- insert:\n    - id: deps-watch-mcp\n      name: '@deepseek-ai/dsh-mcp-client'\n      config:\n        serverName: deps-watch\n        transport: stdio\n        command: '{}'\n        args: ['mcp']\n        failOnStartupError: true\n",
                exe.replace('\'', "''")
            );
            println!("{yaml}");
            if let Some(u) = docs_url(target) {
                eprintln!(
                    "hint: dsh takes a Cordis patch (`dsh web --patch FILE` or merge into $DSH_HOME/cordis.patch.yml); docs: {u}"
                );
            }
            return;
        }
        // zed (default) and any unknown target already normalized to it
        _ => serde_json::json!({
            "context_servers": {
                "deps-watch": { "command": exe, "args": ["mcp"] }
            }
        }),
    };
    println!("{}", serde_json::to_string_pretty(&cfg).unwrap_or_default());
    if let Some(u) = docs_url(target) {
        eprintln!("hint: config docs for {target}: {u}");
    }
}

/// Consume the next argument as a value unless it looks like another flag.
fn next_value<'a>(args: &'a [String], i: &mut usize) -> Option<&'a str> {
    match args.get(*i + 1) {
        Some(v) if !v.starts_with('-') => {
            *i += 1;
            Some(v.as_str())
        }
        _ => None,
    }
}

/// `deps-watch upgrade <spec.json> [--out DIR] [--json]` or
/// `deps-watch upgrade rust [--from V] [--to V|latest] [--out DIR] [--json]`.
/// Returns the process exit code: 0 ok, 1 render failure, 2 bad usage.
fn run_upgrade(args: &[String]) -> i32 {
    if args.first().map(String::as_str) == Some("rust") {
        return run_upgrade_rust(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("python") {
        return run_upgrade_python(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("node") {
        return run_upgrade_node(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("go") {
        return run_upgrade_go(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("jdk") {
        return run_upgrade_jdk(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("dotnet") {
        return run_upgrade_dotnet(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("php") {
        return run_upgrade_php(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("ruby") {
        return run_upgrade_ruby(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("check") {
        return run_upgrade_check(&args[1..]);
    }
    let mut spec_path: Option<String> = None;
    let mut out_dir: Option<String> = None;
    let mut json = false;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--json" => json = true,
            "--out" => match args.get(i + 1) {
                Some(value) => {
                    out_dir = Some(value.clone());
                    i += 1;
                }
                None => {
                    eprintln!("error: --out needs a directory");
                    return 2;
                }
            },
            _ if arg.starts_with("--out=") => {
                out_dir = Some(arg["--out=".len()..].to_string());
            }
            _ if arg.starts_with('-') && arg != "-" => {
                eprintln!("error: unknown option for `upgrade`: {arg}");
                return 2;
            }
            _ => {
                if spec_path.is_some() {
                    eprintln!("error: `upgrade` takes exactly one spec file");
                    return 2;
                }
                spec_path = Some(args[i].clone());
            }
        }
        i += 1;
    }

    let Some(spec_path) = spec_path else {
        eprintln!("error: `upgrade` needs a spec file\n");
        eprintln!("usage: deps-watch upgrade <spec.json> [--out DIR] [--json]");
        eprintln!(
            "       deps-watch upgrade rust|python|node|go|jdk|dotnet|php|ruby [adapter flags]"
        );
        eprintln!("       deps-watch upgrade check [--dir DIR] [--local] [--offline] [--json]");
        eprintln!("       deps-watch --help    full option list");
        return 2;
    };

    let spec = match deps_watch::upgrade::load(std::path::Path::new(&spec_path)) {
        Ok(spec) => spec,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    render_and_report(&spec, out_dir, json)
}

/// Render a built spec and print the usual summary or manifest.
fn render_and_report(spec: &deps_watch::upgrade::Spec, out_dir: Option<String>, json: bool) -> i32 {
    let out = out_dir.unwrap_or_else(|| deps_watch::upgrade::DEFAULT_DIR.to_string());
    let manifest = match deps_watch::upgrade::write(spec, std::path::Path::new(&out)) {
        Ok(manifest) => manifest,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };

    if json {
        match serde_json::to_string_pretty(&manifest) {
            Ok(text) => println!("{text}"),
            Err(e) => {
                eprintln!("error: manifest: {e}");
                return 1;
            }
        }
    } else {
        println!(
            "upgrade package: {} {} → {} ({} release(s), {} document(s))",
            spec.name,
            spec.from,
            spec.to,
            spec.releases.len(),
            manifest.documents.len()
        );
        println!("wrote to {}", std::path::Path::new(&out).display());
    }
    0
}

struct AdapterCli {
    from: Option<String>,
    /// Project root whose own pin supplies `--from` when it is absent.
    project: Option<std::path::PathBuf>,
    to: Option<String>,
    cargo_toml: Option<std::path::PathBuf>,
    cache_dir: Option<std::path::PathBuf>,
    offline: bool,
    refresh: bool,
    quiet: bool,
    out: Option<String>,
    spec_out: Option<String>,
    json: bool,
}

fn take_value(
    args: &[String],
    i: &mut usize,
    inline: Option<&str>,
    flag: &str,
) -> Result<String, String> {
    if let Some(value) = inline {
        return Ok(value.to_string());
    }
    match args.get(*i + 1) {
        Some(value) => {
            *i += 1;
            Ok(value.clone())
        }
        None => Err(format!("{flag} needs a value")),
    }
}

fn parse_adapter_cli(args: &[String]) -> Result<AdapterCli, String> {
    let mut cli = AdapterCli {
        from: None,
        project: None,
        to: None,
        cargo_toml: None,
        cache_dir: None,
        offline: false,
        refresh: false,
        quiet: false,
        out: None,
        spec_out: None,
        json: false,
    };
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag, Some(value)),
            _ => (arg, None),
        };
        match flag {
            "--from" => cli.from = Some(take_value(args, &mut i, inline, flag)?),
            "--project" => {
                cli.project = Some(std::path::PathBuf::from(take_value(
                    args, &mut i, inline, flag,
                )?));
            }
            "--to" => cli.to = Some(take_value(args, &mut i, inline, flag)?),
            "--cargo-toml" => {
                cli.cargo_toml = Some(std::path::PathBuf::from(take_value(
                    args, &mut i, inline, flag,
                )?));
            }
            "--cache-dir" => {
                cli.cache_dir = Some(std::path::PathBuf::from(take_value(
                    args, &mut i, inline, flag,
                )?));
            }
            "--out" => cli.out = Some(take_value(args, &mut i, inline, flag)?),
            "--spec-out" => cli.spec_out = Some(take_value(args, &mut i, inline, flag)?),
            "--offline" => cli.offline = true,
            "--refresh" => cli.refresh = true,
            "--quiet" | "-q" => cli.quiet = true,
            "--json" => cli.json = true,
            other => return Err(format!("unknown option for `upgrade rust`: {other}")),
        }
        i += 1;
    }
    Ok(cli)
}

/// The adapter's starting version: an explicit `--from`, else the version the
/// project pins, so `upgrade <eco> --project DIR` covers pin → latest.
fn adapter_from(cli: &AdapterCli, ecosystem: &str) -> Result<Option<String>, String> {
    if let Some(from) = &cli.from {
        if cli.project.is_some() && !cli.quiet {
            eprintln!("note: --project ignored because --from is set");
        }
        return Ok(Some(from.clone()));
    }
    let Some(project) = &cli.project else {
        return Ok(None);
    };
    let Some(detected) = deps_watch::pin::detect(project, ecosystem) else {
        return Err(format!(
            "no {ecosystem} version pin found in {}; pass --from explicitly",
            project.display()
        ));
    };
    if !cli.quiet {
        eprintln!(
            "note: using {ecosystem} {} from {}",
            detected.version, detected.manifest
        );
    }
    Ok(Some(detected.version))
}

/// Persist a `--record` recording before the process exits.
fn flush_recording() {
    if deps_watch::replay::recording()
        && let Err(e) = deps_watch::replay::flush()
    {
        eprintln!("error: cannot write recording: {e}");
    }
}

fn run_cache(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("export") => run_cache_export(&args[1..]),
        Some("import") => run_cache_import(&args[1..]),
        Some("--help" | "-h") | None => {
            print_cache_help();
            0
        }
        Some(other) => {
            eprintln!("error: unknown cache action `{other}` (export|import)");
            print_cache_help();
            2
        }
    }
}

fn print_cache_help() {
    print!(
        "\
CACHE SNAPSHOTS
  deps-watch cache export [--cache-dir DIR] [--out FILE]
      Write the registry, changelog, HTTP and upgrade-note caches to one JSON
      bundle. Without --out the bundle goes to stdout. DIR defaults to the OS
      cache directory.
  deps-watch cache import FILE [--cache-dir DIR]
      Merge a bundle into the cache directory. `-` reads the bundle from stdin.
      Entries already on disk with an equal or newer timestamp are kept, so an
      import never rolls a fresher entry back.

      Round trip: export on a networked machine, ship the file, then import it
      and run `scan --offline` on an air-gapped host or in CI.
"
    );
}

fn print_config_help() {
    print!(
        "\
CONFIG EXPLAIN
  deps-watch config explain [--config FILE] [--project DIR] [--json]
      Show the settings a scan would use and where each came from: `env`
      (a DEPS_WATCH_* or proxy variable), `config` (.deps-watch.toml), or
      `default`. Scan CLI flags always win over these layers; this subcommand
      has no scan flags, so run `scan --config FILE ...` to see a flag applied.

      --config FILE   read this file instead of discovering one
      --project DIR   look for DIR/.deps-watch.toml (default: current dir)
      --json          machine-readable {{config_file, settings[]}} output
"
    );
}

fn run_config(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        None | Some("help" | "--help" | "-h") => {
            print_config_help();
            0
        }
        Some("explain") => run_config_explain(&args[1..]),
        Some(other) => {
            eprintln!("error: unknown config action {other:?}");
            eprintln!("hint: try `deps-watch config explain`");
            print_config_help();
            2
        }
    }
}

fn run_config_explain(args: &[String]) -> i32 {
    let mut explicit_config: Option<String> = None;
    let mut project: Option<String> = None;
    let mut json = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--config" => match args.get(i + 1) {
                Some(value) => {
                    explicit_config = Some(value.clone());
                    i += 1;
                }
                None => {
                    eprintln!("error: --config needs a file");
                    return 2;
                }
            },
            "--project" => match args.get(i + 1) {
                Some(value) => {
                    project = Some(value.clone());
                    i += 1;
                }
                None => {
                    eprintln!("error: --project needs a directory");
                    return 2;
                }
            },
            "--json" => json = true,
            other if other.starts_with('-') => {
                eprintln!("error: unknown config explain option {other:?}");
                return 2;
            }
            other => {
                if project.is_some() {
                    eprintln!("error: unexpected argument {other:?}");
                    return 2;
                }
                project = Some(other.to_string());
            }
        }
        i += 1;
    }

    let project_dir = project
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let must_exist = explicit_config.is_some();
    let config_path = match explicit_config {
        Some(path) => Some(std::path::PathBuf::from(path)),
        None => deps_watch::config::discover(&project_dir),
    };

    let mut shown_path = config_path.clone();
    let cfg = match &config_path {
        Some(path) => match deps_watch::config::Config::load(path) {
            Ok(cfg) => cfg,
            Err(e) => {
                if must_exist {
                    eprintln!("error: {e}");
                    return 2;
                }
                eprintln!("hint: config ignored ({e})");
                shown_path = None;
                deps_watch::config::Config::default()
            }
        },
        None => deps_watch::config::Config::default(),
    };

    let rows = deps_watch::config_explain::rows(&cfg);
    if json {
        println!(
            "{}",
            deps_watch::config_explain::render_json(&rows, shown_path.as_deref())
        );
    } else {
        print!(
            "{}",
            deps_watch::config_explain::render_text(&rows, shown_path.as_deref())
        );
    }
    0
}

fn print_plan_help() {
    print!(
        "\
PLAN
  deps-watch plan REPORT.json [--json]
      Read a scan report (from `scan --json`, or `-` for stdin) and print the
      recommended order of updates: security first by risk, then safe
      patch/minor, then breaking major updates. Transitive and unused
      dependencies rank below direct, used ones.

      deps-watch scan . --security --usage --json | deps-watch plan -
"
    );
}

fn run_pr_check(args: &[String]) -> i32 {
    if matches!(
        args.first().map(String::as_str),
        Some("help" | "--help" | "-h")
    ) {
        print_pr_check_help();
        return 0;
    }
    let mut json = false;
    let mut offline = false;
    let mut target: Option<String> = None;
    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            "--offline" => offline = true,
            "--schema" => {
                print!("{}", include_str!("prcheck.schema.json"));
                return 0;
            }
            other if other.starts_with('-') => {
                eprintln!("error: unknown pr-check option {other:?}");
                print_pr_check_help();
                return 2;
            }
            other => {
                if target.is_some() {
                    eprintln!("error: unexpected argument {other:?}");
                    return 2;
                }
                target = Some(other.to_string());
            }
        }
    }
    let Some(target) = target else {
        eprintln!("error: pr-check needs a path or owner/repo");
        print_pr_check_help();
        return 2;
    };
    if !std::path::Path::new(&target).exists() && !deps_watch::prcheck::looks_like_repo(&target) {
        eprintln!("error: {target:?} is neither an existing path nor owner/repo");
        return 2;
    }

    let report = deps_watch::prcheck::check(&target, offline);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&deps_watch::prcheck::to_json(&report))
                .unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        print!("{}", deps_watch::prcheck::to_text(&report));
    }
    0
}

fn print_pr_check_help() {
    eprintln!(
        "\
usage: deps-watch pr-check <path|owner/repo> [--json] [--offline]
\n\
Read the project policy and say whether a pull request would be welcome.\n\
Read-only: no writes, no registry requests.\n\
\n\
  --json     machine-readable verdict (schema: pr-check --schema)\n\
  --offline  skip the GitHub lookup for owner/repo and report unknown\n\n\
verdicts: open, gated, unknown"
    );
}

fn run_plan(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("error: plan needs a report file (or -)");
        print_plan_help();
        return 2;
    }
    if matches!(args[0].as_str(), "help" | "--help" | "-h") {
        print_plan_help();
        return 0;
    }

    let mut input: Option<String> = None;
    let mut json = false;
    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            other if other.starts_with('-') && other != "-" => {
                eprintln!("error: unknown plan option {other:?}");
                return 2;
            }
            other => {
                if input.is_some() {
                    eprintln!("error: unexpected argument {other:?}");
                    return 2;
                }
                input = Some(other.to_string());
            }
        }
    }
    let input = match input {
        Some(input) => input,
        None => {
            eprintln!("error: plan needs a report file (or -)");
            print_plan_help();
            return 2;
        }
    };

    let text = if input == "-" {
        let mut buffer = String::new();
        if let Err(e) = std::io::Read::read_to_string(&mut std::io::stdin(), &mut buffer) {
            eprintln!("error: cannot read stdin: {e}");
            return 2;
        }
        buffer
    } else {
        match std::fs::read_to_string(&input) {
            Ok(text) => text,
            Err(e) => {
                eprintln!("error: {input}: {e}");
                return 2;
            }
        }
    };

    let value: serde_json::Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(e) => {
            eprintln!("error: not a scan report: {e}");
            return 2;
        }
    };
    let report = match deps_watch::scan::report_from_json(&value) {
        Some(report) => report,
        None => {
            eprintln!("error: not a deps-watch scan report (missing fields)");
            return 2;
        }
    };

    let steps = deps_watch::plan::plan(&report);
    if json {
        println!("{}", deps_watch::plan::render_json(&report.project, &steps));
    } else {
        print!("{}", deps_watch::plan::render_text(&report.project, &steps));
    }
    0
}

fn print_watch_help() {
    print!(
        "\
WATCH
  deps-watch watch <project> [options]
      Scan on an interval and emit one JSON event per iteration: a `snapshot`
      on the first run, then `delta` (new/fixed advisories, added/removed
      outdated dependencies) against the previous run.

      --interval SECS   seconds between scans (default 300)
      --once            run a single iteration and exit
      --max-runs N      stop after N iterations
      --jsonl FILE      append events to FILE (default: stdout)
      --webhook URL     POST each event as JSON to an https:// endpoint
      --quiet           no per-iteration summary on stderr
      --security        check advisories (OSV/RustSec)
      --changelogs      fetch changelogs
      --transitive      also check the whole lockfile graph
      --usage           mark dependencies with no source references
      --audit           consolidated audit (advisories, yanked, licenses)
      --timeout SECS    per-request network timeout
"
    );
}

fn run_watch(args: &[String]) -> i32 {
    if args
        .iter()
        .any(|a| matches!(a.as_str(), "help" | "--help" | "-h"))
    {
        print_watch_help();
        return 0;
    }

    let mut project: Option<String> = None;
    let mut interval: u64 = 300;
    let mut max_runs: Option<usize> = None;
    let mut jsonl: Option<std::path::PathBuf> = None;
    let mut webhook: Option<String> = None;
    let mut quiet = false;
    let mut opts = deps_watch::scan::Options::default();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--once" => max_runs = Some(1),
            "--quiet" => quiet = true,
            "--security" => opts.security = true,
            "--changelogs" => opts.changelogs = true,
            "--transitive" => opts.transitive = true,
            "--usage" => opts.usage = true,
            "--audit" => opts.audit = true,
            "--production-only" | "--exclude-dev" => opts.production_only = true,
            "--respect-dependabot" => opts.respect_dependabot = true,
            "--interval" => match next_value(args, &mut i) {
                Some(v) => match v.parse::<u64>() {
                    Ok(n) if n > 0 => interval = n,
                    _ => {
                        eprintln!("error: --interval needs a positive number of seconds");
                        return 2;
                    }
                },
                None => {
                    eprintln!("error: --interval needs a value");
                    return 2;
                }
            },
            "--max-runs" => match next_value(args, &mut i) {
                Some(v) => match v.parse::<usize>() {
                    Ok(n) if n > 0 => max_runs = Some(n),
                    _ => {
                        eprintln!("error: --max-runs needs a positive number");
                        return 2;
                    }
                },
                None => {
                    eprintln!("error: --max-runs needs a value");
                    return 2;
                }
            },
            "--timeout" => match next_value(args, &mut i) {
                Some(v) => match v.parse::<u64>() {
                    Ok(n) => opts.timeout_secs = Some(n),
                    Err(_) => {
                        eprintln!("error: --timeout needs a number of seconds");
                        return 2;
                    }
                },
                None => {
                    eprintln!("error: --timeout needs a value");
                    return 2;
                }
            },
            "--jsonl" => match next_value(args, &mut i) {
                Some(v) => jsonl = Some(std::path::PathBuf::from(v)),
                None => {
                    eprintln!("error: --jsonl needs a file path");
                    return 2;
                }
            },
            "--webhook" => match next_value(args, &mut i) {
                Some(v) => webhook = Some(v.to_string()),
                None => {
                    eprintln!("error: --webhook needs a URL");
                    return 2;
                }
            },
            other if other.starts_with('-') => {
                eprintln!("error: unknown watch option {other:?}");
                return 2;
            }
            other => {
                if project.is_some() {
                    eprintln!("error: unexpected argument {other:?}");
                    return 2;
                }
                project = Some(other.to_string());
            }
        }
        i += 1;
    }

    let project = match project {
        Some(project) => project,
        None => {
            eprintln!("error: watch needs a project path");
            print_watch_help();
            return 2;
        }
    };

    opts.quiet = quiet;
    let watch = deps_watch::watch::Watch {
        project: std::path::PathBuf::from(project),
        interval: std::time::Duration::from_secs(interval),
        max_runs,
        jsonl,
        webhook,
        quiet,
    };
    deps_watch::watch::run(&watch, &opts)
}

fn cache_dir_arg(value: Option<&String>, action: &str) -> Result<std::path::PathBuf, String> {
    let dir = match value {
        Some(v) => std::path::PathBuf::from(v),
        None => deps_watch::cache::default_dir().ok_or_else(|| {
            format!("no default cache directory; pass --cache-dir for `cache {action}`")
        })?,
    };
    Ok(dir)
}

fn run_cache_export(args: &[String]) -> i32 {
    let mut cache_dir: Option<String> = None;
    let mut out: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--cache-dir" => match args.get(i + 1) {
                Some(value) => {
                    cache_dir = Some(value.clone());
                    i += 1;
                }
                None => {
                    eprintln!("error: --cache-dir needs a directory");
                    return 2;
                }
            },
            "--out" => match args.get(i + 1) {
                Some(value) => {
                    out = Some(value.clone());
                    i += 1;
                }
                None => {
                    eprintln!("error: --out needs a file");
                    return 2;
                }
            },
            other => {
                eprintln!("error: unknown option for `cache export`: {other}");
                return 2;
            }
        }
        i += 1;
    }
    let dir = match cache_dir_arg(cache_dir.as_ref(), "export") {
        Ok(dir) => dir,
        Err(e) => {
            eprintln!("error: {e}");
            return 2;
        }
    };
    match deps_watch::cache_bundle::export_to_string(&dir) {
        Ok((summary, text)) => match out.as_deref() {
            Some(path) => {
                if let Err(e) =
                    deps_watch::cache_bundle::write_snapshot(std::path::Path::new(path), &text)
                {
                    eprintln!("error: {e}");
                    return 2;
                }
                eprintln!("exported {} -> {path}", summary.describe());
                0
            }
            None => {
                print!("{text}");
                eprintln!("exported {}", summary.describe());
                0
            }
        },
        Err(e) => {
            eprintln!("error: {e}");
            2
        }
    }
}

fn run_cache_import(args: &[String]) -> i32 {
    let mut cache_dir: Option<String> = None;
    let mut source: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--cache-dir" => match args.get(i + 1) {
                Some(value) => {
                    cache_dir = Some(value.clone());
                    i += 1;
                }
                None => {
                    eprintln!("error: --cache-dir needs a directory");
                    return 2;
                }
            },
            other if other.starts_with('-') && other != "-" => {
                eprintln!("error: unknown option for `cache import`: {other}");
                return 2;
            }
            other => {
                if source.is_some() {
                    eprintln!("error: `cache import` takes one bundle file");
                    return 2;
                }
                source = Some(other.to_string());
            }
        }
        i += 1;
    }
    let Some(source) = source else {
        eprintln!("error: `cache import` needs a bundle file (or `-` for stdin)");
        eprintln!("usage: deps-watch cache import FILE [--cache-dir DIR]");
        return 2;
    };
    let text = if source == "-" {
        let mut text = String::new();
        use std::io::Read;
        if let Err(e) = std::io::stdin().read_to_string(&mut text) {
            eprintln!("error: cannot read stdin: {e}");
            return 2;
        }
        text
    } else {
        match std::fs::read_to_string(&source) {
            Ok(text) => text,
            Err(e) => {
                eprintln!("error: {source}: {e}");
                return 2;
            }
        }
    };
    let dir = match cache_dir_arg(cache_dir.as_ref(), "import") {
        Ok(dir) => dir,
        Err(e) => {
            eprintln!("error: {e}");
            return 2;
        }
    };
    match deps_watch::cache_bundle::import_text(&text, &dir) {
        Ok(summary) => {
            eprintln!("imported {} into {}", summary.describe(), dir.display());
            0
        }
        Err(e) => {
            eprintln!("error: {e}");
            2
        }
    }
}

fn run_upgrade_node(args: &[String]) -> i32 {
    let cli = match parse_adapter_cli(args) {
        Ok(cli) => cli,
        Err(e) => {
            eprintln!("error: {}", e.replace("`upgrade rust`", "`upgrade node`"));
            return 2;
        }
    };
    if cli.cargo_toml.is_some() {
        eprintln!("error: --cargo-toml is not supported for Node; pass --project DIR or --from 20");
        return 2;
    }
    let from = match adapter_from(&cli, "node") {
        Ok(from) => from,
        Err(e) => {
            eprintln!("error: {e}");
            return 2;
        }
    };
    let opts = deps_watch::upgrade_node::Options {
        from,
        to: cli.to,
        cache_dir: cli.cache_dir,
        offline: cli.offline,
        refresh: cli.refresh,
        quiet: cli.quiet,
    };
    let spec = match deps_watch::upgrade_node::build(&opts) {
        Ok(spec) => spec,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    if let Err(code) = write_spec_out(&spec, cli.spec_out.as_deref()) {
        return code;
    }
    render_and_report(&spec, cli.out, cli.json)
}

fn run_upgrade_go(args: &[String]) -> i32 {
    let cli = match parse_adapter_cli(args) {
        Ok(cli) => cli,
        Err(e) => {
            eprintln!("error: {}", e.replace("`upgrade rust`", "`upgrade go`"));
            return 2;
        }
    };
    if cli.cargo_toml.is_some() {
        eprintln!("error: --cargo-toml is not supported for Go; pass --project DIR or --from 1.22");
        return 2;
    }
    let from = match adapter_from(&cli, "go") {
        Ok(from) => from,
        Err(e) => {
            eprintln!("error: {e}");
            return 2;
        }
    };
    let opts = deps_watch::upgrade_go::Options {
        from,
        to: cli.to,
        cache_dir: cli.cache_dir,
        offline: cli.offline,
        refresh: cli.refresh,
        quiet: cli.quiet,
    };
    let spec = match deps_watch::upgrade_go::build(&opts) {
        Ok(spec) => spec,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    if let Err(code) = write_spec_out(&spec, cli.spec_out.as_deref()) {
        return code;
    }
    render_and_report(&spec, cli.out, cli.json)
}

fn run_upgrade_jdk(args: &[String]) -> i32 {
    let cli = match parse_adapter_cli(args) {
        Ok(cli) => cli,
        Err(e) => {
            eprintln!("error: {}", e.replace("`upgrade rust`", "`upgrade jdk`"));
            return 2;
        }
    };
    if cli.cargo_toml.is_some() {
        eprintln!(
            "error: --cargo-toml is not supported for the JDK; pass --project DIR or --from 21"
        );
        return 2;
    }
    let from = match adapter_from(&cli, "java") {
        Ok(from) => from,
        Err(e) => {
            eprintln!("error: {e}");
            return 2;
        }
    };
    let opts = deps_watch::upgrade_jdk::Options {
        from,
        to: cli.to,
        cache_dir: cli.cache_dir,
        offline: cli.offline,
        refresh: cli.refresh,
        quiet: cli.quiet,
    };
    let spec = match deps_watch::upgrade_jdk::build(&opts) {
        Ok(spec) => spec,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    if let Err(code) = write_spec_out(&spec, cli.spec_out.as_deref()) {
        return code;
    }
    render_and_report(&spec, cli.out, cli.json)
}

fn run_upgrade_dotnet(args: &[String]) -> i32 {
    let cli = match parse_adapter_cli(args) {
        Ok(cli) => cli,
        Err(e) => {
            eprintln!("error: {}", e.replace("`upgrade rust`", "`upgrade dotnet`"));
            return 2;
        }
    };
    if cli.cargo_toml.is_some() {
        eprintln!(
            "error: --cargo-toml is not supported for .NET; pass --project DIR or --from 8.0"
        );
        return 2;
    }
    let from = match adapter_from(&cli, "dotnet") {
        Ok(from) => from,
        Err(e) => {
            eprintln!("error: {e}");
            return 2;
        }
    };
    let opts = deps_watch::upgrade_dotnet::Options {
        from,
        to: cli.to,
        cache_dir: cli.cache_dir,
        offline: cli.offline,
        refresh: cli.refresh,
        quiet: cli.quiet,
    };
    let spec = match deps_watch::upgrade_dotnet::build(&opts) {
        Ok(spec) => spec,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    if let Err(code) = write_spec_out(&spec, cli.spec_out.as_deref()) {
        return code;
    }
    render_and_report(&spec, cli.out, cli.json)
}

fn run_upgrade_php(args: &[String]) -> i32 {
    let cli = match parse_adapter_cli(args) {
        Ok(cli) => cli,
        Err(e) => {
            eprintln!("error: {}", e.replace("`upgrade rust`", "`upgrade php`"));
            return 2;
        }
    };
    if cli.cargo_toml.is_some() {
        eprintln!("error: --cargo-toml is not supported for PHP; pass --project DIR or --from 8.1");
        return 2;
    }
    let from = match adapter_from(&cli, "php") {
        Ok(from) => from,
        Err(e) => {
            eprintln!("error: {e}");
            return 2;
        }
    };
    let opts = deps_watch::upgrade_php::Options {
        from,
        to: cli.to,
        cache_dir: cli.cache_dir,
        offline: cli.offline,
        refresh: cli.refresh,
        quiet: cli.quiet,
    };
    let spec = match deps_watch::upgrade_php::build(&opts) {
        Ok(spec) => spec,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    if let Err(code) = write_spec_out(&spec, cli.spec_out.as_deref()) {
        return code;
    }
    render_and_report(&spec, cli.out, cli.json)
}

fn run_upgrade_ruby(args: &[String]) -> i32 {
    let cli = match parse_adapter_cli(args) {
        Ok(cli) => cli,
        Err(e) => {
            eprintln!("error: {}", e.replace("`upgrade rust`", "`upgrade ruby`"));
            return 2;
        }
    };
    if cli.cargo_toml.is_some() {
        eprintln!(
            "error: --cargo-toml is not supported for Ruby; pass --project DIR or --from 3.3"
        );
        return 2;
    }
    let from = match adapter_from(&cli, "ruby") {
        Ok(from) => from,
        Err(e) => {
            eprintln!("error: {e}");
            return 2;
        }
    };
    let opts = deps_watch::upgrade_ruby::Options {
        from,
        to: cli.to,
        cache_dir: cli.cache_dir,
        offline: cli.offline,
        refresh: cli.refresh,
        quiet: cli.quiet,
    };
    let spec = match deps_watch::upgrade_ruby::build(&opts) {
        Ok(spec) => spec,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    if let Err(code) = write_spec_out(&spec, cli.spec_out.as_deref()) {
        return code;
    }
    render_and_report(&spec, cli.out, cli.json)
}

fn run_upgrade_python(args: &[String]) -> i32 {
    let cli = match parse_adapter_cli(args) {
        Ok(cli) => cli,
        Err(e) => {
            eprintln!("error: {}", e.replace("`upgrade rust`", "`upgrade python`"));
            return 2;
        }
    };
    if cli.cargo_toml.is_some() {
        eprintln!(
            "error: --cargo-toml is not supported for Python; pass --project DIR or --from 3.12"
        );
        return 2;
    }
    let from = match adapter_from(&cli, "python") {
        Ok(from) => from,
        Err(e) => {
            eprintln!("error: {e}");
            return 2;
        }
    };
    let opts = deps_watch::upgrade_python::Options {
        from,
        to: cli.to,
        cache_dir: cli.cache_dir,
        offline: cli.offline,
        refresh: cli.refresh,
        quiet: cli.quiet,
    };
    let spec = match deps_watch::upgrade_python::build(&opts) {
        Ok(spec) => spec,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    if let Err(code) = write_spec_out(&spec, cli.spec_out.as_deref()) {
        return code;
    }
    render_and_report(&spec, cli.out, cli.json)
}

/// Write the intermediate neutral spec when `--spec-out` was given.
fn write_spec_out(spec: &deps_watch::upgrade::Spec, path: Option<&str>) -> Result<(), i32> {
    let Some(path) = path else {
        return Ok(());
    };
    let target = std::path::Path::new(path);
    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        eprintln!("error: {}: {e}", parent.display());
        return Err(1);
    }
    match serde_json::to_string_pretty(spec) {
        Ok(text) => match std::fs::write(target, format!("{text}\n")) {
            Ok(()) => Ok(()),
            Err(e) => {
                eprintln!("error: {path}: {e}");
                Err(1)
            }
        },
        Err(e) => {
            eprintln!("error: spec: {e}");
            Err(1)
        }
    }
}

fn run_upgrade_rust(args: &[String]) -> i32 {
    let cli = match parse_adapter_cli(args) {
        Ok(cli) => cli,
        Err(e) => {
            eprintln!("error: {e}");
            return 2;
        }
    };
    if cli.project.is_some() && cli.cargo_toml.is_some() {
        eprintln!("error: pass either --project or --cargo-toml, not both");
        return 2;
    }
    let from = match adapter_from(&cli, "rust") {
        Ok(from) => from,
        Err(e) => {
            eprintln!("error: {e}");
            return 2;
        }
    };
    let opts = deps_watch::upgrade_rust::Options {
        from,
        to: cli.to,
        cargo_toml: cli.cargo_toml,
        cache_dir: cli.cache_dir,
        offline: cli.offline,
        refresh: cli.refresh,
        quiet: cli.quiet,
    };
    let spec = match deps_watch::upgrade_rust::build(&opts) {
        Ok(spec) => spec,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    if let Err(code) = write_spec_out(&spec, cli.spec_out.as_deref()) {
        return code;
    }
    render_and_report(&spec, cli.out, cli.json)
}

struct CheckCli {
    dir: Option<String>,
    opts: deps_watch::upgrade_rust::Options,
    json: bool,
    markdown: bool,
    local: bool,
}

fn parse_check_cli(args: &[String]) -> Result<CheckCli, String> {
    let mut cli = CheckCli {
        dir: None,
        opts: deps_watch::upgrade_rust::Options::default(),
        json: false,
        markdown: false,
        local: false,
    };
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag, Some(value)),
            _ => (arg, None),
        };
        match flag {
            "--dir" => cli.dir = Some(take_value(args, &mut i, inline, flag)?),
            "--cache-dir" => {
                cli.opts.cache_dir = Some(std::path::PathBuf::from(take_value(
                    args, &mut i, inline, flag,
                )?));
            }
            "--offline" => cli.opts.offline = true,
            "--refresh" => cli.opts.refresh = true,
            "--quiet" | "-q" => cli.opts.quiet = true,
            "--local" => cli.local = true,
            "--json" => cli.json = true,
            "--format" => {
                let value = take_value(args, &mut i, inline, flag)?;
                match value.as_str() {
                    "json" => cli.json = true,
                    "markdown" | "md" => cli.markdown = true,
                    "text" => {}
                    other => return Err(format!("unknown --format for `upgrade check`: {other}")),
                }
            }
            other => return Err(format!("unknown option for `upgrade check`: {other}")),
        }
        i += 1;
    }
    Ok(cli)
}

/// One-line-per-check Markdown block, for a CI step summary or PR comment.
fn check_markdown(report: &deps_watch::upgrade::CheckReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "### upgrade package: {} {} → {} (`{}`)\n\n",
        deps_watch::export::md_cell(&report.package.name),
        deps_watch::export::md_cell(&report.range.from),
        deps_watch::export::md_cell(&report.range.to),
        deps_watch::export::md_cell(&report.package.ecosystem)
    ));
    out.push_str("| Check | Result |\n|---|---|\n");
    out.push_str(&format!(
        "| documents | {} checked, {} mismatched, {} missing |\n",
        report.documents.checked,
        report.documents.mismatched.len(),
        report.documents.missing.len()
    ));
    out.push_str(&format!(
        "| covered | {} |\n",
        deps_watch::export::md_cell(&report.known)
    ));
    match &report.current {
        Some(current) => out.push_str(&format!(
            "| current stable | {} |\n",
            deps_watch::export::md_cell(current)
        )),
        None => out.push_str("| current stable | not checked |\n"),
    }
    out.push_str(&format!(
        "| drift | {} |\n",
        if report.drift {
            "yes — rebuild the package"
        } else {
            "no"
        }
    ));
    if !report.documents.mismatched.is_empty() {
        out.push_str(&format!(
            "\nmismatched: {}\n",
            deps_watch::export::md_cell(&report.documents.mismatched.join(", "))
        ));
    }
    if !report.documents.missing.is_empty() {
        out.push_str(&format!(
            "\nmissing: {}\n",
            deps_watch::export::md_cell(&report.documents.missing.join(", "))
        ));
    }
    out
}

fn run_upgrade_check(args: &[String]) -> i32 {
    let cli = match parse_check_cli(args) {
        Ok(cli) => cli,
        Err(e) => {
            eprintln!("error: {e}");
            return 2;
        }
    };
    let dir = cli
        .dir
        .unwrap_or_else(|| deps_watch::upgrade::DEFAULT_DIR.to_string());

    // The drift source depends on the package's ecosystem, so read the manifest
    // first and let `check` re-read it (it is small and already local).
    let manifest = match deps_watch::upgrade::read_manifest(std::path::Path::new(&dir)) {
        Ok(manifest) => manifest,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    let current = if cli.local {
        None
    } else {
        match deps_watch::upgrade::current_stable(
            &manifest.package.ecosystem,
            cli.opts.cache_dir.as_deref(),
            cli.opts.offline,
            cli.opts.refresh,
            cli.opts.quiet,
        ) {
            Ok(Some(stable)) => Some(stable),
            Ok(None) => {
                if !cli.opts.quiet {
                    eprintln!(
                        "note: drift is not checked for ecosystem `{}`",
                        manifest.package.ecosystem
                    );
                }
                None
            }
            Err(e) => {
                eprintln!("error: {e}");
                return 1;
            }
        }
    };

    let report = match deps_watch::upgrade::check(std::path::Path::new(&dir), current.as_deref()) {
        Ok(report) => report,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };

    if cli.json {
        match serde_json::to_string_pretty(&report) {
            Ok(text) => println!("{text}"),
            Err(e) => {
                eprintln!("error: report: {e}");
                return 1;
            }
        }
    } else if cli.markdown {
        println!("{}", check_markdown(&report));
    } else {
        println!(
            "upgrade package: {} {} → {} ({})",
            report.package.name, report.range.from, report.range.to, report.package.ecosystem
        );
        println!(
            "documents: {} checked, {} mismatched, {} missing",
            report.documents.checked,
            report.documents.mismatched.len(),
            report.documents.missing.len()
        );
        if let Some(current) = &report.current {
            println!("known: {} · current stable: {current}", report.known);
        } else {
            println!("known: {} · current: not checked (--local)", report.known);
        }
        if !report.documents.mismatched.is_empty() {
            println!("mismatched: {}", report.documents.mismatched.join(", "));
        }
        if !report.documents.missing.is_empty() {
            println!("missing: {}", report.documents.missing.join(", "));
        }
        if report.drift {
            println!(
                "drift: {} is newer than {} — rebuild the package",
                report.current.as_deref().unwrap_or("?"),
                report.known
            );
        }
    }

    if report.is_clean() { 0 } else { 4 }
}

fn read_changed_files(path: &str) -> std::io::Result<Vec<String>> {
    use std::io::Read;
    let text = if path == "-" {
        let mut text = String::new();
        std::io::stdin().read_to_string(&mut text)?;
        text
    } else {
        std::fs::read_to_string(path)?
    };
    Ok(deps_watch::manifest::parse_changed_files(&text))
}

/// True when the command line asks for JSON, either `--json` or `--format json`
/// (space or `=` form). Used by `--update`, which runs before the scan parser.
fn requests_json(zone: &[String]) -> bool {
    zone.iter().enumerate().any(|(i, arg)| {
        arg == "--json"
            || arg == "--format=json"
            || (arg == "--format" && zone.get(i + 1).map(String::as_str) == Some("json"))
    })
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();

    // Fast paths that do not need the scan parser. Global flags are only
    // before a `--` separator; after it every token is positional, so a project
    // directory may literally be named `--help`.
    if args.is_empty() {
        print_help();
        return;
    }
    let zone_end = args.iter().position(|a| a == "--").unwrap_or(args.len());
    let zone = &args[..zone_end];
    if zone.iter().any(|a| a == "--help" || a == "-h") {
        print_help();
        return;
    }
    if zone.iter().any(|a| a == "--version" || a == "-V") {
        print_banner();
        return;
    }
    if zone.iter().any(|a| a == "--update") {
        let json = requests_json(zone);
        let offline = zone.iter().any(|a| a == "--offline");
        std::process::exit(deps_watch::update::run(json, offline));
    }
    if (zone.iter().any(|a| a == "--schema") || args[0] == "schema") && args[0] != "pr-check" {
        print!("{}", include_str!("report.schema.json"));
        return;
    }

    match args[0].as_str() {
        "mcp" => {
            deps_watch::mcp::serve();
            return;
        }
        "mcp-config" => {
            print_mcp_config(&args[1..]);
            return;
        }
        "skill" => {
            deps_watch::skill::print();
            return;
        }
        "cache" => {
            std::process::exit(run_cache(&args[1..]));
        }
        "config" => {
            std::process::exit(run_config(&args[1..]));
        }
        "plan" => {
            std::process::exit(run_plan(&args[1..]));
        }
        "watch" => {
            std::process::exit(run_watch(&args[1..]));
        }
        "upgrade" => {
            std::process::exit(run_upgrade(&args[1..]));
        }
        "pr-check" => {
            std::process::exit(run_pr_check(&args[1..]));
        }
        _ => {}
    }

    if args[0] == "scan" {
        args.remove(0);
    }

    // Expand `--flag=value` for value-taking flags into `--flag value`.
    const VALUE_FLAGS: &[&str] = &[
        "--timeout",
        "--max-time",
        "--cache-ttl",
        "--cache-dir",
        "--proxy",
        "--no-proxy",
        "--resolve",
        "--dns-server",
        "--dns-search",
        "--hosts-file",
        "--cargo-registry",
        "--nexus",
        "--ca-cert",
        "--portfolio",
        "--baseline",
        "--waivers",
        "--sbom-diff",
        "--format",
        "--max-age-days",
        "--sla",
        "--min-cvss",
        "--min-epss",
        "--policy",
        "--config",
        "--host-gap-ms",
        "--state",
        "--state-ttl",
        "--deny-license",
        "--allow-license",
        "--metrics-file",
        "--metrics-push",
        "--metrics-label",
        "--metrics-format",
        "--max-major",
    ];
    let mut expanded: Vec<String> = Vec::with_capacity(args.len());
    for a in &args {
        if let Some((k, v)) = a.split_once('=')
            && VALUE_FLAGS.contains(&k)
            && !v.is_empty()
        {
            expanded.push(k.to_string());
            expanded.push(v.to_string());
            continue;
        }
        expanded.push(a.clone());
    }
    let args = expanded;

    // After `--`, every token is positional (project paths may start with `-`).
    let mut only_positional = false;

    let mut json_mode = false;
    let mut changelogs = false;
    let mut security = false;
    let mut transitive = false;
    let mut usage = false;
    let mut quiet = false;
    let mut timeout_secs = 20u64;
    let mut max_time_secs = 0u64;
    let mut proxy: Option<deps_watch::http::Proxy> = None;
    let mut no_proxy_spec: Option<String> = None;
    let mut proxy_all = false;
    let mut resolve_specs: Vec<(String, u16, std::net::IpAddr)> = Vec::new();
    let mut dns_server_specs: Vec<String> = Vec::new();
    let mut dns_search_specs: Vec<String> = Vec::new();
    let mut hosts_file: Option<String> = None;
    let mut dns_tls: Option<bool> = None;
    let mut cargo_registry: Option<String> = None;
    let mut nexus: Option<String> = None;
    let mut ca_cert: Option<String> = None;
    let mut portfolio: Option<String> = None;
    let mut state_file: Option<String> = None;
    let mut incremental = false;
    let mut state_ttl_secs = deps_watch::state::DEFAULT_TTL_SECS;
    let mut no_cache = false;
    let mut offline = false;
    let mut record: Option<String> = None;
    let mut replay: Option<String> = None;
    let mut metadata_only = false;
    let mut cache_ttl_secs = 3600u64;
    let mut cache_dir: Option<std::path::PathBuf> = None;
    let mut project: Option<String> = None;
    let mut baseline_file: Option<String> = None;
    let mut waivers_file: Option<String> = None;
    let mut sbom_diff_file: Option<String> = None;
    let mut changed_files: Option<Vec<String>> = None;
    let mut config_file: Option<String> = None;
    let mut output_format: Option<String> = None;
    let mut max_age_days: Option<u64> = None;
    let mut adaptive_aging = false;
    let mut trend = false;
    let mut audit = false;
    let mut deny_license: Vec<String> = Vec::new();
    let mut allow_license: Vec<String> = Vec::new();
    let mut metrics_file: Option<String> = None;
    let mut metrics_push: Option<String> = None;
    let mut metrics_label: Option<String> = None;
    let mut metrics_format: Option<String> = None;
    let mut host_gap_ms: Option<u64> = None;
    let mut no_discover_mirrors = false;
    let mut no_mirrors_set = false;
    let mut fail_on_new = false;
    let mut fail_on_audit = false;
    let mut fail_on_unknown = false;
    let mut fail_on_severity: Option<String> = None;
    let mut production_only = false;
    let mut respect_dependabot = false;
    let mut max_major: Option<usize> = None;
    let mut sla_spec: Option<String> = None;
    let mut fail_on_sla = false;
    let mut min_cvss: Option<f64> = None;
    let mut min_epss: Option<f64> = None;
    let mut epss = false;
    let mut policy_file: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => json_mode = true,
            "--changelogs" => changelogs = true,
            "--security" => security = true,
            "--adaptive-aging" => adaptive_aging = true,
            "--trend" => trend = true,
            "--audit" => audit = true,
            "--production-only" | "--exclude-dev" => production_only = true,
            "--respect-dependabot" => respect_dependabot = true,
            "--deny-license" => match next_value(&args, &mut i) {
                Some(value) => {
                    deny_license = value
                        .split(',')
                        .map(str::trim)
                        .filter(|token| !token.is_empty())
                        .map(String::from)
                        .collect();
                }
                None => eprintln!("hint: --deny-license expects a comma-separated list; ignoring"),
            },
            "--allow-license" => match next_value(&args, &mut i) {
                Some(value) => {
                    allow_license = value
                        .split(',')
                        .map(str::trim)
                        .filter(|token| !token.is_empty())
                        .map(String::from)
                        .collect();
                }
                None => eprintln!("hint: --allow-license expects a comma-separated list; ignoring"),
            },
            "--transitive" => transitive = true,
            "--usage" => usage = true,
            "--quiet" | "-q" => quiet = true,
            "--no-cache" => no_cache = true,
            "--offline" => offline = true,
            "--record" => match next_value(&args, &mut i) {
                Some(v) => record = Some(v.to_string()),
                None => {
                    eprintln!("hint: --record needs a file");
                    std::process::exit(2);
                }
            },
            "--metadata-only" => metadata_only = true,
            "--replay" => match next_value(&args, &mut i) {
                Some(v) => replay = Some(v.to_string()),
                None => {
                    eprintln!("hint: --replay needs a file");
                    std::process::exit(2);
                }
            },
            "--timeout" => match next_value(&args, &mut i).and_then(|s| s.parse::<u64>().ok()) {
                Some(v) => timeout_secs = v,
                None => eprintln!("hint: --timeout expects seconds; using 20"),
            },
            "--max-time" => match next_value(&args, &mut i).and_then(|s| s.parse::<u64>().ok()) {
                Some(v) => max_time_secs = v,
                None => eprintln!("hint: --max-time expects seconds; ignoring"),
            },
            "--cache-ttl" => match next_value(&args, &mut i).and_then(|s| s.parse::<u64>().ok()) {
                Some(v) => cache_ttl_secs = v,
                None => eprintln!("hint: --cache-ttl expects seconds; using 3600"),
            },
            "--cache-dir" => match next_value(&args, &mut i) {
                Some(v) => cache_dir = Some(std::path::PathBuf::from(v)),
                None => eprintln!("hint: --cache-dir expects a directory; using the default"),
            },
            "--proxy" => match next_value(&args, &mut i) {
                Some(v) => match deps_watch::http::parse_proxy(v) {
                    Ok(p) => proxy = Some(p),
                    Err(e) => eprintln!("hint: bad --proxy ({e}); ignoring the proxy"),
                },
                None => eprintln!(
                    "hint: --proxy expects a URL (socks5://, socks4a://, http://, https://); ignoring"
                ),
            },
            "--no-proxy" => match next_value(&args, &mut i) {
                Some(v) => no_proxy_spec = Some(v.to_string()),
                None => eprintln!("hint: --no-proxy expects a host list; ignoring"),
            },
            "--proxy-all" => proxy_all = true,
            "--resolve" => match next_value(&args, &mut i) {
                Some(v) => match deps_watch::http::parse_resolve(v) {
                    Ok(entry) => resolve_specs.push(entry),
                    Err(e) => eprintln!("hint: bad --resolve ({e}); ignoring"),
                },
                None => eprintln!("hint: --resolve expects host:port:ip; ignoring"),
            },
            "--dns-server" => match next_value(&args, &mut i) {
                Some(v) => {
                    for spec in v.split(',') {
                        let spec = spec.trim();
                        if !spec.is_empty() {
                            dns_server_specs.push(spec.to_string());
                        }
                    }
                }
                None => eprintln!("hint: --dns-server expects IP[:port]; ignoring"),
            },
            "--dns-search" => match next_value(&args, &mut i) {
                Some(v) => dns_search_specs.extend(deps_watch::dns::parse_dns_search(v)),
                None => eprintln!("hint: --dns-search expects a domain; ignoring"),
            },
            "--hosts-file" => match next_value(&args, &mut i) {
                Some(v) => hosts_file = Some(v.to_string()),
                None => eprintln!("hint: --hosts-file expects a path; ignoring"),
            },
            "--dns-tls" => dns_tls = Some(true),
            "--no-dns-tls" => dns_tls = Some(false),
            "--cargo-registry" => match next_value(&args, &mut i) {
                Some(v) => cargo_registry = Some(v.to_string()),
                None => eprintln!("hint: --cargo-registry expects a URL; ignoring"),
            },
            "--nexus" => match next_value(&args, &mut i) {
                Some(v) => nexus = Some(v.to_string()),
                None => eprintln!("hint: --nexus expects a URL; ignoring"),
            },
            "--ca-cert" => match next_value(&args, &mut i) {
                Some(v) => ca_cert = Some(v.to_string()),
                None => eprintln!("hint: --ca-cert expects a PEM file; ignoring"),
            },
            "--portfolio" => match next_value(&args, &mut i) {
                Some(v) => portfolio = Some(v.to_string()),
                None => eprintln!("hint: --portfolio expects a directory; ignoring"),
            },
            "--baseline" => match next_value(&args, &mut i) {
                Some(v) => baseline_file = Some(v.to_string()),
                None => eprintln!("hint: --baseline expects a file; ignoring"),
            },
            "--incremental" => incremental = true,
            "--state-ttl" => match next_value(&args, &mut i).and_then(|s| s.parse::<u64>().ok()) {
                Some(v) => state_ttl_secs = v,
                None => eprintln!("hint: --state-ttl expects seconds; using 3600"),
            },
            "--state" => match next_value(&args, &mut i) {
                Some(v) => state_file = Some(v.to_string()),
                None => eprintln!("hint: --state expects a file; ignoring"),
            },
            "--sbom-diff" => match next_value(&args, &mut i) {
                Some(v) => sbom_diff_file = Some(v.to_string()),
                None => eprintln!("hint: --sbom-diff expects a CycloneDX file; ignoring"),
            },
            "--changed-files" => match next_value(&args, &mut i) {
                Some(path) => match read_changed_files(path) {
                    Ok(paths) => changed_files = Some(paths),
                    Err(e) => {
                        eprintln!("hint: cannot read --changed-files `{path}` ({e}); ignoring")
                    }
                },
                None => eprintln!("hint: --changed-files expects a file (`-` for stdin); ignoring"),
            },
            "--waivers" => match next_value(&args, &mut i) {
                Some(v) => waivers_file = Some(v.to_string()),
                None => eprintln!("hint: --waivers expects a file; ignoring"),
            },
            "--format" => match next_value(&args, &mut i) {
                Some(v) => output_format = Some(v.to_string()),
                None => eprintln!("hint: --format expects text|json|sarif|cyclonedx; ignoring"),
            },
            "--max-age-days" => match next_value(&args, &mut i).and_then(|s| s.parse::<u64>().ok())
            {
                Some(v) => max_age_days = Some(v),
                None => eprintln!("hint: --max-age-days expects days; ignoring"),
            },
            "--config" => match next_value(&args, &mut i) {
                Some(v) => config_file = Some(v.to_string()),
                None => eprintln!("hint: --config expects a file; ignoring"),
            },
            "--host-gap-ms" => {
                match next_value(&args, &mut i).and_then(|s| s.parse::<u64>().ok()) {
                    Some(v) => host_gap_ms = Some(v),
                    None => eprintln!("hint: --host-gap-ms expects milliseconds; ignoring"),
                }
            }
            "--no-discover-mirrors" => {
                no_discover_mirrors = true;
                no_mirrors_set = true;
            }
            "--fail-on-new" => fail_on_new = true,
            "--fail-on-audit" => fail_on_audit = true,
            "--fail-on-unknown" => fail_on_unknown = true,
            "--fail-on-sla" => fail_on_sla = true,
            "--sla" => match next_value(&args, &mut i) {
                Some(v) => sla_spec = Some(v.to_string()),
                None => eprintln!("hint: --sla expects critical=7,high=30,...; ignoring"),
            },
            "--min-cvss" => match next_value(&args, &mut i) {
                Some(v) => match v.parse::<f64>() {
                    Ok(n) if (0.0..=10.0).contains(&n) => min_cvss = Some(n),
                    _ => {
                        eprintln!("hint: --min-cvss expects a number 0-10; ignoring");
                        std::process::exit(2);
                    }
                },
                None => {
                    eprintln!("hint: --min-cvss expects a number 0-10");
                    std::process::exit(2);
                }
            },
            "--epss" => epss = true,
            "--min-epss" => match next_value(&args, &mut i) {
                Some(v) => match v.parse::<f64>() {
                    Ok(n) if (0.0..=1.0).contains(&n) => {
                        min_epss = Some(n);
                        epss = true;
                    }
                    _ => {
                        eprintln!("hint: --min-epss expects a number 0-1");
                        std::process::exit(2);
                    }
                },
                None => {
                    eprintln!("hint: --min-epss expects a number 0-1");
                    std::process::exit(2);
                }
            },
            "--policy" => match next_value(&args, &mut i) {
                Some(v) => policy_file = Some(v.to_string()),
                None => {
                    eprintln!("hint: --policy expects a file");
                    std::process::exit(2);
                }
            },
            "--metrics-file" => match next_value(&args, &mut i) {
                Some(v) => metrics_file = Some(v.to_string()),
                None => eprintln!("hint: --metrics-file expects a path; ignoring"),
            },
            "--metrics-push" => match next_value(&args, &mut i) {
                Some(v) => metrics_push = Some(v.to_string()),
                None => eprintln!("hint: --metrics-push expects a URL; ignoring"),
            },
            "--metrics-label" => match next_value(&args, &mut i) {
                Some(v) => metrics_label = Some(v.to_string()),
                None => eprintln!("hint: --metrics-label expects a name; ignoring"),
            },
            "--metrics-format" => match next_value(&args, &mut i) {
                Some(v) => metrics_format = Some(v.to_string()),
                None => eprintln!("hint: --metrics-format expects prometheus or otel; ignoring"),
            },
            "--fail-on-severity" => match next_value(&args, &mut i) {
                Some(v) => match deps_watch::policy::Severity::parse(v) {
                    Some(_) => fail_on_severity = Some(v.to_string()),
                    None => {
                        eprintln!("hint: --fail-on-severity expects low|moderate|high|critical");
                        std::process::exit(2);
                    }
                },
                None => eprintln!("hint: --fail-on-severity expects a level; ignoring"),
            },
            "--max-major" => match next_value(&args, &mut i) {
                Some(v) => match v.parse::<usize>() {
                    Ok(n) => max_major = Some(n),
                    Err(_) => {
                        eprintln!("hint: --max-major expects a non-negative integer");
                        std::process::exit(2);
                    }
                },
                None => eprintln!("hint: --max-major expects a number; ignoring"),
            },
            "--" => only_positional = true,
            other if !only_positional && other.starts_with('-') && other != "-" => {
                eprintln!("hint: unknown option `{other}`. Run `deps-watch --help`.");
                std::process::exit(2);
            }
            other => {
                if project.is_none() {
                    project = Some(other.to_string());
                }
            }
        }
        i += 1;
    }

    // `--portfolio DIR` scans every project under DIR instead of one project.
    let project = match (&project, &portfolio) {
        (_, Some(dir)) => dir.clone(),
        (Some(p), None) => p.clone(),
        (None, None) => {
            eprintln!("hint: missing <project> path\n");
            eprintln!("usage: deps-watch [scan] <project> [options]");
            eprintln!("       deps-watch mcp | mcp-config | schema | skill | --update");
            eprintln!(
                "       deps-watch cache export|import | config explain | plan | watch | upgrade"
            );
            eprintln!("       deps-watch --help    full option list");
            std::process::exit(2);
        }
    };

    // Project config fills anything the CLI did not set; CLI always wins.
    let cfg = config_file
        .as_deref()
        .map(std::path::PathBuf::from)
        .or_else(|| deps_watch::config::discover(std::path::Path::new(&project)))
        .and_then(|path| match deps_watch::config::Config::load(&path) {
            Ok(c) => Some(c),
            Err(e) => {
                eprintln!("hint: config ignored ({e})");
                None
            }
        })
        .unwrap_or_default();
    if waivers_file.is_none()
        && let Some(w) = cfg.waivers.clone()
    {
        let p = std::path::Path::new(&w);
        waivers_file = Some(if p.is_relative() {
            std::path::Path::new(&project).join(p).display().to_string()
        } else {
            w
        });
    }
    if output_format.is_none() {
        output_format = cfg.format.clone();
    }
    if max_age_days.is_none() {
        max_age_days = cfg.max_age_days;
    }
    if max_major.is_none() {
        max_major = cfg.max_major;
    }
    if !adaptive_aging {
        adaptive_aging = cfg.adaptive_aging.unwrap_or(false);
    }
    if !trend {
        trend = cfg.trend.unwrap_or(false);
    }
    if deny_license.is_empty()
        && let Some(list) = cfg.deny_license.clone()
    {
        deny_license = list
            .split(',')
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .map(String::from)
            .collect();
    }
    if allow_license.is_empty()
        && let Some(list) = cfg.allow_license.clone()
    {
        allow_license = list
            .split(',')
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .map(String::from)
            .collect();
    }
    if fail_on_severity.is_none() {
        fail_on_severity = cfg.fail_on_severity.clone();
    }
    if !fail_on_new {
        fail_on_new = cfg.fail_on_new.unwrap_or(false);
    }
    if !fail_on_audit {
        fail_on_audit = cfg.fail_on_audit.unwrap_or(false);
    }
    if !fail_on_unknown {
        fail_on_unknown = cfg.fail_on_unknown.unwrap_or(false);
    }
    if sla_spec.is_none() {
        sla_spec = cfg.sla.clone();
    }
    if !fail_on_sla {
        fail_on_sla = cfg.fail_on_sla.unwrap_or(false);
    }
    if min_cvss.is_none() {
        min_cvss = cfg.min_cvss;
    }
    if min_epss.is_none() {
        min_epss = cfg.min_epss;
    }
    if !epss {
        epss = cfg.epss.unwrap_or(false);
    }
    if policy_file.is_none() {
        policy_file = cfg.policy.clone();
    }
    let policy = match policy_file
        .as_deref()
        .map(std::path::Path::new)
        .map(deps_watch::policy::Policy::load)
    {
        None => None,
        Some(Ok(p)) => Some(p),
        Some(Err(e)) => {
            eprintln!("error: --policy: {e}");
            std::process::exit(2);
        }
    };
    let sla_days = match sla_spec.as_deref().map(deps_watch::sla::parse_spec) {
        None => None,
        Some(Ok(days)) => Some(days),
        Some(Err(e)) => {
            eprintln!("error: --sla: {e}");
            std::process::exit(2);
        }
    };
    if fail_on_audit && !audit {
        eprintln!("hint: --fail-on-audit has no effect without --audit");
    }
    if !deny_license.is_empty() && !audit {
        eprintln!("hint: --deny-license has no effect without --audit");
    }
    if !allow_license.is_empty() && !audit {
        eprintln!("hint: --allow-license has no effect without --audit");
    }
    if host_gap_ms.is_none() {
        host_gap_ms = cfg.host_gap_ms;
    }
    if !no_mirrors_set {
        no_discover_mirrors = cfg.no_discover_mirrors.unwrap_or(false);
    }
    if let Some(ms) = host_gap_ms {
        deps_watch::http::set_host_gap_ms(ms);
    }
    let output = output_format
        .as_deref()
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| {
            if json_mode {
                "json".to_string()
            } else {
                "text".to_string()
            }
        });
    let output = if output == "md" {
        "markdown".to_string()
    } else {
        output
    };
    if !matches!(
        output.as_str(),
        "text"
            | "json"
            | "sarif"
            | "cyclonedx"
            | "html"
            | "markdown"
            | "github"
            | "junit"
            | "openvex"
    ) {
        eprintln!(
            "hint: unknown --format `{output}`; use text, json, sarif, cyclonedx, html, markdown, github, junit or openvex"
        );
        std::process::exit(2);
    }
    if portfolio.is_some() && !matches!(output.as_str(), "text" | "json") {
        eprintln!("hint: --format {output} is not supported with --portfolio");
        std::process::exit(2);
    }
    if audit && portfolio.is_some() {
        eprintln!("hint: --audit is not supported with --portfolio");
        std::process::exit(2);
    }
    if portfolio.is_some() && changed_files.is_some() {
        eprintln!("hint: --changed-files is ignored with --portfolio");
    }

    // Options that only take effect together with another option or a report
    // format. Say so before the scan starts, so a flag is never ignored silently.
    let machine_output = output == "json";
    let security_on = security || audit;
    if changelogs && !machine_output {
        eprintln!("hint: --changelogs only appears in JSON output; add --json or --format json");
    }
    if transitive && !security_on {
        eprintln!("hint: --transitive has no effect without --security or --audit");
    }
    if portfolio.is_none()
        && changed_files.is_some()
        && !matches!(output.as_str(), "json" | "markdown" | "github")
    {
        eprintln!(
            "hint: --changed-files is only reported with --json, --format markdown or --format github"
        );
    }
    if metrics_file.is_none() && metrics_push.is_none() {
        if metrics_label.is_some() {
            eprintln!(
                "hint: --metrics-label has no effect without --metrics-file or --metrics-push"
            );
        }
        if metrics_format.is_some() {
            eprintln!(
                "hint: --metrics-format has no effect without --metrics-file or --metrics-push"
            );
        }
    }

    // Offline is a process-wide switch: every later HTTP call is refused and the
    // caches are allowed to serve entries past their TTL.
    deps_watch::offline::set(offline);
    if offline && !quiet {
        eprintln!("offline: using local caches only; missing entries are reported as errors");
    }

    // Record/replay are mutually exclusive and both exclude a live offline scan.
    if record.is_some() && replay.is_some() {
        eprintln!("hint: --record and --replay cannot be combined");
        std::process::exit(2);
    }
    if record.is_some() && offline {
        eprintln!("hint: --record needs the network, so it cannot be combined with --offline");
        std::process::exit(2);
    }
    if metadata_only && record.is_none() {
        eprintln!("hint: --metadata-only only applies to --record");
        std::process::exit(2);
    }
    if let Some(path) = record.as_deref() {
        if let Err(e) = deps_watch::replay::start_record(std::path::Path::new(path), metadata_only)
        {
            eprintln!("hint: {e}");
            std::process::exit(2);
        }
        if !quiet {
            let kind = if metadata_only {
                "response metadata"
            } else {
                "responses"
            };
            eprintln!("record: writing {kind} to {path}");
        }
    }
    if let Some(path) = replay.as_deref() {
        if let Err(e) = deps_watch::replay::start_replay(std::path::Path::new(path)) {
            eprintln!("hint: {e}");
            std::process::exit(2);
        }
        if !quiet {
            eprintln!("replay: serving responses from {path}");
        }
    }

    // Resolve the bypass list, proxy, static overrides, DNS and hosts file:
    // CLI wins over the environment, which wins over the project config.
    let bypass_urls: Vec<String> = metrics_push.iter().cloned().collect();
    deps_watch::net::apply(
        Some(&cfg),
        &deps_watch::net::Options {
            no_proxy: no_proxy_spec.as_deref(),
            proxy,
            proxy_all: proxy_all.then_some(true),
            resolve: &resolve_specs,
            bypass_urls: &bypass_urls,
            dns_servers: &dns_server_specs,
            dns_search: &dns_search_specs,
            dns_tls,
            hosts_file: hosts_file.as_deref(),
        },
    );
    if let Some(path) = ca_cert
        && let Err(e) = deps_watch::http::set_ca_cert(std::path::Path::new(&path))
    {
        eprintln!("hint: ca-cert ignored ({e})");
    }
    if cargo_registry.is_none() && !no_discover_mirrors {
        cargo_registry = deps_watch::cargo_config::from_project(std::path::Path::new(&project));
    }
    deps_watch::registry::set_cargo_registry(cargo_registry);
    if let Some(url) = nexus {
        // Reach the Nexus endpoint directly; its mirrors are registered below.
        deps_watch::http::add_bypass_url(&url);
        match deps_watch::nexus::discover(&url) {
            Ok(repos) => {
                let mirrors = deps_watch::nexus::mirrors(&repos);
                if !quiet {
                    eprintln!(
                        "nexus: {} repositories, adopting {} mirrors",
                        repos.len(),
                        mirrors.len()
                    );
                    for (eco, u) in &mirrors {
                        eprintln!("  {eco} <- {u}");
                    }
                }
                deps_watch::registry::set_mirrors(mirrors);
            }
            Err(e) => {
                eprintln!("hint: nexus discovery failed ({e}); continuing with public registries");
            }
        }
    }
    deps_watch::http::set_timeout_secs(timeout_secs);
    if !no_cache && cache_ttl_secs > 0 {
        let path = cache_dir.or_else(deps_watch::cache::default_dir);
        deps_watch::cache::init(path.clone(), cache_ttl_secs);
        deps_watch::changelog::init(path.clone(), cache_ttl_secs);
        deps_watch::http_cache::init(path);
    }

    let deadline = if max_time_secs > 0 {
        Some(std::time::Instant::now() + std::time::Duration::from_secs(max_time_secs))
    } else {
        None
    };

    if !respect_dependabot {
        respect_dependabot = std::env::var("DEPS_WATCH_DEPENDABOT")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
    }

    let opts = deps_watch::scan::Options {
        changelogs,
        security,
        transitive,
        quiet,
        deadline,
        timeout_secs: Some(timeout_secs),
        usage,
        audit,
        production_only,
        respect_dependabot,
        deny_license: deny_license.clone(),
        allow_license: allow_license.clone(),
        epss: epss || min_epss.is_some(),
        cancel: None,
        progress: None,
    };
    // `--audit` implies OSV lookups in `scan::run`; keep the hints and the
    // state bookkeeping on that same source of truth.
    let security = opts.security_enabled();
    // Incremental state: `--state FILE`, or `--incremental` (default location).
    let mut state_path = state_file.map(std::path::PathBuf::from).or_else(|| {
        if !incremental {
            return None;
        }
        deps_watch::cache::default_dir()
            .map(|d| d.join("incremental-state.json"))
            .or_else(|| Some(std::path::PathBuf::from(".deps-watch-state.json")))
    });
    // `--no-cache` means "ask the network": reusing a stored report would skip
    // the very lookups the user asked for, so the state is bypassed entirely.
    if no_cache && state_path.is_some() {
        eprintln!("hint: --no-cache disables --state/--incremental reuse for this run");
        state_path = None;
    }
    let mut state = state_path
        .as_deref()
        .map(|p| deps_watch::state::State::load(p, state_ttl_secs));

    // Portfolio mode: scan every project under the root and aggregate.
    if let Some(dir) = portfolio {
        if let Err(e) = deps_watch::portfolio::validate(std::path::Path::new(&dir)) {
            eprintln!("hint: bad --portfolio ({e}). Run `deps-watch --help`.");
            std::process::exit(2);
        }
        let entries = deps_watch::portfolio::run(std::path::Path::new(&dir), &opts, state.as_mut());
        deps_watch::cache::save();
        deps_watch::changelog::save();
        deps_watch::http_cache::save();
        if let Some(st) = state.as_mut() {
            if let Err(e) = st.save() {
                eprintln!("incremental: cannot save state: {e}");
            }
            if !quiet {
                eprintln!("incremental: {} reused, {} scanned", st.hits(), st.misses());
            }
        }
        if output == "json" {
            println!(
                "{}",
                serde_json::to_string_pretty(&deps_watch::portfolio::to_json(&entries))
                    .unwrap_or_default()
            );
        } else {
            print!("{}", deps_watch::portfolio::to_text(&entries));
        }
        let timed_out = entries.iter().any(|e| e.report.timed_out);
        let failed: usize = entries
            .iter()
            .map(|e| e.report.errors + e.report.security_errors)
            .sum();
        flush_recording();
        std::process::exit(if timed_out {
            3
        } else if failed == 0 {
            0
        } else {
            1
        });
    }

    let project_path = std::path::Path::new(&project);
    let scan_started = std::time::Instant::now();
    let mut report = match state.as_mut() {
        Some(st) => {
            let key = deps_watch::state::fingerprint(project_path)
                .map(|fp| format!("{}:{fp}", deps_watch::state::options_signature(&opts)));
            match key.as_deref().and_then(|key| st.get(project_path, key)) {
                Some(cached) => {
                    if !quiet {
                        eprintln!("incremental: reusing the stored report (inputs unchanged)");
                    }
                    cached
                }
                None => {
                    let fresh = deps_watch::scan::run(project_path, &opts);
                    if !key.is_some_and(|key| st.put(project_path, key, &fresh)) && !quiet {
                        eprintln!(
                            "incremental: report not stored (fingerprint unavailable, lookup errors or truncated scan)"
                        );
                    }
                    if let Err(e) = st.save() {
                        eprintln!("incremental: cannot save state: {e}");
                    }
                    fresh
                }
            }
        }
        None => deps_watch::scan::run(project_path, &opts),
    };
    let scan_elapsed = scan_started.elapsed();
    let changed_manifests = changed_files
        .as_deref()
        .map(|paths| deps_watch::manifest::changed_manifests(project_path, paths));
    deps_watch::cache::save();
    deps_watch::changelog::save();
    deps_watch::http_cache::save();

    if metrics_file.is_some() || metrics_push.is_some() {
        let label = metrics_label.clone().unwrap_or_else(|| {
            std::path::Path::new(&project)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| project.clone())
        });
        let (body, content_type) = match metrics_format.as_deref() {
            None | Some("prometheus") | Some("prom") => (
                deps_watch::metrics::exposition(&report, &label, scan_elapsed.as_secs_f64()),
                "text/plain; version=0.0.4",
            ),
            Some("otel") | Some("otlp") => (
                deps_watch::metrics::otel(&report, &label, scan_elapsed.as_secs_f64()),
                "application/json",
            ),
            Some(other) => {
                eprintln!("hint: unknown --metrics-format `{other}`; use prometheus or otel");
                std::process::exit(2);
            }
        };
        if let Some(path) = metrics_file.as_deref() {
            match write_atomic(path, &body) {
                Ok(()) => {
                    if !quiet {
                        eprintln!("metrics: wrote {path}");
                    }
                }
                Err(e) => eprintln!("metrics: cannot write {path}: {e}"),
            }
        }
        if let Some(url) = metrics_push.as_deref() {
            match deps_watch::http::post_url(url, content_type, &body) {
                Ok(_) => {
                    if !quiet {
                        eprintln!("metrics: pushed to {url}");
                    }
                }
                Err(e) => eprintln!("metrics: push to {url} failed: {e}"),
            }
        }
    }

    // Waivers suppress findings from the baseline delta until they expire.
    let waivers_loaded = match waivers_file.as_deref() {
        Some(path) => match deps_watch::waivers::Waivers::load(std::path::Path::new(path)) {
            Ok(w) => {
                if !security && !audit {
                    eprintln!("hint: --waivers has no effect without --security or --audit");
                }
                Some(w)
            }
            Err(e) => {
                eprintln!("hint: cannot read --waivers {path}: {e}; ignoring");
                None
            }
        },
        None => None,
    };
    let (active_waivers, expired_waivers) = match &waivers_loaded {
        Some(w) => {
            let (active, expired) = w.active(&deps_watch::waivers::Waivers::today());
            for waiver in &expired {
                eprintln!(
                    "warning: waiver expired: {} (expires {})",
                    waiver.fingerprint,
                    waiver.expires.as_deref().unwrap_or("never")
                );
            }
            (active, expired)
        }
        None => Default::default(),
    };
    if !active_waivers.is_empty() && !quiet {
        eprintln!("waivers: {} active", active_waivers.len());
    }
    let delta_report = if active_waivers.is_empty() {
        report.clone()
    } else {
        deps_watch::waivers::filter_report(&report, &active_waivers)
    };

    // Baseline: load it before the delta so provenance can flag source changes.
    let baseline_report = baseline_file.as_deref().and_then(|path| {
        if !security && !audit {
            eprintln!("hint: --baseline has no effect without --security or --audit");
        }
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("hint: cannot read --baseline {path}: {e}; ignoring");
                return None;
            }
        };
        let value: serde_json::Value = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("hint: bad --baseline JSON ({e}); ignoring");
                return None;
            }
        };
        match deps_watch::scan::report_from_json(&value) {
            Some(base) => Some(base),
            None => {
                eprintln!("hint: --baseline report has an unexpected shape; ignoring");
                None
            }
        }
    });
    if let Some(base) = &baseline_report {
        deps_watch::delta::mark_source_changes(&mut report, base);
    }

    // Baseline delta: compare current findings with a previous `--json` report so
    // CI can tell new advisories from pre-existing ones.
    let delta = baseline_report
        .as_ref()
        .map(|base| deps_watch::delta::diff(base, &delta_report));
    // Aging: how long each still-present finding has been open (needs state).
    // `--adaptive-aging` swaps the fixed threshold for a per-project time-to-fix
    // learned from findings this project has already resolved.
    let mut aging: Option<serde_json::Value> = None;
    let mut sla: Option<serde_json::Value> = None;
    let mut trend_text: Option<deps_watch::state::Trend> = None;
    let mut sla_breached = 0usize;
    if max_age_days.is_some() || adaptive_aging || sla_days.is_some() || trend {
        if !security && !audit {
            eprintln!("hint: aging, SLA and trend need --security or --audit");
        }
        match state.as_ref() {
            Some(st) => {
                let path = st.path().to_path_buf();
                let _lock = match deps_watch::state::Lock::acquire(&path) {
                    Ok(lock) => Some(lock),
                    Err(e) => {
                        eprintln!("warning: {e}; continuing without a lock");
                        None
                    }
                };
                let mut st =
                    deps_watch::state::State::load(&path, deps_watch::state::DEFAULT_TTL_SECS);
                let findings = deps_watch::delta::findings(&report);
                let items: Vec<(String, Option<String>)> = findings
                    .iter()
                    .map(|f| (f.fingerprint.clone(), f.severity.clone()))
                    .collect();
                let now = deps_watch::state::now_secs();
                // A missing finding counts as fixed only when the security scan
                // was complete; otherwise a flaky lookup would fake a fix.
                let complete = security && report.security_errors == 0 && !report.timed_out;
                let project_key = report.project.clone();
                let seen = st.touch_project_with_severities(&project_key, &items, now, complete);
                if let Some(days) = &sla_days {
                    let breaches = deps_watch::sla::breaches(&findings, &seen, days, now);
                    sla_breached = breaches.len();
                    sla = Some(deps_watch::sla::to_json(days, &breaches, now));
                }
                let learned = st.cadence_days(&project_key);
                let learned_by_severity = st.severity_cadences(&project_key);
                let resolved = st.resolved_samples(&project_key);
                if trend {
                    trend_text = Some(st.trend(&project_key, now));
                }
                if let Err(e) = st.save() {
                    eprintln!("hint: aging state not saved: {e}");
                }
                let effective = if adaptive_aging {
                    match learned {
                        Some((days, _)) => Some((days, "adaptive")),
                        None => max_age_days.map(|days| (days, "fixed")),
                    }
                } else {
                    max_age_days.map(|days| (days, "fixed"))
                };
                match effective {
                    Some((base_days, source)) => {
                        // Per-severity learned thresholds (adaptive only) override
                        // the project-wide one for findings of that severity.
                        let per_severity: std::collections::BTreeMap<&str, u64> = if adaptive_aging
                        {
                            learned_by_severity
                                .iter()
                                .map(|(severity, days, _)| (severity.as_str(), *days))
                                .collect()
                        } else {
                            std::collections::BTreeMap::new()
                        };
                        let mut aged = Vec::new();
                        for finding in &findings {
                            let first = seen.get(&finding.fingerprint).copied().unwrap_or(now);
                            let age_days = now.saturating_sub(first) / 86_400;
                            let threshold = finding
                                .severity
                                .as_deref()
                                .map(|s| deps_watch::state::State::severity_bucket(Some(s)))
                                .and_then(|bucket| per_severity.get(bucket.as_str()).copied())
                                .unwrap_or(base_days);
                            if age_days >= threshold {
                                aged.push(serde_json::json!({
                                    "fingerprint": finding.fingerprint,
                                    "package": finding.package,
                                    "advisory": finding.advisory,
                                    "age_days": age_days,
                                    "severity": finding.severity,
                                    "threshold_days": threshold,
                                }));
                            }
                        }
                        let mut doc = serde_json::json!({
                            "max_age_days": base_days,
                            "source": source,
                            "aged": aged,
                        });
                        if adaptive_aging
                            && source == "adaptive"
                            && let Some((learned_days, samples)) = learned
                        {
                            doc["learned_days"] = serde_json::json!(learned_days);
                            doc["samples"] = serde_json::json!(samples);
                        }
                        if !learned_by_severity.is_empty() {
                            doc["by_severity"] = serde_json::json!(
                                learned_by_severity
                                    .iter()
                                    .map(|(severity, days, samples)| serde_json::json!({
                                        "severity": severity,
                                        "days": days,
                                        "samples": samples,
                                    }))
                                    .collect::<Vec<_>>()
                            );
                        }
                        aging = Some(doc);
                    }
                    None => {
                        if adaptive_aging {
                            eprintln!(
                                "hint: --adaptive-aging needs {} resolved finding(s) to learn a cadence (have {resolved}); pass --max-age-days for a fixed threshold",
                                deps_watch::state::MIN_CADENCE_SAMPLES
                            );
                        }
                    }
                }
            }
            None => eprintln!("hint: aging, SLA and trend need --state or --incremental; ignoring"),
        }
    }

    let waivers_report = waivers_loaded.as_ref().map(|w| {
        let findings = deps_watch::delta::findings(&report);
        w.report_json(&active_waivers, &expired_waivers, &findings)
    });
    let waiver_reasons: std::collections::HashMap<String, String> = waivers_loaded
        .as_ref()
        .map(|w| {
            w.items
                .iter()
                .filter(|waiver| active_waivers.contains(&waiver.fingerprint))
                .map(|waiver| (waiver.fingerprint.clone(), waiver.reason.clone()))
                .collect()
        })
        .unwrap_or_default();

    let sbom_diff = sbom_diff_file.as_deref().and_then(|path| {
        let text = std::fs::read_to_string(path).ok()?;
        let old: serde_json::Value = serde_json::from_str(&text).ok()?;
        Some(deps_watch::export::sbom_diff(&old, &report))
    });

    let policy_violation = {
        let mut violated = false;
        if fail_on_new {
            if baseline_file.is_none() {
                eprintln!("hint: --fail-on-new has no effect without --baseline");
            }
            let count = delta.as_ref().map(|delta| delta.new.len()).unwrap_or(0);
            if count > 0 {
                eprintln!("policy: {count} new finding(s) in the baseline delta");
                violated = true;
            }
        }
        if fail_on_sla {
            if sla_days.is_none() {
                eprintln!("hint: --fail-on-sla has no effect without --sla");
            } else if sla_breached > 0 {
                eprintln!("policy: {sla_breached} finding(s) past their severity SLA");
                violated = true;
            }
        }
        if let Some(level) = &fail_on_severity {
            if !security && !audit {
                eprintln!("hint: --fail-on-severity has no effect without --security or --audit");
            }
            // Waived findings are accepted risk: they must not fail the gate.
            let findings = deps_watch::delta::findings(&delta_report);
            if deps_watch::policy::severity_violation(&findings, level) {
                let waived = deps_watch::delta::findings(&report)
                    .len()
                    .saturating_sub(findings.len());
                if waived > 0 {
                    eprintln!(
                        "policy: finding at or above severity `{level}` ({waived} waived excluded)"
                    );
                } else {
                    eprintln!("policy: finding at or above severity `{level}`");
                }
                violated = true;
            }
        }
        if let Some(min) = min_cvss {
            if !security && !audit {
                eprintln!("hint: --min-cvss has no effect without --security or --audit");
            }
            // Waived findings are accepted risk: they must not fail the gate.
            let findings = deps_watch::delta::findings(&delta_report);
            if deps_watch::policy::cvss_violation(&findings, min) {
                let waived = deps_watch::delta::findings(&report)
                    .len()
                    .saturating_sub(findings.len());
                if waived > 0 {
                    eprintln!("policy: finding with CVSS >= {min} ({waived} waived excluded)");
                } else {
                    eprintln!("policy: finding with CVSS >= {min}");
                }
                violated = true;
            }
        }
        if let Some(min) = min_epss {
            if !security && !audit {
                eprintln!("hint: --min-epss has no effect without --security or --audit");
            }
            // Waived findings are accepted risk: they must not fail the gate.
            let findings = deps_watch::delta::findings(&delta_report);
            let scores: std::collections::HashMap<String, f64> = report
                .security
                .iter()
                .flat_map(|f| f.vulns.iter())
                .filter_map(|v| {
                    v.epss
                        .map(|e| (deps_watch::security::canonical_key_of(v), e.score))
                })
                .collect();
            if deps_watch::policy::epss_violation(&findings, &scores, min) {
                eprintln!("policy: finding with EPSS >= {min}");
                violated = true;
            }
        }
        if fail_on_unknown {
            if !security && !audit {
                eprintln!("hint: --fail-on-unknown has no effect without --security or --audit");
            }
            if let Some(s) = &report.security_summary {
                let unchecked = s.unchecked();
                if unchecked > 0 {
                    eprintln!(
                        "policy: {unchecked} of {} security check(s) unknown or skipped",
                        s.targets
                    );
                    violated = true;
                }
            }
        }
        if max_major.is_some() || !cfg.ecosystem_max_major.is_empty() {
            for breach in deps_watch::policy::major_budget_breaches(
                &report,
                max_major,
                &cfg.ecosystem_max_major,
            ) {
                if breach.scope == "all" {
                    eprintln!(
                        "policy: {} major update(s) pending, budget is {}",
                        breach.pending, breach.budget
                    );
                } else {
                    eprintln!(
                        "policy: {}: {} major update(s) pending, budget is {}",
                        breach.scope, breach.pending, breach.budget
                    );
                }
                violated = true;
            }
        }
        if fail_on_audit
            && let Some(audit_report) = &report.audit
            && !audit_report.findings.is_empty()
        {
            eprintln!("policy: {} audit finding(s)", audit_report.findings.len());
            violated = true;
        }
        violated
    };

    // `--policy` is a state matrix: it reports its own exit code (0 for
    // info/warn by default), so it is not folded into `policy_violation`.
    let policy_exit: Option<u8> = match &policy {
        Some(policy) if !security && !audit => {
            eprintln!("hint: --policy has no effect without --security or --audit");
            None
        }
        Some(policy) => {
            let findings = deps_watch::delta::findings(&delta_report);
            policy.evaluate(&findings).map(|(state, matched)| {
                let code = policy.exit.for_state(state);
                eprintln!(
                    "policy: {matched} finding(s) matched state `{}` (exit {code})",
                    state.as_str()
                );
                code
            })
        }
        None => None,
    };

    if output == "sarif" {
        println!(
            "{}",
            serde_json::to_string_pretty(&deps_watch::export::sarif(&report, &project))
                .unwrap_or_default()
        );
    } else if output == "cyclonedx" {
        println!(
            "{}",
            serde_json::to_string_pretty(&deps_watch::export::cyclonedx(&report))
                .unwrap_or_default()
        );
    } else if output == "markdown" {
        print!(
            "{}",
            deps_watch::export::markdown_with_changed(
                &report,
                &project,
                delta.as_ref(),
                aging.as_ref(),
                &active_waivers,
                changed_manifests.as_deref(),
            )
        );
    } else if output == "github" {
        print!(
            "{}",
            deps_watch::export::github_with_changed(
                &report,
                &active_waivers,
                changed_manifests.as_deref(),
            )
        );
    } else if output == "junit" {
        print!(
            "{}",
            deps_watch::export::junit(&report, &project, &active_waivers)
        );
    } else if output == "openvex" {
        println!(
            "{}",
            serde_json::to_string_pretty(&deps_watch::export::openvex(
                &report,
                &project,
                &active_waivers,
                &waiver_reasons,
                &deps_watch::export::vex_timestamp(),
            ))
            .unwrap_or_default()
        );
    } else if output == "html" {
        print!(
            "{}",
            deps_watch::export::html(
                &report,
                &project,
                delta.as_ref(),
                aging.as_ref(),
                &active_waivers,
            )
        );
    } else if output == "json" {
        let mut value = deps_watch::scan::to_json(&report);
        if !active_waivers.is_empty()
            && let Some(security) = value.get_mut("security").and_then(|v| v.as_array_mut())
        {
            for (entry, finding) in security.iter_mut().zip(report.security.iter()) {
                if finding.vulns.is_empty() {
                    continue;
                }
                let mut all_waived = true;
                let mut reason: Option<String> = None;
                for vuln in &finding.vulns {
                    let fingerprint =
                        deps_watch::delta::vuln_fingerprint(finding.ecosystem, &finding.name, vuln);
                    if active_waivers.contains(&fingerprint) {
                        if reason.is_none() {
                            reason = waiver_reasons.get(&fingerprint).cloned();
                        }
                    } else {
                        all_waived = false;
                    }
                }
                if all_waived && let Some(obj) = entry.as_object_mut() {
                    obj.insert("waived".to_string(), serde_json::json!(true));
                    obj.insert("waiver_reason".to_string(), serde_json::json!(reason));
                }
            }
        }
        if let Some(obj) = value.as_object_mut() {
            if let Some(delta) = &delta {
                obj.insert("delta".to_string(), delta.to_json());
            }
            if let Some(aging) = &aging {
                obj.insert("aging".to_string(), aging.clone());
            }
            if let Some(sla) = &sla {
                obj.insert("sla".to_string(), sla.clone());
            }
            if let Some(t) = &trend_text {
                obj.insert(
                    "trend".to_string(),
                    serde_json::to_value(t).unwrap_or(serde_json::Value::Null),
                );
            }
            if let Some(waivers) = &waivers_report {
                obj.insert("waivers".to_string(), waivers.clone());
            }
            if let Some(diff) = &sbom_diff {
                obj.insert("sbom_diff".to_string(), diff.clone());
            }
            if let Some(changed) = &changed_manifests {
                obj.insert("changed_manifests".to_string(), serde_json::json!(changed));
            }
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&value).unwrap_or_default()
        );
    } else {
        print!("{}", deps_watch::scan::to_text(&report));
        if let Some(delta) = &delta {
            print!("{}", delta.to_text());
        }
        if let Some(waivers) = &waivers_report {
            println!(
                "waivers: {} active, {} suppressed, {} expired",
                waivers["active"].as_array().map_or(0, |a| a.len()),
                waivers["suppressed"],
                waivers["expired"].as_array().map_or(0, |a| a.len()),
            );
        }
        if let Some(diff) = &sbom_diff {
            println!(
                "sbom diff: {} added, {} removed, {} updated, {} unchanged",
                diff["added"].as_array().map_or(0, |a| a.len()),
                diff["removed"].as_array().map_or(0, |a| a.len()),
                diff["updated"].as_array().map_or(0, |a| a.len()),
                diff["unchanged"],
            );
        }
        if let Some(changed) = &changed_manifests {
            if changed.is_empty() {
                println!("changed manifests: none");
            } else {
                println!("changed manifests: {}", changed.join(", "));
            }
        }
        if let Some(t) = &trend_text {
            print!("{}", t.to_text());
        }
        if let Some(aging) = &aging {
            let aged = aging["aged"].as_array().cloned().unwrap_or_default();
            let source = aging["source"].as_str().unwrap_or("fixed");
            if let Some(learned) = aging["learned_days"].as_u64() {
                let samples = aging["samples"].as_u64().unwrap_or(0);
                println!(
                    "aging: {} finding(s) older than {} day(s) (learned from {samples} resolved, median {learned} day(s))",
                    aged.len(),
                    aging["max_age_days"],
                );
            } else {
                println!(
                    "aging: {} finding(s) older than {} day(s) [{source}]",
                    aged.len(),
                    aging["max_age_days"]
                );
            }
            for finding in &aged {
                println!(
                    "  ~ {} {} ({} days)",
                    finding["package"], finding["advisory"], finding["age_days"]
                );
            }
        }
        if let Some(sla) = &sla {
            let count = sla["count"].as_u64().unwrap_or(0);
            let mut parts = Vec::new();
            for key in ["critical", "high", "moderate", "low"] {
                if let Some(days) = sla["days"][key].as_u64() {
                    parts.push(format!("{key} {days}"));
                }
            }
            println!("sla: {count} finding(s) past due ({})", parts.join(" / "));
            for breach in sla["breached"].as_array().into_iter().flatten().take(10) {
                println!(
                    "  ! {} {} ({} day(s) old, {} day(s) over)",
                    breach["package"],
                    breach["advisory"],
                    breach["age_days"],
                    breach["due_in_days"].as_i64().unwrap_or(0).unsigned_abs()
                );
            }
        }
    }

    if !report.timed_out {
        let failed = report.errors + report.security_errors;
        flush_recording();
        std::process::exit(if failed > 0 {
            1
        } else if policy_violation {
            4
        } else if let Some(code) = policy_exit {
            i32::from(code)
        } else {
            0
        });
    }
    flush_recording();
    std::process::exit(3);
}
