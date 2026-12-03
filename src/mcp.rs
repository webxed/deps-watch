//! MCP server (JSON-RPC 2.0 over stdio).
//!
//! Exposes one tool, `scan_dependencies`, so any MCP client (DSH, Zed, Claude…)
//! can ask the binary to analyse a project.

use crate::scan;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::Path;

/// Run the MCP server on stdin/stdout until EOF.
pub fn serve() {
    // Same cache defaults as the CLI; MCP has no flags, so environment
    // variables take their place:
    //   DEPS_WATCH_CACHE_TTL=<secs>   (default 3600, 0 disables)
    //   DEPS_WATCH_CACHE_DIR=<dir>    (default: OS cache dir)
    //   DEPS_WATCH_NO_CACHE=1         (disable)
    let ttl: u64 = std::env::var("DEPS_WATCH_CACHE_TTL")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(3600);
    let no_cache = std::env::var_os("DEPS_WATCH_NO_CACHE").is_some();
    if !no_cache && ttl > 0 {
        let dir = std::env::var_os("DEPS_WATCH_CACHE_DIR")
            .map(std::path::PathBuf::from)
            .or_else(crate::cache::default_dir);
        crate::cache::init(dir, ttl);
    }

    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<Value>(line) else { continue };
        let id = req.get("id").cloned();
        let Some(method) = req.get("method").and_then(|m| m.as_str()) else { continue };
        // Notifications (no id) get no response.
        if id.is_none() {
            continue;
        }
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
                            "include_transitive": { "type": "boolean", "description": "Also check the whole lockfile dependency graph for advisories" }
                        },
                        "required": ["project"]
                    }
                }]
            })),
            "tools/call" => Ok(call_tool(req.get("params"))),
            "ping" => Ok(json!({})),
            _ => Err(format!("method not found: {method}")),
        };
        let resp = match result {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(message) => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": message }
            }),
        };
        let _ = writeln!(stdout, "{resp}");
        let _ = stdout.flush();
    }
}

fn call_tool(params: Option<&Value>) -> Value {
    let params = params.cloned().unwrap_or_else(|| json!({}));
    let Some(name) = params.get("name").and_then(|n| n.as_str()) else {
        return json!({ "content": [{ "type": "text", "text": "missing tool name" }], "isError": true });
    };
    let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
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
            let opts = scan::Options {
                changelogs: with_changelogs,
                security: with_security,
                transitive: with_transitive,
                quiet: true,
                deadline: None,
            };
            let report = scan::run(Path::new(project), &opts);
            crate::cache::save();
            let text = serde_json::to_string_pretty(&scan::to_json(&report)).unwrap_or_default();
            json!({ "content": [{ "type": "text", "text": text }] })
        }
        _ => json!({ "content": [{ "type": "text", "text": format!("unknown tool: {name}") }], "isError": true }),
    }
}
