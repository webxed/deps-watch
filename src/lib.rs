#![forbid(unsafe_code)]
//! deps-watch — find available dependency updates for a project.
//!
//! Reads local manifests only (no git operations), asks public registries for
//! the latest version of each direct dependency, optionally checks security
//! advisories (OSV.dev / RustSec), and emits JSON. Usable as a CLI
//! (`deps-watch scan <project>`) or an MCP server (`deps-watch mcp`).

pub mod audit;
pub mod cache;
pub mod cache_bundle;
pub mod cargo_config;
pub mod changelog;
pub mod config;
pub mod config_explain;
pub mod cvss;
pub mod delta;
pub mod dependabot;
pub mod dns;
pub mod epss;
pub mod export;
pub mod flight;
pub mod hosts;
pub mod html;
pub mod http;
pub mod http_cache;
pub mod manifest;
pub mod mcp;
pub mod metrics;
pub mod model;
pub mod negative;
pub mod net;
pub mod nexus;
pub mod offline;
pub mod pin;
pub mod plan;
pub mod policy;
pub mod portfolio;
pub mod prcheck;
pub mod registry;
pub mod replay;
pub mod risk;
pub mod scan;
pub mod security;
pub mod skill;
pub mod sla;
pub mod state;
pub mod update;
pub mod upgrade;
pub mod upgrade_dotnet;
pub mod upgrade_go;
pub mod upgrade_jdk;
pub mod upgrade_node;
pub mod upgrade_php;
pub mod upgrade_python;
pub mod upgrade_ruby;
pub mod upgrade_rust;
pub mod usage;
pub mod waivers;
pub mod watch;
