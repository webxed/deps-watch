//! deps-watch CLI.
//!
//! ```text
//! deps-watch mcp                                             # MCP server on stdio
//! deps-watch [scan] <project> [--json] [--changelogs] [--security]
//!                    [--timeout SECS] [--max-time SECS] [--quiet]
//! ```

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();

    if args.first().map(|s| s == "mcp").unwrap_or(false) {
        deps_watch::mcp::serve();
        return;
    }
    if args.first().map(|s| s == "scan").unwrap_or(false) {
        args.remove(0);
    }

    let mut json_mode = false;
    let mut changelogs = false;
    let mut security = false;
    let mut quiet = false;
    let mut timeout_secs = 20u64;
    let mut max_time_secs = 0u64;
    let mut project: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => json_mode = true,
            "--changelogs" => changelogs = true,
            "--security" => security = true,
            "--quiet" | "-q" => quiet = true,
            "--timeout" => {
                i += 1;
                timeout_secs = args
                    .get(i)
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(20);
            }
            "--max-time" => {
                i += 1;
                max_time_secs = args
                    .get(i)
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0);
            }
            other if other.starts_with("--") => {
                eprintln!("unknown flag: {other}");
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

    let Some(project) = project else {
        eprintln!(
            "usage: deps-watch [scan] <project> [--json] [--changelogs] [--security] [--timeout SECS] [--max-time SECS] [--quiet] | deps-watch mcp"
        );
        std::process::exit(2);
    };

    deps_watch::http::set_timeout_secs(timeout_secs);
    let deadline = if max_time_secs > 0 {
        Some(std::time::Instant::now() + std::time::Duration::from_secs(max_time_secs))
    } else {
        None
    };

    let opts = deps_watch::scan::Options {
        changelogs,
        security,
        quiet,
        deadline,
    };
    let report = deps_watch::scan::run(std::path::Path::new(&project), &opts);

    if json_mode {
        println!(
            "{}",
            serde_json::to_string_pretty(&deps_watch::scan::to_json(&report)).unwrap_or_default()
        );
    } else {
        print!("{}", deps_watch::scan::to_text(&report));
    }

    if !report.timed_out {
        std::process::exit(if report.errors == 0 { 0 } else { 1 });
    }
    std::process::exit(3);
}
