//! Shared network bootstrap for the CLI and the MCP server.
//!
//! `deps-watch scan` parses flags first and passes them in [`Options`]; the MCP
//! server has no command line, so it applies the environment (and the nearest
//! `.deps-watch.toml`) through the same code path. Precedence is always
//! CLI > environment > config, per setting.
//!
//! The applied settings are the egress proxy (`HTTPS_PROXY`/`ALL_PROXY`/
//! `HTTP_PROXY`), the bypass list (`NO_PROXY`, plus `DEPS_WATCH_PROXY_ALL`),
//! static host overrides, the custom resolver (`DEPS_WATCH_DNS`,
//! `DEPS_WATCH_DNS_SEARCH`, `DEPS_WATCH_DNS_TLS`) and the hosts file
//! (`DEPS_WATCH_HOSTS`).

use crate::config::Config;
use crate::dns::{self, DnsConfig};
use crate::hosts;
use crate::http::{self, Bypass, Proxy};
use std::net::IpAddr;
use std::path::PathBuf;

/// Command-line overrides. `None` or an empty list means "not given", so the
/// environment and the config still apply.
#[derive(Default)]
pub struct Options<'a> {
    /// `--no-proxy` list.
    pub no_proxy: Option<&'a str>,
    /// `--proxy` URL, already parsed.
    pub proxy: Option<Proxy>,
    /// `--proxy-all`; `None` lets `DEPS_WATCH_PROXY_ALL` decide.
    pub proxy_all: Option<bool>,
    /// `--resolve` entries.
    pub resolve: &'a [(String, u16, IpAddr)],
    /// Absolute URLs that must stay off the proxy (a metrics sink).
    pub bypass_urls: &'a [String],
    /// `--dns-server` entries.
    pub dns_servers: &'a [String],
    /// `--dns-search` entries.
    pub dns_search: &'a [String],
    /// `--dns-tls` / `--no-dns-tls`.
    pub dns_tls: Option<bool>,
    /// `--hosts-file`.
    pub hosts_file: Option<&'a str>,
}

/// A non-empty environment variable, if set.
pub fn env_nonempty(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// A tri-state boolean environment flag: `Some(true)` for `1/true/yes/on`,
/// `Some(false)` for `0/false/no/off`, `None` when unset or unrecognised.
pub fn env_flag(name: &str) -> Option<bool> {
    match std::env::var(name)
        .ok()
        .map(|v| v.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("1" | "true" | "yes" | "on") => Some(true),
        Some("0" | "false" | "no" | "off") => Some(false),
        _ => None,
    }
}

/// The egress proxy from the environment, first non-empty URL wins.
pub fn proxy_from_env() -> Option<Proxy> {
    for var in [
        "HTTPS_PROXY",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
        "HTTP_PROXY",
        "http_proxy",
    ] {
        if let Ok(v) = std::env::var(var)
            && !v.is_empty()
            && let Ok(p) = http::parse_proxy(&v)
        {
            return Some(p);
        }
    }
    None
}

/// `NO_PROXY`/`no_proxy` from the environment, if set and non-empty.
pub fn no_proxy_from_env() -> Option<String> {
    for var in ["NO_PROXY", "no_proxy"] {
        if let Ok(v) = std::env::var(var)
            && !v.trim().is_empty()
        {
            return Some(v);
        }
    }
    None
}

/// Build a resolver configuration from server and search lists.
///
/// Each `tls://` prefix wins over `tls_default`, so a plain and a DNS-over-TLS
/// server can be mixed in one list.
pub fn dns_config(servers: &[String], search: &[String], tls_default: bool) -> DnsConfig {
    let mut cfg = DnsConfig::default();
    for spec in servers {
        match dns::parse_dns_entry_with(spec, tls_default) {
            Ok((addr, tls)) => cfg.servers.push(dns::DnsServer { addr, tls }),
            Err(e) => eprintln!("hint: bad DNS server ({e}); ignoring"),
        }
    }
    for spec in search {
        cfg.search.extend(dns::parse_dns_search(spec));
    }
    cfg
}

/// CLI list, else the comma-separated environment value, else config.
fn pick_servers(cli: &[String], env: Option<String>, config: &[String]) -> Vec<String> {
    if !cli.is_empty() {
        cli.to_vec()
    } else if let Some(value) = env {
        value
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect()
    } else {
        config.to_vec()
    }
}

/// CLI list, else the environment value, else config.
fn pick_search(cli: &[String], env: Option<String>, config: &[String]) -> Vec<String> {
    if !cli.is_empty() {
        cli.to_vec()
    } else if let Some(value) = env {
        dns::parse_dns_search(&value)
    } else {
        config.to_vec()
    }
}

/// CLI flag, else the environment flag, else config.
fn pick_tls(cli: Option<bool>, env: Option<bool>, config: bool) -> bool {
    cli.or(env).unwrap_or(config)
}

/// Apply proxy, bypass, resolve, DNS and hosts settings in one place.
///
/// `cfg` is the project config when one was found (the MCP server discovers it
/// from the working directory); `opts` carries the CLI overrides.
pub fn apply(cfg: Option<&Config>, opts: &Options<'_>) {
    let fallback = Config::default();
    let cfg = cfg.unwrap_or(&fallback);

    // Resolve the bypass list: CLI wins over the environment, which wins over
    // the project config. Automatic LAN detection stays on unless proxy-all.
    let bypass_spec = opts
        .no_proxy
        .map(str::to_string)
        .or_else(no_proxy_from_env)
        .or_else(|| cfg.no_proxy.clone().filter(|s| !s.is_empty()));
    if let Some(spec) = bypass_spec {
        match Bypass::parse(&spec) {
            Ok(bypass) => http::set_bypass(bypass),
            Err(e) => eprintln!("hint: bad no-proxy list ({e}); using automatic LAN detection"),
        }
    }
    let proxy_all = opts
        .proxy_all
        .or_else(|| env_flag("DEPS_WATCH_PROXY_ALL"))
        .unwrap_or(false);
    http::set_proxy_all(proxy_all);
    for url in opts.bypass_urls {
        http::add_bypass_url(url);
    }

    // Static host overrides: config first, then CLI so the CLI wins per key.
    for spec in &cfg.resolve {
        match http::parse_resolve(spec) {
            Ok((host, port, ip)) => http::add_resolve(&host, port, ip),
            Err(e) => eprintln!("hint: bad resolve in config ({e}); ignoring"),
        }
    }
    for (host, port, ip) in opts.resolve {
        http::add_resolve(host, *port, *ip);
    }

    // Custom DNS for direct connects: CLI wins over the environment, which
    // wins over the project config, per list.
    let servers = pick_servers(
        opts.dns_servers,
        env_nonempty("DEPS_WATCH_DNS"),
        &cfg.dns_servers,
    );
    let search = pick_search(
        opts.dns_search,
        env_nonempty("DEPS_WATCH_DNS_SEARCH"),
        &cfg.dns_search,
    );
    let tls = pick_tls(opts.dns_tls, env_flag("DEPS_WATCH_DNS_TLS"), cfg.dns_tls);
    http::set_dns(dns_config(&servers, &search, tls));

    // Hosts file for the direct path: CLI, then env, then config.
    let hosts_path = opts
        .hosts_file
        .map(PathBuf::from)
        .or_else(|| env_nonempty("DEPS_WATCH_HOSTS").map(PathBuf::from))
        .or_else(|| cfg.hosts_file.clone().map(PathBuf::from));
    hosts::set_file(hosts_path);

    let proxy = opts.proxy.clone().or_else(proxy_from_env);
    http::set_proxy(proxy);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(addr: &str, tls: bool) -> dns::DnsServer {
        dns::DnsServer {
            addr: addr.parse().unwrap(),
            tls,
        }
    }

    #[test]
    fn dns_config_mixes_plain_and_tls() {
        let servers = vec!["10.0.0.53".to_string(), "tls://1.1.1.1".to_string()];
        let search = vec!["corp.local".to_string()];
        let cfg = dns_config(&servers, &search, false);
        assert_eq!(
            cfg.servers,
            vec![server("10.0.0.53:53", false), server("1.1.1.1:853", true)]
        );
        assert_eq!(cfg.search, vec!["corp.local"]);
    }

    #[test]
    fn dns_config_skips_bad_entries() {
        let servers = vec!["not-an-ip".to_string(), "10.0.0.53".to_string()];
        let cfg = dns_config(&servers, &[], false);
        assert_eq!(cfg.servers.len(), 1);
    }

    #[test]
    fn server_precedence_is_cli_env_config() {
        let cli = vec!["10.0.0.1".to_string()];
        let config = vec!["10.0.0.3".to_string()];
        assert_eq!(
            pick_servers(&cli, Some("10.0.0.2".to_string()), &config),
            cli
        );
        assert_eq!(
            pick_servers(&[], Some("10.0.0.2".to_string()), &config),
            vec!["10.0.0.2".to_string()]
        );
        assert_eq!(pick_servers(&[], None, &config), config);
    }

    #[test]
    fn env_servers_are_split_and_trimmed() {
        let picked = pick_servers(&[], Some(" 10.0.0.1 ,, tls://1.1.1.1 ".to_string()), &[]);
        assert_eq!(picked, vec!["10.0.0.1", "tls://1.1.1.1"]);
    }

    #[test]
    fn search_precedence_is_cli_env_config() {
        let cli = vec!["cli.local".to_string()];
        let config = vec!["cfg.local".to_string()];
        assert_eq!(
            pick_search(&cli, Some("env.local".to_string()), &config),
            cli
        );
        assert_eq!(
            pick_search(&[], Some("env.local, extra.local".to_string()), &config),
            vec!["env.local", "extra.local"]
        );
        assert_eq!(pick_search(&[], None, &config), config);
    }

    #[test]
    fn tls_precedence_is_cli_env_config() {
        assert!(pick_tls(Some(true), Some(false), false));
        assert!(pick_tls(None, Some(true), false));
        assert!(pick_tls(None, None, true));
        assert!(!pick_tls(Some(false), Some(true), true));
    }
}
