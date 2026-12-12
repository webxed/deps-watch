//! MCP server (JSON-RPC 2.0 over stdio).
//!
//! Exposes seven tools (`scan_dependencies`, `portfolio_scan`,
//! `dependency_impact`, `upgrade_package`, `upgrade_plan`, `compare_baseline`,
//! `explain_finding`), their documents as MCP resources, and a `deps_digest`
//! prompt, so any MCP client (DSH, Zed, Claude…) can read `SKILL.md` and
//! `references/*` natively and run a ready-made digest scenario. Requests are
//! handled on worker threads, so a long scan never blocks `ping`.

use crate::scan;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, Read, Stdout, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// One parsed JSON-RPC request handed to a worker, plus the flag that a
/// `notifications/cancelled` on the reader thread flips.
struct Job {
    method: String,
    id: Value,
    params: Option<Value>,
    cancel: Arc<AtomicBool>,
}

/// Per-request context for `tools/call`: cooperative cancellation and the
/// shared stdout used to emit `notifications/progress`.
struct Control {
    cancel: Arc<AtomicBool>,
    out: Arc<Mutex<Stdout>>,
}

/// Most recent scan reports kept for `deps-watch://scan/{id}/...` resources.
const MAX_STORED_SCANS: usize = 8;

/// In-memory scan reports, newest last. Bounded by [`MAX_STORED_SCANS`].
static SCAN_STORE: Mutex<Vec<StoredScan>> = Mutex::new(Vec::new());

/// Next scan id handed out to a `scan_dependencies` result.
static NEXT_SCAN_ID: AtomicU64 = AtomicU64::new(1);

struct StoredScan {
    id: u64,
    project: String,
    report: Value,
}

/// How many worker requests may wait before the server reports itself busy.
const QUEUE_CAPACITY: usize = 64;

/// Methods that are answered on the reader thread: they touch no network and no
/// shared scan state, so a busy pool must not delay them.
const FAST_METHODS: &[&str] = &[
    "ping",
    "initialize",
    "tools/list",
    "resources/list",
    "prompts/list",
    "prompts/get",
];

/// Package directories whose documents are served as MCP resources. Filled
/// from `DEPS_WATCH_UPGRADE_DIRS` at startup (see [`init_upgrade_dirs_from_env`]).
static UPGRADE_DIRS: Mutex<Vec<std::path::PathBuf>> = Mutex::new(Vec::new());

/// Longest document a resource read returns, matching the tool's limit.
const MAX_RESOURCE_BYTES: usize = 1 << 20;

/// Neutral spec kept next to a package; served as a resource when present.
const SPEC_FILE: &str = "spec.json";

/// Serialize aging-state load/touch/save across worker threads.
static STATE_LOCK: Mutex<()> = Mutex::new(());

/// Run the MCP server on stdin/stdout until EOF, then wait for in-flight work.
///
/// Requests are dispatched to a fixed worker pool, so a long scan never blocks
/// `ping`, yet the server cannot accumulate unbounded threads on a flood of
/// requests; finished work leaves no state behind.
pub fn serve() {
    init_network_from_env();
    init_cache_from_env();
    init_upgrade_dirs_from_env();

    let workers = std::thread::available_parallelism()
        .map(|x| x.get())
        .unwrap_or(4)
        .clamp(2, 8);
    // Bounded queue: a flood of requests must not grow memory without limit.
    // Cheap, side-effect-free methods are answered on the reader thread so
    // `ping` stays responsive even while every worker is busy scanning.
    let (tx, rx) = mpsc::sync_channel::<Job>(QUEUE_CAPACITY);
    let rx = Arc::new(Mutex::new(rx));
    let stdout = Arc::new(Mutex::new(std::io::stdout()));
    // In-flight request ids -> cancellation flag, so a `notifications/cancelled`
    // seen on the reader thread can stop the worker running that request.
    let inflight: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>> =
        Arc::new(Mutex::new(HashMap::new()));

    let mut handles = Vec::with_capacity(workers);
    for _ in 0..workers {
        let rx = Arc::clone(&rx);
        let out = Arc::clone(&stdout);
        let inflight = Arc::clone(&inflight);
        handles.push(std::thread::spawn(move || {
            loop {
                let item = {
                    let Ok(guard) = rx.lock() else { break };
                    guard.recv()
                };
                let Ok(job) = item else {
                    break;
                };
                let control = Control {
                    cancel: Arc::clone(&job.cancel),
                    out: Arc::clone(&out),
                };
                let resp = handle_request_with(
                    &job.method,
                    job.id.clone(),
                    job.params.as_ref(),
                    Some(&control),
                );
                if let Ok(mut out) = out.lock() {
                    let _ = writeln!(out, "{resp}");
                    let _ = out.flush();
                }
                if let Ok(mut map) = inflight.lock() {
                    map.remove(&id_key(&job.id));
                }
            }
        }));
    }

    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let req = match serde_json::from_str::<Value>(line) {
            Ok(req) => req,
            Err(_) => {
                let resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": "parse error" }
                });
                if let Ok(mut out) = stdout.lock() {
                    let _ = writeln!(out, "{resp}");
                    let _ = out.flush();
                }
                continue;
            }
        };
        // Notifications (no id) get no response. Cancellation is one of them:
        // flip the flag of the matching in-flight request instead of replying.
        let method = req
            .get("method")
            .and_then(|m| m.as_str())
            .unwrap_or_default();
        if method == "notifications/cancelled" {
            if let Some(target) = req.get("params").and_then(|p| p.get("requestId")) {
                let key = id_key(target);
                let flag = inflight.lock().ok().and_then(|map| map.get(&key).cloned());
                if let Some(flag) = flag {
                    flag.store(true, Ordering::Relaxed);
                }
            }
            continue;
        }
        let Some(id) = req.get("id").cloned() else {
            continue;
        };
        let Some(method) = req.get("method").and_then(|m| m.as_str()).map(String::from) else {
            let resp = json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32600, "message": "invalid request: missing method" }
            });
            if let Ok(mut out) = stdout.lock() {
                let _ = writeln!(out, "{resp}");
                let _ = out.flush();
            }
            continue;
        };
        let params = req.get("params").cloned();
        if FAST_METHODS.contains(&method.as_str()) {
            let resp = handle_request(&method, id, params.as_ref());
            if let Ok(mut out) = stdout.lock() {
                let _ = writeln!(out, "{resp}");
                let _ = out.flush();
            }
            continue;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        // Register before sending so a fast worker cannot finish and de-register
        // before the entry exists, and so a cancellation cannot slip through.
        if let Ok(mut map) = inflight.lock() {
            map.insert(id_key(&id), Arc::clone(&cancel));
        }
        match tx.try_send(Job {
            method,
            id: id.clone(),
            params,
            cancel,
        }) {
            Ok(()) => {}
            Err(mpsc::TrySendError::Full(_)) => {
                if let Ok(mut map) = inflight.lock() {
                    map.remove(&id_key(&id));
                }
                let resp = json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": {
                        "code": -32000,
                        "message": format!("server busy: queue of {QUEUE_CAPACITY} pending requests is full; retry")
                    }
                });
                if let Ok(mut out) = stdout.lock() {
                    let _ = writeln!(out, "{resp}");
                    let _ = out.flush();
                }
            }
            Err(mpsc::TrySendError::Disconnected(_)) => {
                if let Ok(mut map) = inflight.lock() {
                    map.remove(&id_key(&id));
                }
                break;
            }
        }
    }

    // EOF: close the queue and let workers drain what is already accepted.
    drop(tx);
    for h in handles {
        let _ = h.join();
    }
}

/// Canonical key for a JSON-RPC id, so a cancellation carrying that id finds
/// the in-flight request. `Value`'s `Display` is stable JSON for numbers and
/// strings, which are the only id types the spec allows.
fn id_key(id: &Value) -> String {
    id.to_string()
}

/// The JSON-RPC notification payload for one progress update.
fn progress_notification(token: &Value, stage: &str, done: usize, total: usize) -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "notifications/progress",
        "params": {
            "progressToken": token,
            "progress": done,
            "total": total,
            "message": stage,
        }
    })
}

/// Build a stage-progress reporter that emits MCP `notifications/progress`.
///
/// Notifications are throttled to one per stage change, every ~5% of a stage,
/// and at completion, so scanning a large project cannot flood stdout.
fn progress_reporter(out: Arc<Mutex<Stdout>>, token: Value) -> Arc<scan::ProgressHook> {
    let state = Arc::new(Mutex::new((String::new(), 0usize)));
    Arc::new(move |stage: &str, done: usize, total: usize| {
        let emit = {
            let Ok(mut last) = state.lock() else { return };
            let step = (total / 20).max(1);
            let changed = last.0 != stage
                || (done == total && last.1 != total)
                || done.saturating_sub(last.1) >= step;
            if changed {
                last.0 = stage.to_string();
                last.1 = done;
            }
            changed
        };
        if !emit {
            return;
        }
        let notification = progress_notification(&token, stage, done, total);
        if let Ok(mut out) = out.lock() {
            let _ = writeln!(out, "{notification}");
            let _ = out.flush();
        }
    })
}

/// Cache defaults mirror the CLI; MCP has no scan flags, so environment
/// variables take their place:
///   DEPS_WATCH_CACHE_TTL=<secs>   (default 3600, 0 disables)
///   DEPS_WATCH_CACHE_DIR=<dir>    (default: OS cache dir)
///   DEPS_WATCH_NO_CACHE=1         (disable; `0`/`false`/empty do NOT disable)
/// Apply the proxy, bypass, resolve, DNS and hosts settings that the CLI reads
/// from flags, the environment and the project config.
///
/// The MCP server has no command line, so it discovers `.deps-watch.toml` from
/// the working directory and then falls back to `HTTPS_PROXY`, `NO_PROXY`,
/// `DEPS_WATCH_PROXY_ALL`, `DEPS_WATCH_DNS*` and `DEPS_WATCH_HOSTS`.
fn init_network_from_env() {
    let cfg = std::env::current_dir()
        .ok()
        .and_then(|dir| crate::config::discover(&dir))
        .and_then(|path| match crate::config::Config::load(&path) {
            Ok(cfg) => Some(cfg),
            Err(e) => {
                eprintln!("hint: config ignored ({e})");
                None
            }
        });
    crate::net::apply(cfg.as_ref(), &crate::net::Options::default());
}

fn init_cache_from_env() {
    // The MCP server has no command line; `DEPS_WATCH_OFFLINE` mirrors `--offline`.
    crate::offline::init_from_env();
    let ttl: u64 = match std::env::var("DEPS_WATCH_CACHE_TTL") {
        Ok(s) if !s.trim().is_empty() => s.trim().parse().unwrap_or_else(|_| {
            eprintln!("hint: bad DEPS_WATCH_CACHE_TTL; using 3600");
            3600
        }),
        _ => 3600,
    };
    let no_cache = std::env::var("DEPS_WATCH_NO_CACHE")
        .map(|v| {
            let v = v.trim().to_lowercase();
            !v.is_empty() && v != "0" && v != "false"
        })
        .unwrap_or(false);
    if !no_cache && ttl > 0 {
        let dir = std::env::var_os("DEPS_WATCH_CACHE_DIR")
            .map(std::path::PathBuf::from)
            .or_else(crate::cache::default_dir);
        crate::changelog::init(dir.clone(), ttl);
        crate::cache::init(dir.clone(), ttl);
        crate::http_cache::init(dir);
    }
}

fn handle_request(method: &str, id: Value, params: Option<&Value>) -> Value {
    handle_request_with(method, id, params, None)
}

fn handle_request_with(
    method: &str,
    id: Value,
    params: Option<&Value>,
    control: Option<&Control>,
) -> Value {
    let result: Result<Value, (i64, String)> = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
             "capabilities": { "tools": {}, "resources": {}, "prompts": {} },
            "serverInfo": { "name": "deps-watch", "version": env!("CARGO_PKG_VERSION") }
        })),
        "tools/list" => Ok(json!({
            "tools": [{
                "name": "scan_dependencies",
                "description": "Find available dependency updates for a project (Rust/Python/Dart/Node/Go/PHP/C#/Ruby/Java) without git operations. Returns JSON.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "project": { "type": "string", "description": "Path to the project root" },
                        "include_changelogs": { "type": "boolean", "description": "Fetch changelogs for outdated deps" },
                        "include_security": { "type": "boolean", "description": "Check security advisories (OSV.dev / RustSec) for current versions" },
                        "include_transitive": { "type": "boolean", "description": "Also check the whole lockfile dependency graph for advisories" },
                        "include_usage": { "type": "boolean", "description": "Report source references per dependency (where it is imported/used); deps with zero references are flagged unused" },
                        "include_audit": { "type": "boolean", "description": "Consolidated audit: advisories, yanked/deprecated versions, licenses (implies include_security; metadata for cargo, npm, pypi)" },
                        "deny_license": { "type": "string", "description": "With include_audit: comma-separated SPDX identifiers whose use is flagged" },
                        "allow_license": { "type": "string", "description": "With include_audit: comma-separated SPDX identifiers or groups (permissive, weak-copyleft, copyleft); licenses not matching the list are flagged, and so is an unknown license" },
                        "epss": { "type": "boolean", "description": "Attach FIRST.org EPSS exploitation probability and percentile to advisories that name a CVE" },
                        "timeout_secs": { "type": "integer", "description": "Per-request network timeout in seconds for this call only (default 20)" },
                        "max_time_secs": { "type": "integer", "description": "Soft overall deadline in seconds: checked between work items, an in-flight request is not interrupted; truncated scans report timed_out" },
                        "waivers": { "type": "string", "description": "Path to a waivers TOML file; active waivers are suppressed from the delta and reported" },
                        "baseline": { "type": "string", "description": "Path to a previous --json report; adds a delta block" },
                        "max_age_days": { "type": "integer", "description": "With state: report findings older than this many days" },
                        "adaptive_aging": { "type": "boolean", "description": "With state: learn this project's time-to-fix and flag findings older than that instead of max_age_days" },
                        "state": { "type": "string", "description": "Path to an incremental state file used for aging" },
                        "format": { "type": "string", "enum": ["json", "sarif", "cyclonedx", "html", "markdown"], "description": "Response format (default json)" }
                    },
                    "required": ["project"]
                }
            }, {
                "name": "upgrade_package",
                "description": "Read a rendered upgrade-knowledge package: its manifest, optionally one document's text, an ordered plan, and a local integrity (and drift) check. Packages are built with `deps-watch upgrade`.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "dir": { "type": "string", "description": "Package directory (default ./upgrade-skill)" },
                        "document": { "type": "string", "description": "Return this document's text, e.g. SKILL.md or references/availability.md" },
                        "plan": { "type": "boolean", "description": "Also return the ordered upgrade plan: the full plan from <dir>/spec.json when present, else a manifest-only skeleton" },
                        "verify": { "type": "boolean", "description": "Re-hash every document against manifest.json" },
                         "drift": { "type": "boolean", "description": "Also compare the covered range with the current stable release (network unless offline)" },
                        "offline": { "type": "boolean", "description": "With drift: use only cached release pages" }
                    }
                }
            }, {
                "name": "upgrade_plan",
                "description": "Turn an upgrade spec (or a rendered package) into an ordered, machine-readable plan: one step per release with its upgrade actions, breaking changes, newly available items, and links to the package documents. Local, no network.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "spec": { "type": "string", "description": "Path to a neutral upgrade spec JSON (what `deps-watch upgrade <spec.json>` consumes)" },
                        "dir": { "type": "string", "description": "Package directory; uses <dir>/spec.json when present, else a manifest-only skeleton" },
                        "project": { "type": "string", "description": "Project root; reports the version the project currently pins (rust-toolchain, go.mod, .nvmrc, .python-version, pom.xml) and whether it matches the plan's range.from" }
                    }
                }
            }, {
                "name": "portfolio_scan",
                "description": "Scan every project under a directory in one run and aggregate the results: per-project counts, dependencies shared across projects, and the union of outdated versions. Returns JSON.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "root": { "type": "string", "description": "Path to the portfolio root; project roots are discovered up to 5 levels deep" },
                        "include_changelogs": { "type": "boolean", "description": "Fetch changelogs for outdated deps in every project" },
                        "include_security": { "type": "boolean", "description": "Check security advisories for current versions in every project" },
                        "include_transitive": { "type": "boolean", "description": "Also check each project's whole lockfile dependency graph" },
                        "include_usage": { "type": "boolean", "description": "Report source references per dependency in every project" },
                        "timeout_secs": { "type": "integer", "description": "Per-request network timeout in seconds for this call only (default 20)" },
                        "max_time_secs": { "type": "integer", "description": "Soft overall deadline in seconds: checked between work items" }
                    },
                    "required": ["root"]
                }
            }, {
                "name": "dependency_impact",
                "description": "Estimate how upgrading one direct dependency ripples through the code: which top-level modules reference it, how many files are touched, and a coarse low/medium/high risk (bump x fan-in).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "project": { "type": "string", "description": "Path to the project root" },
                        "package": { "type": "string", "description": "Dependency name (case-insensitive)" },
                        "ecosystem": { "type": "string", "description": "Optional ecosystem filter (cargo, pypi, npm, pub, go, composer, nuget, ruby)" },
                        "bump": { "type": "string", "description": "Optional bump classification; \"major\" (or breaking: true) raises the risk estimate" },
                        "breaking": { "type": "boolean", "description": "Treat the upgrade as a breaking change when scoring risk" }
                    },
                    "required": ["project", "package"]
                }
            }, {
                "name": "compare_baseline",
                "description": "Compare two saved JSON reports (current vs baseline) and return the delta: new, fixed and still-open advisories plus version changes. Local, no network; reads the files `deps-watch --json` writes.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "current": { "type": "string", "description": "Path to the current report JSON" },
                        "baseline": { "type": "string", "description": "Path to the baseline report JSON" }
                    },
                    "required": ["current", "baseline"]
                }
            }, {
                "name": "explain_finding",
                "description": "Explain one package in a saved JSON report: its risk score and factors, advisories (severity, fix, publish date), usage, dependency path and provenance. Local, no network.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "report": { "type": "string", "description": "Path to the current report JSON" },
                        "package": { "type": "string", "description": "Dependency name to explain" },
                        "version": { "type": "string", "description": "Only match this current version, when set" }
                    },
                    "required": ["report", "package"]
                }
            }]
        })),
        "tools/call" => Ok(call_tool_with(params, control)),
        "resources/list" => {
            let mut resources = resources_snapshot(&upgrade_dirs());
            resources.extend(scan_resources_snapshot());
            Ok(json!({ "resources": resources }))
        }
        "resources/read" => {
            let uri = params
                .and_then(|params| params.get("uri"))
                .and_then(|uri| uri.as_str());
            match uri {
                Some(uri) => {
                    if let Some(result) = read_scan_resource(uri) {
                        result
                    } else {
                        read_resource(&upgrade_dirs(), uri)
                    }
                }
                None => Err((-32602, "resources/read needs a `uri`".to_string())),
            }
        }
        "prompts/list" => Ok(json!({
            "prompts": [{
                "name": "deps_digest",
                "title": "Dependency digest",
                "description": "Scan a project and produce a prioritized digest of available updates and security risk.",
                "arguments": [
                    { "name": "project", "title": "Project root", "description": "Path to the project root to scan", "required": true },
                    { "name": "focus", "title": "Focus", "description": "Optional focus: all (default), security, or updates", "required": false }
                ]
            }]
        })),
        "prompts/get" => deps_digest_prompt(params),
        "ping" => Ok(json!({})),
        _ => Err((-32601, format!("method not found: {method}"))),
    };
    match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": message }
        }),
    }
}

/// Package directories read from `DEPS_WATCH_UPGRADE_DIRS` at startup, plus
/// `./upgrade-skill` when it exists and the variable is unset.
fn init_upgrade_dirs_from_env() {
    let mut dirs: Vec<std::path::PathBuf> = std::env::var_os("DEPS_WATCH_UPGRADE_DIRS")
        .map(|value| std::env::split_paths(&value).collect())
        .unwrap_or_default();
    if dirs.is_empty() {
        let local = std::path::PathBuf::from(crate::upgrade::DEFAULT_DIR);
        if local.is_dir() {
            dirs.push(local);
        }
    }
    dirs.retain(|dir| dir.is_dir());
    if let Ok(mut current) = UPGRADE_DIRS.lock() {
        *current = dirs;
    }
}

fn upgrade_dirs() -> Vec<std::path::PathBuf> {
    UPGRADE_DIRS
        .lock()
        .map(|dirs| dirs.clone())
        .unwrap_or_default()
}

/// Every document of every package as an MCP resource.
pub(crate) fn resources_snapshot(dirs: &[std::path::PathBuf]) -> Vec<Value> {
    let mut out = Vec::new();
    for dir in dirs {
        let Ok(manifest) = crate::upgrade::read_manifest(dir) else {
            continue;
        };
        let slug = package_slug(&manifest.package.name);
        for document in &manifest.documents {
            out.push(json!({
                "uri": format!("deps-watch://upgrade/{slug}/{}", document.path),
                "name": document.path,
                "title": format!(
                    "{} {} → {}: {}",
                    manifest.package.name, manifest.range.from, manifest.range.to, document.path
                ),
                "description": format!(
                    "{} upgrade knowledge ({} → {})",
                    manifest.package.name, manifest.range.from, manifest.range.to
                ),
                "mimeType": mime_for(&document.path),
            }));
        }
        if !manifest
            .documents
            .iter()
            .any(|document| document.path == SPEC_FILE)
            && spec_resource_is_readable(dir)
        {
            out.push(json!({
                "uri": format!("deps-watch://upgrade/{slug}/{SPEC_FILE}"),
                "name": SPEC_FILE,
                "title": format!(
                    "{} {} → {}: {SPEC_FILE}",
                    manifest.package.name, manifest.range.from, manifest.range.to
                ),
                "description": format!(
                    "Neutral spec that regenerates the {} upgrade package",
                    manifest.package.name
                ),
                "mimeType": "application/json",
            }));
        }
    }
    out
}

/// True when `<dir>/spec.json` exists and resolves inside `dir`, matching what
/// [`read_document`] accepts, so a listed spec resource is always readable.
fn spec_resource_is_readable(dir: &Path) -> bool {
    let Ok(real_dir) = std::fs::canonicalize(dir) else {
        return false;
    };
    let Ok(real) = std::fs::canonicalize(dir.join(SPEC_FILE)) else {
        return false;
    };
    real.is_file() && real.starts_with(&real_dir)
}

/// Store one scan report for `deps-watch://scan/{id}/...` resources, keeping
/// only the most recent [`MAX_STORED_SCANS`] entries.
fn store_scan(id: u64, project: &str, report: &Value) {
    let Ok(mut store) = SCAN_STORE.lock() else {
        return;
    };
    store.push(StoredScan {
        id,
        project: project.to_string(),
        report: report.clone(),
    });
    if store.len() > MAX_STORED_SCANS {
        let drop = store.len() - MAX_STORED_SCANS;
        store.drain(0..drop);
    }
}

/// Resources for the scans still held in memory.
fn scan_resources_snapshot() -> Vec<Value> {
    let Ok(store) = SCAN_STORE.lock() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for scan in store.iter() {
        let StoredScan {
            id,
            project,
            report,
        } = scan;
        out.push(json!({
            "uri": format!("deps-watch://scan/{id}/report"),
            "name": format!("scan-{id}-report"),
            "title": format!("Scan {id}: {project} (report)"),
            "description": "Full dependency report from a recent scan_dependencies call",
            "mimeType": "application/json",
        }));
        out.push(json!({
            "uri": format!("deps-watch://scan/{id}/findings"),
            "name": format!("scan-{id}-findings"),
            "title": format!("Scan {id}: {project} (findings)"),
            "description": "Security findings array from that scan",
            "mimeType": "application/json",
        }));
        if let Some(findings) = report.get("security").and_then(|s| s.as_array()) {
            for (index, finding) in findings.iter().enumerate() {
                let eco = finding
                    .get("ecosystem")
                    .and_then(|x| x.as_str())
                    .unwrap_or("?");
                let name = finding.get("name").and_then(|x| x.as_str()).unwrap_or("?");
                out.push(json!({
                    "uri": format!("deps-watch://scan/{id}/dependency/{index}"),
                    "name": format!("scan-{id}-dep-{index}"),
                    "title": format!("Scan {id}: {eco} {name}"),
                    "description": "One dependency's finding, usage, path and risk",
                    "mimeType": "application/json",
                }));
            }
        }
    }
    out
}

/// Read a `deps-watch://scan/...` resource. `None` means the URI is not a scan
/// resource, so the caller should try the upgrade resources instead.
fn read_scan_resource(uri: &str) -> Option<Result<Value, (i64, String)>> {
    let rest = uri.strip_prefix("deps-watch://scan/")?;
    Some(read_scan_resource_inner(uri, rest))
}

fn read_scan_resource_inner(uri: &str, rest: &str) -> Result<Value, (i64, String)> {
    let (id_text, tail) = rest
        .split_once('/')
        .ok_or_else(|| (-32602, format!("scan resource needs a part: {uri}")))?;
    let id: u64 = id_text
        .parse()
        .map_err(|_| (-32602, format!("bad scan id in {uri}")))?;
    let (kind, argument) = match tail.split_once('/') {
        Some((kind, argument)) => (kind, Some(argument)),
        None => (tail, None),
    };
    let store = SCAN_STORE
        .lock()
        .map_err(|_| (-32603, "scan store is poisoned".to_string()))?;
    let report = store
        .iter()
        .find(|scan| scan.id == id)
        .map(|scan| &scan.report)
        .ok_or_else(|| {
            (
                -32002,
                format!("no scan `{id}`; only the most recent {MAX_STORED_SCANS} scans are kept"),
            )
        })?;
    match kind {
        "report" => Ok(resource_contents(uri, report.clone())),
        "findings" => Ok(resource_contents(
            uri,
            report.get("security").cloned().unwrap_or_else(|| json!([])),
        )),
        "dependency" => {
            let index: usize = argument
                .ok_or_else(|| (-32602, format!("dependency resource needs an index: {uri}")))?
                .parse()
                .map_err(|_| (-32602, format!("bad dependency index in {uri}")))?;
            let finding = report
                .get("security")
                .and_then(|s| s.as_array())
                .and_then(|items| items.get(index))
                .cloned()
                .ok_or_else(|| {
                    (
                        -32002,
                        format!("no security finding at index {index} in scan {id}"),
                    )
                })?;
            Ok(resource_contents(uri, finding))
        }
        other => Err((-32602, format!("unknown scan resource part `{other}`"))),
    }
}

fn resource_contents(uri: &str, value: Value) -> Value {
    json!({
        "contents": [{
            "uri": uri,
            "mimeType": "application/json",
            "text": serde_json::to_string_pretty(&value).unwrap_or_default(),
        }]
    })
}

/// Read one resource: a document listed in the package manifest, or the
/// package's own `spec.json` when it is kept next to the manifest.
pub(crate) fn read_resource(
    dirs: &[std::path::PathBuf],
    uri: &str,
) -> Result<Value, (i64, String)> {
    let rest = uri
        .strip_prefix("deps-watch://upgrade/")
        .ok_or_else(|| (-32602, format!("unsupported resource uri: {uri}")))?;
    let (package, path) = rest
        .split_once('/')
        .ok_or_else(|| (-32602, format!("resource uri needs a document: {uri}")))?;

    for dir in dirs {
        let Ok(manifest) = crate::upgrade::read_manifest(dir) else {
            continue;
        };
        if package_slug(&manifest.package.name) != package {
            continue;
        }
        let relative = match manifest
            .documents
            .iter()
            .find(|document| document.path == path)
        {
            Some(document) => std::path::Path::new(document.path.as_str()),
            None if path == SPEC_FILE && spec_resource_is_readable(dir) => {
                std::path::Path::new(SPEC_FILE)
            }
            None => {
                return Err((
                    -32602,
                    format!(
                        "`{path}` is not listed in the {} manifest",
                        manifest.package.name
                    ),
                ));
            }
        };
        if relative.is_absolute()
            || relative
                .components()
                .any(|part| matches!(part, std::path::Component::ParentDir))
        {
            return Err((-32602, format!("unsafe document path `{path}`")));
        }
        let text = read_document(dir, relative, MAX_RESOURCE_BYTES).map_err(|e| (-32603, e))?;
        return Ok(json!({
            "contents": [{ "uri": uri, "mimeType": mime_for(path), "text": text }]
        }));
    }

    Err((
        -32002,
        format!("no upgrade package `{package}` is configured"),
    ))
}

/// Read one package document, refusing to leave the package directory (via a
/// symlink) and refusing to load more than `cap` bytes into memory.
fn read_document(dir: &Path, relative: &Path, cap: usize) -> Result<String, String> {
    let file = dir.join(relative);
    let real_dir = std::fs::canonicalize(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let real = std::fs::canonicalize(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    if !real.starts_with(&real_dir) {
        return Err(format!(
            "`{}` escapes the package directory",
            relative.display()
        ));
    }
    let handle = std::fs::File::open(&real).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut bytes = Vec::new();
    handle
        .take(cap as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{}: {e}", file.display()))?;
    if bytes.len() > cap {
        return Err(format!(
            "`{}` is larger than {cap} bytes",
            relative.display()
        ));
    }
    String::from_utf8(bytes).map_err(|_| format!("`{}` is not valid UTF-8", relative.display()))
}

/// A uri-safe form of a package name.
fn package_slug(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for character in name.chars() {
        if character.is_ascii_alphanumeric() {
            out.push(character.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "upgrade".to_string()
    } else {
        out
    }
}

fn mime_for(path: &str) -> &'static str {
    if path.ends_with(".md") {
        "text/markdown"
    } else if path.ends_with(".json") {
        "application/json"
    } else {
        "text/plain"
    }
}

#[cfg(test)]
fn call_tool(params: Option<&Value>) -> Value {
    call_tool_with(params, None)
}

/// Build `scan::Options` from `tools/call` arguments, sharing the flag parsing
/// between `scan_dependencies` and `portfolio_scan`.
fn scan_options_from_args(
    args: &Value,
    params: &Value,
    control: Option<&Control>,
) -> scan::Options {
    let flag = |name: &str| args.get(name).and_then(|x| x.as_bool()).unwrap_or(false);
    let deny_license: Vec<String> = args
        .get("deny_license")
        .and_then(|x| x.as_str())
        .map(|list| {
            list.split(',')
                .map(str::trim)
                .filter(|token| !token.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    let allow_license: Vec<String> = args
        .get("allow_license")
        .and_then(|x| x.as_str())
        .map(|list| {
            list.split(',')
                .map(str::trim)
                .filter(|token| !token.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    let timeout_secs = args.get("timeout_secs").and_then(|x| x.as_u64());
    let deadline = args
        .get("max_time_secs")
        .and_then(|x| x.as_u64())
        .filter(|s| *s > 0)
        .map(|s| Instant::now() + Duration::from_secs(s));
    // Progress token, when the client asked for progress on this call.
    let progress_token = params
        .get("_meta")
        .and_then(|m| m.get("progressToken"))
        .cloned();
    scan::Options {
        changelogs: flag("include_changelogs"),
        security: flag("include_security"),
        transitive: flag("include_transitive"),
        quiet: true,
        deadline,
        timeout_secs,
        usage: flag("include_usage"),
        audit: flag("include_audit"),
        production_only: flag("production_only"),
        respect_dependabot: flag("respect_dependabot"),
        deny_license,
        allow_license,
        epss: flag("epss"),
        cancel: control.map(|c| Arc::clone(&c.cancel)),
        progress: control.and_then(|c| {
            progress_token
                .as_ref()
                .map(|token| progress_reporter(Arc::clone(&c.out), token.clone()))
        }),
    }
}

fn call_tool_with(params: Option<&Value>, control: Option<&Control>) -> Value {
    let params = params.cloned().unwrap_or_else(|| json!({}));
    let Some(name) = params.get("name").and_then(|n| n.as_str()) else {
        return json!({ "content": [{ "type": "text", "text": "missing tool name" }], "isError": true });
    };
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    match name {
        "scan_dependencies" => {
            let Some(project) = args.get("project").and_then(|p| p.as_str()) else {
                return json!({ "content": [{ "type": "text", "text": "missing project argument" }], "isError": true });
            };
            let opts = scan_options_from_args(&args, &params, control);
            // Same invariant as the CLI: `--audit` implies OSV advisories.
            let with_security = opts.security_enabled();
            let report = scan::run(Path::new(project), &opts);
            crate::cache::save();
            crate::changelog::save();
            crate::http_cache::save();
            let mut value = scan::to_json(&report);
            // A cancelled call returns its partial report, clearly marked so a
            // client never mistakes it for a complete scan.
            let was_cancelled = control
                .map(|c| c.cancel.load(Ordering::Relaxed))
                .unwrap_or(false);
            if was_cancelled && let Some(obj) = value.as_object_mut() {
                obj.insert("cancelled".to_string(), Value::Bool(true));
            }

            // Waivers: suppress from the delta and expose the summary.
            let active_waivers = args
                .get("waivers")
                .and_then(|x| x.as_str())
                .and_then(|path| crate::waivers::Waivers::load(Path::new(path)).ok())
                .map(|waivers| {
                    let (active, expired) = waivers.active(&crate::waivers::Waivers::today());
                    let findings = crate::delta::findings(&report);
                    let block = waivers.report_json(&active, &expired, &findings);
                    if let Some(obj) = value.as_object_mut() {
                        obj.insert("waivers".to_string(), block);
                    }
                    active
                })
                .unwrap_or_default();
            let delta_report = if active_waivers.is_empty() {
                report.clone()
            } else {
                crate::waivers::filter_report(&report, &active_waivers)
            };

            // Baseline delta.
            let mut delta_typed: Option<crate::delta::Delta> = None;
            if let Some(path) = args.get("baseline").and_then(|x| x.as_str())
                && let Ok(text) = std::fs::read_to_string(path)
                && let Ok(raw) = serde_json::from_str::<Value>(&text)
                && let Some(base) = scan::report_from_json(&raw)
            {
                let delta = crate::delta::diff(&base, &delta_report);
                if let Some(obj) = value.as_object_mut() {
                    obj.insert("delta".to_string(), delta.to_json());
                }
                delta_typed = Some(delta);
            }

            // Aging, persisted in the caller-provided state file.
            let mut aging_typed: Option<Value> = None;
            let adaptive = args
                .get("adaptive_aging")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            if let Some(path) = args.get("state").and_then(|x| x.as_str()) {
                let fixed_days = args.get("max_age_days").and_then(|x| x.as_u64());
                if fixed_days.is_some() || adaptive {
                    let _guard = STATE_LOCK.lock().unwrap();
                    let _lock = match crate::state::Lock::acquire(Path::new(path)) {
                        Ok(lock) => Some(lock),
                        Err(e) => {
                            eprintln!("warning: {e}; continuing without a lock");
                            None
                        }
                    };
                    let mut state =
                        crate::state::State::load(Path::new(path), crate::state::DEFAULT_TTL_SECS);
                    let findings = crate::delta::findings(&report);
                    let items: Vec<(String, Option<String>)> = findings
                        .iter()
                        .map(|f| (f.fingerprint.clone(), f.severity.clone()))
                        .collect();
                    let now = crate::state::now_secs();
                    let complete =
                        with_security && report.security_errors == 0 && !report.timed_out;
                    let project_key = report.project.clone();
                    let seen =
                        state.touch_project_with_severities(&project_key, &items, now, complete);
                    let learned = state.cadence_days(&project_key);
                    let learned_by_severity = state.severity_cadences(&project_key);
                    let _ = state.save();
                    let effective = if adaptive {
                        match learned {
                            Some((days, _)) => Some((days, "adaptive")),
                            None => fixed_days.map(|days| (days, "fixed")),
                        }
                    } else {
                        fixed_days.map(|days| (days, "fixed"))
                    };
                    if let Some((base_days, source)) = effective {
                        let per_severity: std::collections::BTreeMap<&str, u64> = if adaptive {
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
                                .map(|s| crate::state::State::severity_bucket(Some(s)))
                                .and_then(|bucket| per_severity.get(bucket.as_str()).copied())
                                .unwrap_or(base_days);
                            if age_days >= threshold {
                                aged.push(json!({
                                    "fingerprint": finding.fingerprint,
                                    "package": finding.package,
                                    "advisory": finding.advisory,
                                    "age_days": age_days,
                                    "severity": finding.severity,
                                    "threshold_days": threshold,
                                }));
                            }
                        }
                        let mut doc =
                            json!({ "max_age_days": base_days, "source": source, "aged": aged });
                        if adaptive
                            && source == "adaptive"
                            && let Some((learned_days, samples)) = learned
                        {
                            doc["learned_days"] = json!(learned_days);
                            doc["samples"] = json!(samples);
                        }
                        if !learned_by_severity.is_empty() {
                            doc["by_severity"] = json!(
                                learned_by_severity
                                    .iter()
                                    .map(|(severity, days, samples)| json!({
                                        "severity": severity,
                                        "days": days,
                                        "samples": samples,
                                    }))
                                    .collect::<Vec<_>>()
                            );
                        }
                        if let Some(obj) = value.as_object_mut() {
                            obj.insert("aging".to_string(), doc.clone());
                        }
                        aging_typed = Some(doc);
                    }
                }
            }

            // Keep this scan addressable as `deps-watch://scan/{id}/...` resources
            // so a client can re-read the report or one finding without rerunning.
            let scan_id = NEXT_SCAN_ID.fetch_add(1, Ordering::Relaxed);
            if let Some(obj) = value.as_object_mut() {
                obj.insert("scan_id".to_string(), json!(scan_id));
            }
            store_scan(scan_id, project, &value);

            let format = args
                .get("format")
                .and_then(|x| x.as_str())
                .unwrap_or("json")
                .to_ascii_lowercase();
            let text = match format.as_str() {
                "sarif" => serde_json::to_string_pretty(&crate::export::sarif(&report, project))
                    .unwrap_or_default(),
                "cyclonedx" => serde_json::to_string_pretty(&crate::export::cyclonedx(&report))
                    .unwrap_or_default(),
                "html" => crate::export::html(
                    &report,
                    project,
                    delta_typed.as_ref(),
                    aging_typed.as_ref(),
                    &active_waivers,
                ),
                "markdown" | "md" => crate::export::markdown(
                    &report,
                    project,
                    delta_typed.as_ref(),
                    aging_typed.as_ref(),
                    &active_waivers,
                ),
                _ => serde_json::to_string_pretty(&value).unwrap_or_default(),
            };
            // Structured content lets a client read the report without parsing the
            // text block; the text stays for clients that ignore the new field.
            json!({ "content": [{ "type": "text", "text": text }], "structuredContent": value })
        }
        "portfolio_scan" => portfolio_scan_tool(&args, &params, control),
        "dependency_impact" => dependency_impact_tool(&args),
        "upgrade_package" => upgrade_package_tool(&args),
        "upgrade_plan" => upgrade_plan_tool(&args),
        "compare_baseline" => compare_baseline_tool(&args),
        "explain_finding" => explain_finding_tool(&args),
        _ => {
            json!({ "content": [{ "type": "text", "text": format!("unknown tool: {name}") }], "isError": true })
        }
    }
}

/// Read a JSON file into a value, mapping I/O and parse errors to a tool error.
fn read_report(path: &str) -> Result<Value, Value> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| tool_error(format!("cannot read {path}: {e}")))?;
    serde_json::from_str(&text).map_err(|e| tool_error(format!("invalid JSON in {path}: {e}")))
}

/// `portfolio_scan`: scan every project under a directory and aggregate the
/// results (per-project counts, shared deps, outdated union).
fn portfolio_scan_tool(args: &Value, params: &Value, control: Option<&Control>) -> Value {
    let Some(root) = args.get("root").and_then(|p| p.as_str()) else {
        return tool_error("portfolio_scan needs a `root` path".into());
    };
    let root = Path::new(root);
    if let Err(e) = crate::portfolio::validate(root) {
        return tool_error(format!("portfolio_scan: {e}"));
    }
    let opts = scan_options_from_args(args, params, control);
    // `--portfolio` and `--audit` are mutually exclusive in the CLI; keep the same
    // contract here so an aggregate is never presented as a consolidated audit.
    if opts.audit {
        return tool_error("portfolio_scan does not support include_audit".into());
    }
    let entries = crate::portfolio::run(root, &opts, None);
    crate::cache::save();
    crate::changelog::save();
    crate::http_cache::save();
    let mut value = crate::portfolio::to_json(&entries);
    let was_cancelled = control
        .map(|c| c.cancel.load(Ordering::Relaxed))
        .unwrap_or(false);
    if was_cancelled && let Some(obj) = value.as_object_mut() {
        obj.insert("cancelled".to_string(), Value::Bool(true));
    }
    let text = crate::portfolio::to_text(&entries);
    json!({ "content": [{ "type": "text", "text": text }], "structuredContent": value })
}

/// `dependency_impact`: how an upgrade of one dependency ripples through the
/// code — references, touched files, top-level modules and a coarse risk.
fn dependency_impact_tool(args: &Value) -> Value {
    let Some(project) = args.get("project").and_then(|v| v.as_str()) else {
        return tool_error("dependency_impact needs a `project` path".into());
    };
    let Some(package) = args.get("package").and_then(|v| v.as_str()) else {
        return tool_error("dependency_impact needs a `package` name".into());
    };
    let ecosystem = args.get("ecosystem").and_then(|v| v.as_str());
    let bump = args
        .get("bump")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let breaking = args
        .get("breaking")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
        || bump == "major";

    let project_path = Path::new(project);
    let deps = crate::manifest::scan(project_path);
    let dep = deps.iter().find(|d| {
        d.name.eq_ignore_ascii_case(package)
            && ecosystem
                .map(|e| d.ecosystem.eq_ignore_ascii_case(e))
                .unwrap_or(true)
    });
    let Some(dep) = dep else {
        return tool_error(format!(
            "dependency_impact: `{package}` is not a direct dependency of {project}"
        ));
    };

    let supported = crate::usage::supported(dep.ecosystem);
    let scan = crate::usage::scan(project_path, std::slice::from_ref(dep));
    let usage = scan
        .map
        .get(&(dep.ecosystem.to_string(), dep.name.clone()))
        .cloned()
        .unwrap_or_default();
    let impact = crate::usage::Impact::new(&usage, breaking);
    // "Unused" is a verdict only when the ecosystem is matchable and the whole
    // tree was read; otherwise the absence of references proves nothing.
    let unused = if supported && scan.complete {
        Value::Bool(usage.is_unused())
    } else {
        Value::Null
    };
    let value = json!({
        "project": project,
        "ecosystem": dep.ecosystem,
        "package": dep.name,
        "current": dep.current,
        "supported": supported,
        "complete": scan.complete,
        "skipped_files": scan.skipped,
        "references": usage.references,
        "files": usage.files,
        "modules": impact.modules,
        "risk": impact.risk,
        "unused": unused,
    });
    match serde_json::to_string_pretty(&value) {
        Ok(text) => {
            json!({ "content": [{ "type": "text", "text": text }], "structuredContent": value })
        }
        Err(e) => tool_error(format!("cannot render impact: {e}")),
    }
}

/// `compare_baseline`: diff two saved reports and return new/fixed/still-open.
fn compare_baseline_tool(args: &Value) -> Value {
    let (Some(current), Some(baseline)) = (
        args.get("current").and_then(|v| v.as_str()),
        args.get("baseline").and_then(|v| v.as_str()),
    ) else {
        return tool_error("compare_baseline needs `current` and `baseline` paths".into());
    };
    let current_value = match read_report(current) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let baseline_value = match read_report(baseline) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (Some(current_report), Some(baseline_report)) = (
        scan::report_from_json(&current_value),
        scan::report_from_json(&baseline_value),
    ) else {
        return tool_error("report JSON is missing required fields".into());
    };
    let delta = crate::delta::diff(&baseline_report, &current_report);
    let value = delta.to_json();
    match serde_json::to_string_pretty(&value) {
        Ok(text) => {
            json!({ "content": [{ "type": "text", "text": text }], "structuredContent": value })
        }
        Err(e) => tool_error(format!("cannot render delta: {e}")),
    }
}

/// `explain_finding`: one package's risk, advisories, usage, path and provenance.
fn explain_finding_tool(args: &Value) -> Value {
    let Some(report_path) = args.get("report").and_then(|v| v.as_str()) else {
        return tool_error("explain_finding needs a `report` path".into());
    };
    let Some(package) = args.get("package").and_then(|v| v.as_str()) else {
        return tool_error("explain_finding needs a `package` name".into());
    };
    let wanted_version = args.get("version").and_then(|v| v.as_str());
    let value = match read_report(report_path) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let Some(report) = scan::report_from_json(&value) else {
        return tool_error("report JSON is missing required fields".into());
    };
    let matches = |name: &str, current: &str| {
        name.eq_ignore_ascii_case(package) && wanted_version.map(|v| current == v).unwrap_or(true)
    };

    let findings: Vec<Value> = report
        .security
        .iter()
        .filter(|f| matches(&f.name, &f.current))
        .map(|f| {
            json!({
                "ecosystem": f.ecosystem,
                "name": f.name,
                "current": f.current,
                "indirect": f.indirect,
                "usage": f.usage.as_ref().map(|u| json!({ "references": u.references, "files": u.files })),
                "path": f.path,
                "paths": f.paths,
                "risk": { "score": f.risk.score, "level": f.risk.level, "factors": f.risk.factors },
                "provenance": f.provenance.as_ref().map(|p| json!({
                    "source": p.source,
                    "checksum": p.checksum,
                    "changed": p.changed,
                })),
                "vulns": f.vulns.iter().map(|v| json!({
                    "id": v.id,
                    "summary": v.summary,
                    "aliases": v.aliases,
                    "severity": v.severity,
                    "fixed": v.fixed,
                    "published": v.published,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();

    let outdated: Vec<Value> = report
        .outdated
        .iter()
        .filter(|o| matches(&o.name, &o.current))
        .map(|o| {
            json!({
                "ecosystem": o.ecosystem,
                "name": o.name,
                "current": o.current,
                "latest": o.latest,
                "bump": o.bump.map(|b| b.as_str()),
                "repo": o.repo,
                "changelog": o.changelog,
            })
        })
        .collect();

    let out = json!({
        "package": package,
        "version": wanted_version,
        "matched": !findings.is_empty() || !outdated.is_empty(),
        "findings": findings,
        "outdated": outdated,
    });
    json!({ "content": [{ "type": "text", "text": serde_json::to_string_pretty(&out).unwrap_or_default() }], "structuredContent": out })
}

/// Render the `deps_digest` prompt: a ready-to-run scenario that tells the
/// agent which scan to run and how to summarize the result.
fn deps_digest_prompt(params: Option<&Value>) -> Result<Value, (i64, String)> {
    let params = params.cloned().unwrap_or_else(|| json!({}));
    match params.get("name").and_then(|n| n.as_str()) {
        Some("deps_digest") => {}
        Some(other) => return Err((-32602, format!("unknown prompt: {other}"))),
        None => return Err((-32602, "prompts/get needs a `name`".to_string())),
    }
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let Some(project) = args.get("project").and_then(|p| p.as_str()) else {
        return Err((-32602, "deps_digest needs a `project` argument".to_string()));
    };
    let project = project.trim();
    let focus = args
        .get("focus")
        .and_then(|f| f.as_str())
        .map(str::trim)
        .unwrap_or("");
    let focus_line = match focus {
        "security" => {
            "Focus on security: rank advisories by risk and name the safest fix for each."
        }
        "updates" => {
            "Focus on updates: rank version bumps and note breaking changes; touch security only when it blocks an upgrade."
        }
        _ => "Cover both available updates and security risk.",
    };
    let text = format!(
        "Produce a dependency digest for `{project}`.\n\n\
         1. Call the `scan_dependencies` tool with project = \"{project}\", include_security = true, \
         include_transitive = true, include_usage = true and include_changelogs = true.\n\
         2. Available updates: group outdated dependencies by bump (patch / minor / major) and \
         distinguish direct from transitive.\n\
         3. Security: list findings ordered by `risk.level` then `risk.score`; show the dependency \
         path, usage and provenance, and mark advisories that have a known fix.\n\
         4. Propose an upgrade order: security-critical fixes first, then low-risk patch/minor bumps, \
         major bumps last with short breaking-change notes.\n\
         5. End with the three most important actions.\n\n{focus_line}"
    );
    Ok(json!({
        "description": "Dependency digest: scan a project and summarize updates and security risk.",
        "messages": [{
            "role": "user",
            "content": { "type": "text", "text": text }
        }]
    }))
}

/// Longest document `upgrade_package` will return in one response.
const MAX_DOCUMENT_BYTES: usize = 1 << 20;

fn tool_error(message: String) -> Value {
    json!({ "content": [{ "type": "text", "text": message }], "isError": true })
}

/// True when the spec a package was built from agrees with its manifest, so a
/// plan derived from the spec describes the same package and range.
///
/// `from`/`to` are compared as exact strings: a package built by `render` always
/// matches, while a hand-edited but semantically equal spec falls back to the
/// skeleton (the safe default).
fn spec_matches_manifest(spec: &crate::upgrade::Spec, manifest: &crate::upgrade::Manifest) -> bool {
    spec.ecosystem == manifest.package.ecosystem
        && spec.name == manifest.package.name
        && spec.kind == manifest.package.kind
        && spec.from == manifest.range.from
        && spec.to == manifest.range.to
}

/// `upgrade_package`: read a rendered package, one document, an ordered plan,
/// and optionally re-hash its files / compare its coverage with the current
/// stable release.
fn upgrade_package_tool(args: &Value) -> Value {
    let dir = args
        .get("dir")
        .and_then(|value| value.as_str())
        .unwrap_or(crate::upgrade::DEFAULT_DIR);
    let path = Path::new(dir);
    let flag = |name: &str| {
        args.get(name)
            .and_then(|value| value.as_bool())
            .unwrap_or(false)
    };

    let manifest = match crate::upgrade::read_manifest(path) {
        Ok(manifest) => manifest,
        Err(e) => return tool_error(format!("upgrade_package: {e}")),
    };

    let mut out = json!({ "manifest": &manifest });

    if let Some(wanted) = args.get("document").and_then(|value| value.as_str()) {
        let Some(document) = manifest
            .documents
            .iter()
            .find(|document| document.path == wanted)
        else {
            return tool_error(format!(
                "upgrade_package: no document `{wanted}` in the manifest"
            ));
        };
        let relative = Path::new(&document.path);
        if relative.is_absolute()
            || relative
                .components()
                .any(|part| matches!(part, std::path::Component::ParentDir))
        {
            return tool_error(format!(
                "upgrade_package: unsafe document path `{}`",
                document.path
            ));
        }
        let text = match read_document(path, relative, MAX_DOCUMENT_BYTES) {
            Ok(text) => text,
            Err(e) => return tool_error(format!("upgrade_package: {e}")),
        };
        out["document"] = json!({ "path": document.path, "text": text });
    }

    if flag("plan") {
        let embedded = path.join(SPEC_FILE);
        let mut plan_note = None;
        let plan = if embedded.is_file() {
            match crate::upgrade::load(&embedded) {
                Ok(spec) if spec_matches_manifest(&spec, &manifest) => crate::upgrade::plan(&spec),
                Ok(_) => {
                    plan_note = Some(format!(
                        "{SPEC_FILE} does not match the manifest; using a manifest-only plan"
                    ));
                    crate::upgrade::plan_from_manifest(&manifest)
                }
                Err(e) => {
                    plan_note = Some(format!(
                        "{SPEC_FILE} is unreadable ({e}); using a manifest-only plan"
                    ));
                    crate::upgrade::plan_from_manifest(&manifest)
                }
            }
        } else {
            crate::upgrade::plan_from_manifest(&manifest)
        };
        out["plan"] = serde_json::to_value(&plan).unwrap_or(Value::Null);
        if let Some(note) = plan_note {
            out["plan_note"] = json!(note);
        }
    }

    if flag("verify") || flag("drift") {
        let current = if flag("drift") {
            match crate::upgrade::current_stable(
                &manifest.package.ecosystem,
                None,
                flag("offline"),
                false,
                true,
            ) {
                Ok(stable) => stable,
                Err(e) => return tool_error(format!("upgrade_package: {e}")),
            }
        } else {
            None
        };
        let report = match crate::upgrade::check(path, current.as_deref()) {
            Ok(report) => report,
            Err(e) => return tool_error(format!("upgrade_package: {e}")),
        };
        out["check"] = json!(report);
    }

    json!({ "content": [{ "type": "text", "text": serde_json::to_string_pretty(&out).unwrap_or_default() }] })
}

/// Read a rendered package, or turn a spec (or package) into an ordered plan.
///
/// `spec` loads a neutral spec JSON and produces the full plan; `dir` reads
/// `<dir>/spec.json` when present, else falls back to a manifest-only skeleton.
/// An optional `project` adds where the project itself currently pins the
/// version, so the caller can see if the plan starts where they actually are.
/// Everything is computed locally; no network access.
fn upgrade_plan_tool(args: &Value) -> Value {
    let (plan, plan_note) = if let Some(spec) = args.get("spec").and_then(|value| value.as_str()) {
        match crate::upgrade::load(Path::new(spec)) {
            Ok(spec) => (crate::upgrade::plan(&spec), None),
            Err(e) => return tool_error(format!("upgrade_plan: {e}")),
        }
    } else if let Some(dir) = args.get("dir").and_then(|value| value.as_str()) {
        let path = Path::new(dir);
        let manifest = match crate::upgrade::read_manifest(path) {
            Ok(manifest) => manifest,
            Err(e) => return tool_error(format!("upgrade_plan: {e}")),
        };
        let embedded = path.join(SPEC_FILE);
        if embedded.is_file() {
            match crate::upgrade::load(&embedded) {
                Ok(spec) if spec_matches_manifest(&spec, &manifest) => {
                    (crate::upgrade::plan(&spec), None)
                }
                Ok(_) => (
                    crate::upgrade::plan_from_manifest(&manifest),
                    Some(format!(
                        "{SPEC_FILE} does not match the manifest; using a manifest-only plan"
                    )),
                ),
                Err(e) => (
                    crate::upgrade::plan_from_manifest(&manifest),
                    Some(format!(
                        "{SPEC_FILE} is unreadable ({e}); using a manifest-only plan"
                    )),
                ),
            }
        } else {
            (crate::upgrade::plan_from_manifest(&manifest), None)
        }
    } else {
        return tool_error(
            "upgrade_plan: provide `spec` (a spec JSON) or `dir` (a package directory)".to_string(),
        );
    };

    let mut value = serde_json::to_value(&plan).unwrap_or(Value::Null);
    if let Some(note) = plan_note {
        value["plan_note"] = json!(note);
    }
    if let Some(project) = args.get("project").and_then(|value| value.as_str()) {
        let root = Path::new(project);
        let detected = match plan.package.kind {
            crate::upgrade::Kind::Library => {
                crate::pin::detect_package(root, &plan.package.ecosystem, &plan.package.name)
            }
            _ => crate::pin::detect(root, &plan.package.ecosystem),
        };
        value["project"] = match detected {
            Some(pin) => json!({
                "current": pin.version,
                "manifest": pin.manifest,
                "matches_from": crate::pin::same_base(&pin.version, &plan.range.from),
            }),
            None => json!({
                "current": Value::Null,
                "matches_from": false,
                "note": match plan.package.kind {
                    crate::upgrade::Kind::Library =>
                        "no matching dependency found in the project manifests",
                    _ => "no pinned version found for this ecosystem in the project",
                },
            }),
        };
    }

    let text = serde_json::to_string_pretty(&value).unwrap_or_default();
    json!({ "content": [{ "type": "text", "text": text }] })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_project(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("deps-watch-mcp-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        dir
    }

    #[test]
    fn progress_notification_has_the_mcp_shape() {
        let n = progress_notification(&json!("tok"), "lookups", 3, 10);
        assert_eq!(n["jsonrpc"], "2.0");
        assert_eq!(n["method"], "notifications/progress");
        assert_eq!(n["params"]["progressToken"], "tok");
        assert_eq!(n["params"]["progress"], 3);
        assert_eq!(n["params"]["total"], 10);
        assert_eq!(n["params"]["message"], "lookups");
    }

    #[test]
    fn cancelled_scan_returns_a_partial_report() {
        let dir = temp_project("cancel");
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
             [dependencies]\nserde = \"1\"\n",
        )
        .unwrap();
        let cancel = Arc::new(AtomicBool::new(true));
        let control = Control {
            cancel: Arc::clone(&cancel),
            out: Arc::new(Mutex::new(std::io::stdout())),
        };
        let params = json!({
            "name": "scan_dependencies",
            "arguments": { "project": dir.to_str().unwrap() }
        });
        let out = call_tool_with(Some(&params), Some(&control));
        let value = &out["structuredContent"];
        assert_eq!(value["cancelled"], true);
        assert_eq!(value["total"].as_u64(), Some(1));
        assert_eq!(value["outdated"].as_array().map(Vec::len), Some(0));
    }

    #[test]
    fn scan_resources_expose_report_and_findings() {
        let dir = temp_project("scan-resources");
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
             [dependencies]\nserde = \"1\"\n",
        )
        .unwrap();
        let control = Control {
            cancel: Arc::new(AtomicBool::new(true)),
            out: Arc::new(Mutex::new(std::io::stdout())),
        };
        let params = json!({
            "name": "scan_dependencies",
            "arguments": { "project": dir.to_str().unwrap() }
        });
        let out = call_tool_with(Some(&params), Some(&control));
        let value = &out["structuredContent"];
        let scan_id = value["scan_id"].as_u64().expect("scan_id on the result");

        let report = read_scan_resource(&format!("deps-watch://scan/{scan_id}/report"))
            .expect("scan uri")
            .expect("report reads");
        let text = report["contents"][0]["text"].as_str().unwrap();
        let parsed: Value = serde_json::from_str(text).unwrap();
        assert_eq!(parsed["scan_id"].as_u64(), Some(scan_id));

        let findings = read_scan_resource(&format!("deps-watch://scan/{scan_id}/findings"))
            .expect("scan uri")
            .expect("findings reads");
        let text = findings["contents"][0]["text"].as_str().unwrap();
        let parsed: Value = serde_json::from_str(text).unwrap();
        assert_eq!(parsed, json!([]));

        // A non-scan URI is left to the upgrade reader; an unknown id is an error.
        assert!(read_scan_resource("deps-watch://upgrade/pkg/SKILL.md").is_none());
        let err = read_scan_resource("deps-watch://scan/9000000/report")
            .expect("scan uri")
            .unwrap_err();
        assert_eq!(err.0, -32002);
    }

    #[test]
    fn resources_list_includes_scan_entries() {
        store_scan(7_000_000, "test-project", &json!({ "security": [] }));
        let response = handle_request("resources/list", json!(1), None);
        let resources = response["result"]["resources"].as_array().unwrap();
        assert!(
            resources.iter().any(|r| r["uri"]
                .as_str()
                .is_some_and(|u| u.starts_with("deps-watch://scan/"))),
            "resources/list should surface stored scans"
        );
    }

    #[test]
    fn tool_reports_waivers_delta_and_aging() {
        let dir = temp_project("all");
        let baseline = scan::to_json(&scan::run(
            &dir,
            &scan::Options {
                quiet: true,
                ..Default::default()
            },
        ));
        let baseline_path = dir.join("baseline.json");
        std::fs::write(&baseline_path, serde_json::to_string(&baseline).unwrap()).unwrap();
        let waivers_path = dir.join("waivers.toml");
        std::fs::write(
            &waivers_path,
            "[[waiver]]\nfingerprint = \"cargo:x:GHSA-a\"\nexpires = \"2030-01-01\"\n",
        )
        .unwrap();
        let state_path = dir.join("state.json");

        let params = json!({
            "name": "scan_dependencies",
            "arguments": {
                "project": dir.to_str().unwrap(),
                "baseline": baseline_path.to_str().unwrap(),
                "waivers": waivers_path.to_str().unwrap(),
                "max_age_days": 0,
                "state": state_path.to_str().unwrap(),
            }
        });
        let out = call_tool(Some(&params));
        let text = out["content"][0]["text"].as_str().unwrap();
        let value: Value = serde_json::from_str(text).unwrap();
        assert!(value.get("delta").is_some());
        assert!(
            out.get("structuredContent").is_some(),
            "scan result should carry structuredContent"
        );
        assert_eq!(value["waivers"]["active"].as_array().unwrap().len(), 1);
        assert!(value.get("aging").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tool_supports_export_formats() {
        let dir = temp_project("formats");
        let cases = [
            ("html", "<!doctype html>"),
            ("cyclonedx", "\"bomFormat\""),
            ("sarif", "\"version\": \"2.1.0\""),
        ];
        for (format, needle) in cases {
            let params = json!({
                "name": "scan_dependencies",
                "arguments": { "project": dir.to_str().unwrap(), "format": format }
            });
            let out = call_tool(Some(&params));
            let text = out["content"][0]["text"].as_str().unwrap();
            assert!(text.contains(needle), "{format}: {text}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The spec rendered into a package for the upgrade tool tests.
    fn demo_spec() -> Value {
        json!({
            "schema": 1,
            "ecosystem": "rust",
            "name": "demo-toolchain",
            "kind": "toolchain",
            "from": "1.99.0",
            "to": "1.100.0",
            "releases": [{
                "version": "1.100.0",
                "date": "2026-11-12",
                "notes": "## Language\n\n- Things.\n",
                "highlights": ["Raise the pin"]
            }],
            "availability": [{"item": "demo::api", "since": "1.100.0"}]
        })
    }

    /// A small spec, rendered into a package for the upgrade tool tests.
    fn rendered_package(name: &str) -> std::path::PathBuf {
        let dir = temp_project(name).join("pkg");
        let spec: crate::upgrade::Spec = serde_json::from_value(demo_spec()).unwrap();
        crate::upgrade::write(&spec, &dir).unwrap();
        dir
    }

    #[test]
    fn upgrade_tool_lists_and_serves_a_package() {
        let listed = handle_request("tools/list", json!(1), None);
        let tools = listed["result"]["tools"].as_array().unwrap();
        assert!(
            tools.iter().any(|tool| tool["name"] == "upgrade_package"),
            "{listed}"
        );

        let dir = rendered_package("upgrade-serve");
        let params = json!({
            "name": "upgrade_package",
            "arguments": {
                "dir": dir.to_str().unwrap(),
                "document": "SKILL.md",
                "verify": true,
            }
        });
        let out = call_tool(Some(&params));
        assert!(out.get("isError").is_none(), "{out}");
        let value: Value =
            serde_json::from_str(out["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(value["manifest"]["package"]["name"], "demo-toolchain");
        assert_eq!(value["document"]["path"], "SKILL.md");
        assert!(
            value["document"]["text"]
                .as_str()
                .unwrap()
                .contains("# demo-toolchain: 1.99.0 → 1.100.0"),
            "{value}"
        );
        assert_eq!(value["check"]["drift"], false);
        assert_eq!(value["check"]["documents"]["checked"], 4);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn upgrade_tool_attaches_a_plan_when_asked() {
        let dir = rendered_package("upgrade-plan");
        let params = json!({
            "name": "upgrade_package",
            "arguments": { "dir": dir.to_str().unwrap(), "plan": true }
        });
        let out = call_tool(Some(&params));
        assert!(out.get("isError").is_none(), "{out}");
        let value: Value =
            serde_json::from_str(out["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(value["plan"]["schema"], crate::upgrade::PLAN_SCHEMA_VERSION);
        assert_eq!(value["plan"]["detail"], "manifest");
        assert_eq!(value["plan"]["range"]["from"], "1.99.0");
        assert_eq!(value["plan"]["steps"][0]["version"], "1.100.0");

        // A stored spec turns the skeleton into the full plan in the same call.
        std::fs::write(
            dir.join("spec.json"),
            serde_json::to_string_pretty(&demo_spec()).unwrap(),
        )
        .unwrap();
        let out = call_tool(Some(&params));
        let value: Value =
            serde_json::from_str(out["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(value["plan"]["detail"], "spec");
        assert_eq!(
            value["plan"]["steps"][0]["actions"],
            json!(["Raise the pin"])
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn upgrade_tool_falls_back_when_the_spec_disagrees() {
        let dir = rendered_package("upgrade-stale-spec");
        let params = json!({
            "name": "upgrade_package",
            "arguments": { "dir": dir.to_str().unwrap(), "plan": true }
        });

        // A spec from another range must not override the manifest's plan.
        let mut spec = demo_spec();
        spec["to"] = json!("2.0.0");
        std::fs::write(
            dir.join("spec.json"),
            serde_json::to_string_pretty(&spec).unwrap(),
        )
        .unwrap();
        let out = call_tool(Some(&params));
        assert!(out.get("isError").is_none(), "{out}");
        let value: Value =
            serde_json::from_str(out["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(value["plan"]["detail"], "manifest");
        assert!(
            value["plan_note"]
                .as_str()
                .unwrap()
                .contains("does not match"),
            "{value}"
        );

        // A corrupt spec degrades to the skeleton instead of failing the call.
        std::fs::write(dir.join("spec.json"), "{ not json").unwrap();
        let out = call_tool(Some(&params));
        assert!(out.get("isError").is_none(), "{out}");
        let value: Value =
            serde_json::from_str(out["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(value["plan"]["detail"], "manifest");
        assert!(
            value["plan_note"].as_str().unwrap().contains("unreadable"),
            "{value}"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn upgrade_tool_rejects_unknown_documents() {
        let dir = rendered_package("upgrade-unknown");
        let params = json!({
            "name": "upgrade_package",
            "arguments": { "dir": dir.to_str().unwrap(), "document": "../escape.md" }
        });
        let out = call_tool(Some(&params));
        assert_eq!(out["isError"], true, "{out}");
        assert!(
            out["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("no document"),
            "{out}"
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn resources_list_and_read_a_package() {
        let dir = rendered_package("upgrade-resources");
        let dirs = vec![dir.clone()];

        let resources = resources_snapshot(&dirs);
        assert_eq!(resources.len(), 4, "{}", Value::Array(resources.clone()));
        let skill = resources
            .iter()
            .find(|resource| resource["name"] == "SKILL.md")
            .expect("SKILL.md is listed");
        assert_eq!(skill["uri"], "deps-watch://upgrade/demo-toolchain/SKILL.md");
        assert_eq!(skill["mimeType"], "text/markdown");

        let uri = skill["uri"].as_str().unwrap();
        let read = read_resource(&dirs, uri).unwrap();
        assert_eq!(read["contents"][0]["uri"], uri);
        assert!(
            read["contents"][0]["text"]
                .as_str()
                .unwrap()
                .contains("# demo-toolchain: 1.99.0 → 1.100.0")
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn resources_serve_the_package_spec_when_present() {
        let dir = rendered_package("upgrade-spec-resource");
        let dirs = vec![dir.clone()];

        // A rendered package carries only its documents until a spec is kept.
        assert_eq!(resources_snapshot(&dirs).len(), 4);
        let missing =
            read_resource(&dirs, "deps-watch://upgrade/demo-toolchain/spec.json").unwrap_err();
        assert_eq!(missing.0, -32602);
        assert!(missing.1.contains("not listed"), "{}", missing.1);

        std::fs::write(
            dir.join("spec.json"),
            format!("{}\n", serde_json::to_string_pretty(&demo_spec()).unwrap()),
        )
        .unwrap();

        let resources = resources_snapshot(&dirs);
        assert_eq!(resources.len(), 5, "{}", Value::Array(resources.clone()));
        let listed = resources
            .iter()
            .find(|resource| resource["name"] == "spec.json")
            .expect("spec.json is listed");
        assert_eq!(
            listed["uri"],
            "deps-watch://upgrade/demo-toolchain/spec.json"
        );
        assert_eq!(listed["mimeType"], "application/json");

        let uri = listed["uri"].as_str().unwrap();
        let read = read_resource(&dirs, uri).unwrap();
        assert_eq!(read["contents"][0]["uri"], uri);
        assert_eq!(read["contents"][0]["mimeType"], "application/json");
        let text: Value =
            serde_json::from_str(read["contents"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(text["name"], "demo-toolchain");

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn resources_reject_unknown_uris_and_documents() {
        let dir = rendered_package("upgrade-resources-bad");
        let dirs = vec![dir.clone()];

        let unknown_scheme = read_resource(&dirs, "https://example.com/x").unwrap_err();
        assert_eq!(unknown_scheme.0, -32602);

        let unknown_doc =
            read_resource(&dirs, "deps-watch://upgrade/demo-toolchain/nope.md").unwrap_err();
        assert_eq!(unknown_doc.0, -32602);
        assert!(unknown_doc.1.contains("not listed"), "{}", unknown_doc.1);

        // A package that is not configured, and no dirs at all.
        assert_eq!(
            read_resource(&dirs, "deps-watch://upgrade/other/SKILL.md")
                .unwrap_err()
                .0,
            -32002
        );
        assert!(resources_snapshot(&[]).is_empty());
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn initialize_advertises_tools_and_resources() {
        let reply = handle_request("initialize", json!(1), None);
        assert_eq!(reply["result"]["capabilities"]["tools"], json!({}));
        assert_eq!(reply["result"]["capabilities"]["resources"], json!({}));
        assert_eq!(reply["result"]["capabilities"]["prompts"], json!({}));

        // No packages configured: an empty list, not an error.
        let listed = handle_request("resources/list", json!(2), None);
        assert!(listed["result"]["resources"].is_array());

        let missing = handle_request("resources/read", json!(3), None);
        assert_eq!(missing["error"]["code"], -32602);
    }

    #[test]
    fn deps_digest_prompt_lists_and_renders() {
        let listed = handle_request("prompts/list", json!(1), None);
        let prompts = listed["result"]["prompts"].as_array().unwrap();
        assert_eq!(prompts.len(), 1);
        assert_eq!(prompts[0]["name"], "deps_digest");
        assert_eq!(prompts[0]["arguments"][0]["name"], "project");

        let get = handle_request(
            "prompts/get",
            json!(2),
            Some(&json!({
                "name": "deps_digest",
                "arguments": { "project": "/tmp/demo", "focus": "security" }
            })),
        );
        let text = get["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap();
        assert!(text.contains("/tmp/demo"), "{text}");
        assert!(text.contains("Focus on security"), "{text}");

        let no_project = handle_request(
            "prompts/get",
            json!(3),
            Some(&json!({ "name": "deps_digest", "arguments": {} })),
        );
        assert_eq!(no_project["error"]["code"], -32602);
        let unknown = handle_request("prompts/get", json!(4), Some(&json!({ "name": "nope" })));
        assert_eq!(unknown["error"]["code"], -32602);
    }

    #[test]
    fn report_tools_compare_and_explain() {
        let dir = temp_project("report-tools");
        let listed = handle_request("tools/list", json!(0), None);
        let names: Vec<&str> = listed["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert!(
            names.contains(&"compare_baseline") && names.contains(&"explain_finding"),
            "{names:?}"
        );
        let current = json!({
            "project": "/demo",
            "total": 1,
            "errors": 0, "lookup_errors": [], "security_errors": 0,
            "unused": [],
            "outdated": [{
                "ecosystem": "cargo",
                "name": "h2",
                "current": "0.3.0",
                "latest": "0.4.0",
                "bump": "major"
            }],
            "security": [{
                "ecosystem": "cargo",
                "name": "h2",
                "current": "0.3.0",
                "indirect": true,
                "usage": null,
                "path": ["reqwest", "h2"],
                "risk": { "score": 65, "level": "high", "factors": ["critical severity (+40)"] },
                "provenance": { "source": "crates.io", "checksum": null, "changed": false },
                "vulns": [{
                    "id": "RUSTSEC-1",
                    "summary": "test advisory",
                    "aliases": ["CVE-1"],
                    "severity": "critical",
                    "fixed": "0.3.1",
                    "published": "2024-01-01T00:00:00Z"
                }]
            }]
        });
        let baseline = json!({
            "project": "/demo",
            "total": 0,
            "errors": 0, "lookup_errors": [], "security_errors": 0,
            "unused": [],
            "outdated": [],
            "security": []
        });
        let current_path = dir.join("current.json");
        let baseline_path = dir.join("baseline.json");
        std::fs::write(&current_path, serde_json::to_string(&current).unwrap()).unwrap();
        std::fs::write(&baseline_path, serde_json::to_string(&baseline).unwrap()).unwrap();

        let delta = call_tool(Some(&json!({
            "name": "compare_baseline",
            "arguments": {
                "current": current_path.to_str().unwrap(),
                "baseline": baseline_path.to_str().unwrap()
            }
        })));
        let text = delta["content"][0]["text"].as_str().unwrap();
        let value: Value = serde_json::from_str(text).unwrap();
        assert_eq!(value["new"].as_array().unwrap().len(), 1, "{value}");
        assert_eq!(value["still_open"].as_array().unwrap().len(), 0, "{value}");
        assert_eq!(
            delta["structuredContent"]["new"].as_array().unwrap().len(),
            1,
            "{delta}"
        );

        let explained = call_tool(Some(&json!({
            "name": "explain_finding",
            "arguments": { "report": current_path.to_str().unwrap(), "package": "h2" }
        })));
        let text = explained["content"][0]["text"].as_str().unwrap();
        let value: Value = serde_json::from_str(text).unwrap();
        assert_eq!(value["matched"], true, "{value}");
        assert_eq!(value["findings"][0]["risk"]["level"], "high");
        assert_eq!(value["findings"][0]["vulns"][0]["fixed"], "0.3.1");
        assert_eq!(value["findings"][0]["path"][1], "h2");
        assert_eq!(value["outdated"][0]["latest"], "0.4.0");
        assert_eq!(
            explained["structuredContent"]["matched"], true,
            "{explained}"
        );

        // Unknown package: a clean, non-error answer with matched=false.
        let none = call_tool(Some(&json!({
            "name": "explain_finding",
            "arguments": { "report": current_path.to_str().unwrap(), "package": "absent" }
        })));
        let text = none["content"][0]["text"].as_str().unwrap();
        let value: Value = serde_json::from_str(text).unwrap();
        assert_eq!(value["matched"], false, "{value}");

        // A missing argument is a tool error, not a panic.
        let bad = call_tool(Some(
            &json!({ "name": "compare_baseline", "arguments": {} }),
        ));
        assert_eq!(bad["isError"], true, "{bad}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upgrade_tool_reports_a_missing_package() {
        let params = json!({
            "name": "upgrade_package",
            "arguments": { "dir": "target/definitely-not-a-package" }
        });
        let out = call_tool(Some(&params));
        assert_eq!(out["isError"], true, "{out}");
    }

    #[test]
    fn upgrade_plan_from_a_spec_is_ordered() {
        let dir = temp_project("plan-spec");
        let spec_path = dir.join("spec.json");
        std::fs::write(
            &spec_path,
            serde_json::to_string(&json!({
                "schema": 1,
                "ecosystem": "rust",
                "name": "demo-toolchain",
                "kind": "toolchain",
                "from": "1.98.0",
                "to": "1.100.0",
                "releases": [
                    { "version": "1.100.0", "highlights": ["Raise the pin"] },
                    { "version": "1.99.0", "highlights": ["New flag"] }
                ],
                "availability": [{ "item": "demo::api", "since": "1.100.0" }],
                "compatibility": [
                    { "version": "1.99.0", "note": "Lint X is now deny-by-default" }
                ]
            }))
            .unwrap(),
        )
        .unwrap();

        let params = json!({
            "name": "upgrade_plan",
            "arguments": { "spec": spec_path.to_str().unwrap() }
        });
        let out = call_tool(Some(&params));
        assert!(out.get("isError").is_none(), "{out}");
        let plan: Value =
            serde_json::from_str(out["content"][0]["text"].as_str().unwrap()).unwrap();

        assert_eq!(plan["detail"], "spec");
        assert_eq!(plan["references"]["skill"], "SKILL.md");
        let steps = plan["steps"].as_array().unwrap();
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0]["version"], "1.99.0");
        assert_eq!(steps[0]["order"], 1);
        assert_eq!(steps[0]["actions"], json!(["New flag"]));
        assert_eq!(
            steps[0]["breaking"],
            json!(["Lint X is now deny-by-default"])
        );
        assert_eq!(steps[0]["notes"], "references/versions/1.99.0.md");
        assert_eq!(steps[1]["version"], "1.100.0");
        assert_eq!(steps[1]["order"], 2);
        assert_eq!(steps[1]["actions"], json!(["Raise the pin"]));
        assert_eq!(steps[1]["available"][0]["item"], "demo::api");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upgrade_plan_from_a_package_is_a_skeleton() {
        let dir = rendered_package("plan-package");
        let params = json!({
            "name": "upgrade_plan",
            "arguments": { "dir": dir.to_str().unwrap() }
        });
        let out = call_tool(Some(&params));
        assert!(out.get("isError").is_none(), "{out}");
        let plan: Value =
            serde_json::from_str(out["content"][0]["text"].as_str().unwrap()).unwrap();

        assert_eq!(plan["detail"], "manifest");
        assert!(plan["note"].is_string());
        let steps = plan["steps"].as_array().unwrap();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0]["version"], "1.100.0");
        assert_eq!(steps[0]["order"], 1);
        assert_eq!(steps[0]["notes"], "references/versions/1.100.0.md");
        assert_eq!(plan["package"]["name"], "demo-toolchain");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn upgrade_plan_dir_falls_back_when_the_spec_disagrees() {
        let dir = rendered_package("plan-stale-spec");
        let params = json!({
            "name": "upgrade_plan",
            "arguments": { "dir": dir.to_str().unwrap() }
        });

        // A spec from another range must not override the manifest's plan.
        let mut spec = demo_spec();
        spec["to"] = json!("2.0.0");
        std::fs::write(
            dir.join("spec.json"),
            serde_json::to_string_pretty(&spec).unwrap(),
        )
        .unwrap();
        let out = call_tool(Some(&params));
        assert!(out.get("isError").is_none(), "{out}");
        let plan: Value =
            serde_json::from_str(out["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(plan["detail"], "manifest");
        assert!(
            plan["plan_note"]
                .as_str()
                .unwrap()
                .contains("does not match"),
            "{plan}"
        );

        // A corrupt spec degrades to the skeleton instead of failing the call.
        std::fs::write(dir.join("spec.json"), "{ not json").unwrap();
        let out = call_tool(Some(&params));
        assert!(out.get("isError").is_none(), "{out}");
        let plan: Value =
            serde_json::from_str(out["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(plan["detail"], "manifest");
        assert!(
            plan["plan_note"].as_str().unwrap().contains("unreadable"),
            "{plan}"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn spec_resource_is_readable_requires_a_file_in_the_package() {
        let dir = temp_project("spec-readable").join("pkg");
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!spec_resource_is_readable(&dir));
        std::fs::write(dir.join(SPEC_FILE), "{}").unwrap();
        assert!(spec_resource_is_readable(&dir));
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn upgrade_plan_reports_the_project_pin() {
        let dir = temp_project("plan-project");
        // A Rust project pinned at 1.99.0, plus a package built for 1.99.0 → 1.100.0.
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nrust-version = \"1.99.0\"\n",
        )
        .unwrap();
        let spec_path = dir.join("spec.json");
        std::fs::write(
            &spec_path,
            serde_json::to_string(&json!({
                "schema": 1,
                "ecosystem": "rust",
                "name": "rust",
                "kind": "toolchain",
                "from": "1.99.0",
                "to": "1.100.0",
                "releases": [{ "version": "1.100.0" }]
            }))
            .unwrap(),
        )
        .unwrap();

        let params = json!({
            "name": "upgrade_plan",
            "arguments": {
                "spec": spec_path.to_str().unwrap(),
                "project": dir.to_str().unwrap()
            }
        });
        let out = call_tool(Some(&params));
        assert!(out.get("isError").is_none(), "{out}");
        let plan: Value =
            serde_json::from_str(out["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(plan["schema"], crate::upgrade::PLAN_SCHEMA_VERSION);
        assert_eq!(plan["project"]["current"], "1.99.0");
        assert_eq!(plan["project"]["manifest"], "Cargo.toml");
        assert_eq!(plan["project"]["matches_from"], true);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upgrade_plan_pins_a_library_from_the_project() {
        let dir = temp_project("plan-library");
        std::fs::write(
            dir.join("package.json"),
            "{\"dependencies\":{\"react\":\"18.2.0\"}}",
        )
        .unwrap();
        let spec_path = dir.join("library-spec.json");
        std::fs::write(
            &spec_path,
            serde_json::to_string(&json!({
                "schema": 1,
                "ecosystem": "node",
                "name": "react",
                "kind": "library",
                "from": "18.2.0",
                "to": "19.0.0",
                "releases": [{ "version": "19.0.0" }]
            }))
            .unwrap(),
        )
        .unwrap();

        let params = json!({
            "name": "upgrade_plan",
            "arguments": {
                "spec": spec_path.to_str().unwrap(),
                "project": dir.to_str().unwrap()
            }
        });
        let out = call_tool(Some(&params));
        assert!(out.get("isError").is_none(), "{out}");
        let plan: Value =
            serde_json::from_str(out["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(plan["project"]["current"], "18.2.0");
        assert_eq!(plan["project"]["manifest"], "package.json");
        assert_eq!(plan["project"]["matches_from"], true);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upgrade_plan_requires_an_input() {
        let out = call_tool(Some(&json!({ "name": "upgrade_plan", "arguments": {} })));
        assert_eq!(out["isError"], true, "{out}");
        assert!(
            out["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("provide `spec`"),
            "{out}"
        );
    }

    #[test]
    fn read_document_caps_size_and_refuses_escapes() {
        let base =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/mcp-read-doc-test");
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("package");
        std::fs::create_dir_all(&dir).unwrap();
        let relative = std::path::Path::new("doc.md");
        std::fs::write(dir.join(relative), b"0123456789").unwrap();
        // At the cap: reads fine.
        assert_eq!(read_document(&dir, relative, 10).unwrap(), "0123456789");
        // Over the cap: rejected without loading the whole file.
        assert!(read_document(&dir, relative, 4).is_err());
        // A target just outside the package exists, yet the guard still refuses it.
        std::fs::write(base.join("escape.txt"), b"x").unwrap();
        assert!(read_document(&dir, std::path::Path::new("../escape.txt"), 100).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn tools_list_declares_portfolio_and_impact() {
        let listed = handle_request("tools/list", json!(0), None);
        let names: Vec<&str> = listed["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert!(
            names.contains(&"portfolio_scan") && names.contains(&"dependency_impact"),
            "{names:?}"
        );
    }

    #[test]
    fn dependency_impact_reports_references_and_risk() {
        let dir = temp_project("impact");
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
             [dependencies]\nserde = \"1\"\n",
        )
        .unwrap();
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("src/main.rs"),
            "use serde::Serialize;\n\n#[derive(Serialize)]\nstruct Demo;\n",
        )
        .unwrap();
        // The package is matched case-insensitively, like `explain_finding`.
        let params = json!({
            "name": "dependency_impact",
            "arguments": { "project": dir.to_str().unwrap(), "package": "Serde", "bump": "major" }
        });
        let out = call_tool(Some(&params));
        assert!(out.get("isError").is_none(), "{out}");
        let value = &out["structuredContent"];
        assert_eq!(value["package"], "serde");
        assert_eq!(value["ecosystem"], "cargo");
        assert_eq!(value["supported"], true);
        assert_eq!(value["complete"], true);
        assert_eq!(value["unused"], false);
        assert!(value["references"].as_u64().unwrap() >= 1, "{value}");
        assert!(
            value["modules"]
                .as_array()
                .unwrap()
                .iter()
                .any(|m| m == "src"),
            "{value}"
        );
        // A breaking bump touching real code is not the lowest risk.
        assert_eq!(value["risk"], "medium");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dependency_impact_flags_an_unknown_package() {
        let dir = temp_project("impact-missing");
        let params = json!({
            "name": "dependency_impact",
            "arguments": { "project": dir.to_str().unwrap(), "package": "nope" }
        });
        let out = call_tool(Some(&params));
        assert_eq!(out["isError"], true, "{out}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn portfolio_scan_aggregates_projects() {
        let root = temp_project("portfolio");
        // `temp_project` writes a Cargo.toml; remove it so `root` is a plain
        // directory and discovery walks into the two subprojects.
        std::fs::remove_file(root.join("Cargo.toml")).unwrap();
        for name in ["a", "b"] {
            let project = root.join(name);
            std::fs::create_dir_all(&project).unwrap();
            std::fs::write(
                project.join("Cargo.toml"),
                format!(
                    "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
                     [dependencies]\nserde = \"1\"\n"
                ),
            )
            .unwrap();
        }
        // Cancel immediately so the test never touches the network; the aggregate
        // still enumerates both projects.
        let control = Control {
            cancel: Arc::new(AtomicBool::new(true)),
            out: Arc::new(Mutex::new(std::io::stdout())),
        };
        let params = json!({
            "name": "portfolio_scan",
            "arguments": { "root": root.to_str().unwrap() }
        });
        let out = call_tool_with(Some(&params), Some(&control));
        assert!(out.get("isError").is_none(), "{out}");
        let value = &out["structuredContent"];
        assert_eq!(value["cancelled"], true);
        assert_eq!(
            value["projects"].as_array().map(Vec::len),
            Some(2),
            "{value}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
