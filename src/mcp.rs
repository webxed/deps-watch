//! MCP server (JSON-RPC 2.0 over stdio).
//!
//! Exposes one tool, `scan_dependencies`, so any MCP client (DSH, Zed, Claude…)
//! can ask the binary to analyse a project. Requests are handled on worker
//! threads, so a long scan never blocks `ping` or other in-flight calls.

use crate::scan;
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::Path;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// One parsed JSON-RPC request handed to a worker.
type Request = (String, Value, Option<Value>);

/// How many worker requests may wait before the server reports itself busy.
const QUEUE_CAPACITY: usize = 64;

/// Methods that are answered on the reader thread: they touch no network and no
/// shared scan state, so a busy pool must not delay them.
const FAST_METHODS: &[&str] = &["ping", "initialize", "tools/list"];

/// Run the MCP server on stdin/stdout until EOF, then wait for in-flight work.
///
/// Requests are dispatched to a fixed worker pool, so a long scan never blocks
/// `ping`, yet the server cannot accumulate unbounded threads on a flood of
/// requests; finished work leaves no state behind.
pub fn serve() {
    init_cache_from_env();

    let workers = std::thread::available_parallelism()
        .map(|x| x.get())
        .unwrap_or(4)
        .clamp(2, 8);
    // Bounded queue: a flood of requests must not grow memory without limit.
    // Cheap, side-effect-free methods are answered on the reader thread so
    // `ping` stays responsive even while every worker is busy scanning.
    let (tx, rx) = mpsc::sync_channel::<Request>(QUEUE_CAPACITY);
    let rx = Arc::new(Mutex::new(rx));
    let stdout = Arc::new(Mutex::new(std::io::stdout()));

    let mut handles = Vec::with_capacity(workers);
    for _ in 0..workers {
        let rx = Arc::clone(&rx);
        let out = Arc::clone(&stdout);
        handles.push(std::thread::spawn(move || {
            loop {
                let item = {
                    let Ok(guard) = rx.lock() else { break };
                    guard.recv()
                };
                let Ok((method, id, params)) = item else {
                    break;
                };
                let resp = handle_request(&method, id, params.as_ref());
                if let Ok(mut out) = out.lock() {
                    let _ = writeln!(out, "{resp}");
                    let _ = out.flush();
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
        let Ok(req) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        // Notifications (no id) get no response.
        let Some(id) = req.get("id").cloned() else {
            continue;
        };
        let Some(method) = req.get("method").and_then(|m| m.as_str()).map(String::from) else {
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
        match tx.try_send((method, id, params)) {
            Ok(()) => {}
            Err(mpsc::TrySendError::Full(_)) => {
                let resp = json!({
                    "jsonrpc": "2.0",
                    "id": req.get("id").cloned().unwrap_or(Value::Null),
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
            Err(mpsc::TrySendError::Disconnected(_)) => break,
        }
    }

    // EOF: close the queue and let workers drain what is already accepted.
    drop(tx);
    for h in handles {
        let _ = h.join();
    }
}

/// Cache defaults mirror the CLI; MCP has no scan flags, so environment
/// variables take their place:
///   DEPS_WATCH_CACHE_TTL=<secs>   (default 3600, 0 disables)
///   DEPS_WATCH_CACHE_DIR=<dir>    (default: OS cache dir)
///   DEPS_WATCH_NO_CACHE=1         (disable; `0`/`false`/empty do NOT disable)
fn init_cache_from_env() {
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
        crate::cache::init(dir, ttl);
    }
}

fn handle_request(method: &str, id: Value, params: Option<&Value>) -> Value {
    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": {} },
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
                        "timeout_secs": { "type": "integer", "description": "Per-request network timeout in seconds for this call only (default 20)" },
                        "max_time_secs": { "type": "integer", "description": "Soft overall deadline in seconds: checked between work items, an in-flight request is not interrupted; truncated scans report timed_out" }
                    },
                    "required": ["project"]
                }
            }]
        })),
        "tools/call" => Ok(call_tool(params)),
        "ping" => Ok(json!({})),
        _ => Err(format!("method not found: {method}")),
    };
    match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(message) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": message }
        }),
    }
}

fn call_tool(params: Option<&Value>) -> Value {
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
            let with_changelogs = args
                .get("include_changelogs")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            let with_security = args
                .get("include_security")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            let with_transitive = args
                .get("include_transitive")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            let with_usage = args
                .get("include_usage")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            // Per-call timeout: applied to this scan's worker threads only, so
            // concurrent calls never overwrite each other's network settings.
            let timeout_secs = args.get("timeout_secs").and_then(|x| x.as_u64());
            let deadline = args
                .get("max_time_secs")
                .and_then(|x| x.as_u64())
                .filter(|s| *s > 0)
                .map(|s| Instant::now() + Duration::from_secs(s));
            let opts = scan::Options {
                changelogs: with_changelogs,
                security: with_security,
                transitive: with_transitive,
                quiet: true,
                deadline,
                timeout_secs,
                usage: with_usage,
            };
            let report = scan::run(Path::new(project), &opts);
            crate::cache::save();
            crate::changelog::save();
            crate::changelog::save();
            let text = serde_json::to_string_pretty(&scan::to_json(&report)).unwrap_or_default();
            json!({ "content": [{ "type": "text", "text": text }] })
        }
        _ => {
            json!({ "content": [{ "type": "text", "text": format!("unknown tool: {name}") }], "isError": true })
        }
    }
}
