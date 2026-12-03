//! deps-watch CLI.
//!
//! ```text
//! deps-watch mcp
//! deps-watch schema                      # print the report JSON Schema
//! deps-watch [scan] <project> [--json] [--changelogs] [--security]
//!                    [--timeout SECS] [--max-time SECS]
//!                    [--proxy URL] [--cargo-registry URL] [--nexus URL]
//!                    [--no-cache] [--cache-ttl SECS] [--cache-dir DIR] [--quiet]
//! ```

fn proxy_from_env() -> Option<deps_watch::http::Proxy> {
    for var in [
        "HTTPS_PROXY",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
        "HTTP_PROXY",
        "http_proxy",
    ] {
        if let Ok(v) = std::env::var(var) {
            if !v.is_empty() {
                if let Ok(p) = deps_watch::http::parse_proxy(&v) {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();

    // MCP mode.
    if args.first().map(|s| s == "mcp").unwrap_or(false) {
        deps_watch::mcp::serve();
        return;
    }

    // JSON Schema mode.
    if args.first().map(|s| s == "schema").unwrap_or(false) || args.iter().any(|a| a == "--schema")
    {
        print!("{}", include_str!("report.schema.json"));
        return;
    }

    if args.first().map(|s| s == "scan").unwrap_or(false) {
        args.remove(0);
    }

    let mut json_mode = false;
    let mut changelogs = false;
    let mut security = false;
    let mut transitive = false;
    let mut quiet = false;
    let mut timeout_secs = 20u64;
    let mut max_time_secs = 0u64;
    let mut proxy: Option<deps_watch::http::Proxy> = None;
    let mut cargo_registry: Option<String> = None;
    let mut nexus: Option<String> = None;
    let mut ca_cert: Option<String> = None;
    let mut no_cache = false;
    let mut cache_ttl_secs = 3600u64;
    let mut cache_dir: Option<std::path::PathBuf> = None;
    let mut project: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => json_mode = true,
            "--changelogs" => changelogs = true,
            "--security" => security = true,
            "--transitive" => transitive = true,
            "--quiet" | "-q" => quiet = true,
            "--no-cache" => no_cache = true,
            "--timeout" => {
                i += 1;
                timeout_secs = args.get(i).and_then(|s| s.parse().ok()).unwrap_or(20);
            }
            "--max-time" => {
                i += 1;
                max_time_secs = args.get(i).and_then(|s| s.parse().ok()).unwrap_or(0);
            }
            "--cache-ttl" => {
                i += 1;
                cache_ttl_secs = args
                    .get(i)
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(3600);
            }
            "--cache-dir" => {
                i += 1;
                cache_dir = args.get(i).map(std::path::PathBuf::from);
            }
            "--proxy" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    match deps_watch::http::parse_proxy(v) {
                        Ok(p) => proxy = Some(p),
                        Err(e) => {
                            eprintln!("bad --proxy: {e}");
                            std::process::exit(2);
                        }
                    }
                }
            }
            "--cargo-registry" => {
                i += 1;
                cargo_registry = args.get(i).cloned();
            }
            "--nexus" => {
                i += 1;
                nexus = args.get(i).cloned();
            }
            "--ca-cert" => {
                i += 1;
                ca_cert = args.get(i).cloned();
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
            "usage: deps-watch [scan] <project> [--json] [--changelogs] [--security] [--transitive] [--timeout SECS] [--max-time SECS] [--proxy URL] [--ca-cert PEM] [--cargo-registry URL] [--nexus URL] [--no-cache] [--cache-ttl SECS] [--cache-dir DIR] [--quiet] | deps-watch mcp | deps-watch schema"
        );
        std::process::exit(2);
    };

    if proxy.is_none() {
        proxy = proxy_from_env();
    }
    deps_watch::http::set_proxy(proxy);
    if let Some(path) = ca_cert {
        if let Err(e) = deps_watch::http::set_ca_cert(std::path::Path::new(&path)) {
            eprintln!("ca-cert: {e}");
            std::process::exit(2);
        }
    }
    deps_watch::registry::set_cargo_registry(cargo_registry);
    if let Some(url) = nexus {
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
                eprintln!("nexus: {e}");
                std::process::exit(2);
            }
        }
    }
    deps_watch::http::set_timeout_secs(timeout_secs);
    if !no_cache && cache_ttl_secs > 0 {
        let path = cache_dir.or_else(deps_watch::cache::default_dir);
        deps_watch::cache::init(path, cache_ttl_secs);
    }

    let deadline = if max_time_secs > 0 {
        Some(std::time::Instant::now() + std::time::Duration::from_secs(max_time_secs))
    } else {
        None
    };

    let opts = deps_watch::scan::Options {
        changelogs,
        security,
        transitive,
        quiet,
        deadline,
    };
    let report = deps_watch::scan::run(std::path::Path::new(&project), &opts);
    deps_watch::cache::save();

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
