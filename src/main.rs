//! deps-watch CLI.
//!
//! ```text
//! deps-watch mcp                                         # MCP server on stdio
//! deps-watch [scan] <project> [--json] [--changelogs] [--security]
//! ```

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();

    // MCP mode.
    if args.first().map(|s| s == "mcp").unwrap_or(false) {
        deps_watch::mcp::serve();
        return;
    }

    // Optional `scan` subcommand.
    if args.first().map(|s| s == "scan").unwrap_or(false) {
        args.remove(0);
    }

    let json_mode = args.iter().any(|a| a == "--json");
    let changelogs = args.iter().any(|a| a == "--changelogs");
    let security = args.iter().any(|a| a == "--security");
    args.retain(|a| a != "--json" && a != "--changelogs" && a != "--security");

    let Some(project) = args.first() else {
        eprintln!("usage: deps-watch [scan] <project> [--json] [--changelogs] [--security] | deps-watch mcp");
        std::process::exit(2);
    };

    let report = deps_watch::scan::run(std::path::Path::new(project), changelogs, security);
    if json_mode {
        println!(
            "{}",
            serde_json::to_string_pretty(&deps_watch::scan::to_json(&report)).unwrap_or_default()
        );
    } else {
        print!("{}", deps_watch::scan::to_text(&report));
    }
}
