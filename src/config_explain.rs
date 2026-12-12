//! `config explain`: show the effective settings and where each one came from.
//!
//! Precedence, highest first: a `scan` command-line flag, an environment
//! variable, the project config, then the built-in default. This subcommand has
//! no scan flags of its own, so it reports the `env` / `config` / `default`
//! layers; run `scan --config FILE ...` with the same flags to see a `cli` layer.

use crate::config::Config;
use std::path::Path;

/// One resolved setting and the layer it came from.
pub struct Row {
    pub key: &'static str,
    pub value: String,
    pub source: &'static str,
}

fn join(items: &[String]) -> Option<String> {
    (!items.is_empty()).then(|| items.join(", "))
}

fn format_bool(value: bool) -> String {
    if value { "true" } else { "false" }.to_string()
}

/// The first non-empty proxy variable, so `--json` can show which one applied.
fn proxy_env() -> Option<(String, String)> {
    for var in [
        "HTTPS_PROXY",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
        "HTTP_PROXY",
        "http_proxy",
    ] {
        if let Some(value) = crate::net::env_nonempty(var) {
            return Some((var.to_string(), value));
        }
    }
    None
}

/// `env` wins over `config`, which wins over `default`.
fn pick(env: Option<String>, config: Option<String>, default: &str) -> (String, &'static str) {
    match (env, config) {
        (Some(value), _) => (value, "env"),
        (None, Some(value)) => (value, "config"),
        (None, None) => (default.to_string(), "default"),
    }
}

/// Resolve every setting we report, in display order.
pub fn rows(cfg: &Config) -> Vec<Row> {
    let mut rows = Vec::new();

    rows.push(Row {
        key: "waivers",
        value: cfg.waivers.clone().unwrap_or_else(|| "(none)".to_string()),
        source: if cfg.waivers.is_some() {
            "config"
        } else {
            "default"
        },
    });
    rows.push(Row {
        key: "format",
        value: cfg.format.clone().unwrap_or_else(|| "text".to_string()),
        source: if cfg.format.is_some() {
            "config"
        } else {
            "default"
        },
    });
    rows.push(Row {
        key: "max_age_days",
        value: cfg
            .max_age_days
            .map(|v| v.to_string())
            .unwrap_or_else(|| "(state default)".to_string()),
        source: if cfg.max_age_days.is_some() {
            "config"
        } else {
            "default"
        },
    });
    rows.push(Row {
        key: "adaptive_aging",
        value: format_bool(cfg.adaptive_aging.unwrap_or(false)),
        source: if cfg.adaptive_aging.is_some() {
            "config"
        } else {
            "default"
        },
    });
    rows.push(Row {
        key: "max_major",
        value: cfg
            .max_major
            .map(|v| v.to_string())
            .unwrap_or_else(|| "(unlimited)".to_string()),
        source: if cfg.max_major.is_some() {
            "config"
        } else {
            "default"
        },
    });
    rows.push(Row {
        key: "ecosystem_max_major",
        value: if cfg.ecosystem_max_major.is_empty() {
            "(none)".to_string()
        } else {
            cfg.ecosystem_max_major
                .iter()
                .map(|(eco, max)| format!("{eco}={max}"))
                .collect::<Vec<_>>()
                .join(", ")
        },
        source: if cfg.ecosystem_max_major.is_empty() {
            "default"
        } else {
            "config"
        },
    });
    rows.push(Row {
        key: "deny_license",
        value: cfg
            .deny_license
            .clone()
            .unwrap_or_else(|| "(none)".to_string()),
        source: if cfg.deny_license.is_some() {
            "config"
        } else {
            "default"
        },
    });
    rows.push(Row {
        key: "allow_license",
        value: cfg
            .allow_license
            .clone()
            .unwrap_or_else(|| "(none)".to_string()),
        source: if cfg.allow_license.is_some() {
            "config"
        } else {
            "default"
        },
    });
    rows.push(Row {
        key: "fail_on_severity",
        value: cfg
            .fail_on_severity
            .clone()
            .unwrap_or_else(|| "(off)".to_string()),
        source: if cfg.fail_on_severity.is_some() {
            "config"
        } else {
            "default"
        },
    });
    rows.push(Row {
        key: "fail_on_new",
        value: format_bool(cfg.fail_on_new.unwrap_or(false)),
        source: if cfg.fail_on_new.is_some() {
            "config"
        } else {
            "default"
        },
    });
    rows.push(Row {
        key: "fail_on_audit",
        value: format_bool(cfg.fail_on_audit.unwrap_or(false)),
        source: if cfg.fail_on_audit.is_some() {
            "config"
        } else {
            "default"
        },
    });
    rows.push(Row {
        key: "fail_on_unknown",
        value: format_bool(cfg.fail_on_unknown.unwrap_or(false)),
        source: if cfg.fail_on_unknown.is_some() {
            "config"
        } else {
            "default"
        },
    });
    rows.push(Row {
        key: "host_gap_ms",
        value: cfg
            .host_gap_ms
            .map(|v| v.to_string())
            .unwrap_or_else(|| "20".to_string()),
        source: if cfg.host_gap_ms.is_some() {
            "config"
        } else {
            "default"
        },
    });
    rows.push(Row {
        key: "no_discover_mirrors",
        value: format_bool(cfg.no_discover_mirrors.unwrap_or(false)),
        source: if cfg.no_discover_mirrors.is_some() {
            "config"
        } else {
            "default"
        },
    });
    rows.push(Row {
        key: "resolve",
        value: join(&cfg.resolve).unwrap_or_else(|| "(none)".to_string()),
        source: if cfg.resolve.is_empty() {
            "default"
        } else {
            "config"
        },
    });

    let (value, source) = pick(
        crate::net::env_nonempty("NO_PROXY").or_else(|| crate::net::env_nonempty("no_proxy")),
        cfg.no_proxy.clone(),
        "(auto: private networks)",
    );
    rows.push(Row {
        key: "no_proxy",
        value,
        source,
    });

    let (value, source) = match proxy_env() {
        Some((var, url)) => (format!("{url} ({var})"), "env"),
        None => ("(none)".to_string(), "default"),
    };
    rows.push(Row {
        key: "proxy",
        value,
        source,
    });

    let (value, source) = pick(
        crate::net::env_nonempty("DEPS_WATCH_DNS"),
        join(&cfg.dns_servers),
        "(system resolver)",
    );
    rows.push(Row {
        key: "dns_servers",
        value,
        source,
    });

    let (value, source) = pick(
        crate::net::env_nonempty("DEPS_WATCH_DNS_SEARCH"),
        join(&cfg.dns_search),
        "(none)",
    );
    rows.push(Row {
        key: "dns_search",
        value,
        source,
    });

    let (value, source) = pick(
        crate::net::env_flag("DEPS_WATCH_DNS_TLS").map(format_bool),
        cfg.dns_tls.then(|| "true".to_string()),
        "false",
    );
    rows.push(Row {
        key: "dns_tls",
        value,
        source,
    });

    let (value, source) = pick(
        crate::net::env_nonempty("DEPS_WATCH_HOSTS"),
        cfg.hosts_file.clone(),
        "(OS hosts)",
    );
    rows.push(Row {
        key: "hosts_file",
        value,
        source,
    });

    let (value, source) = pick(
        crate::net::env_flag("DEPS_WATCH_OFFLINE").map(format_bool),
        None,
        "false",
    );
    rows.push(Row {
        key: "offline",
        value,
        source,
    });

    let (value, source) = pick(
        crate::net::env_flag("DEPS_WATCH_PROXY_ALL").map(format_bool),
        None,
        "false",
    );
    rows.push(Row {
        key: "proxy_all",
        value,
        source,
    });

    rows
}

/// Human-readable table for the terminal.
pub fn render_text(rows: &[Row], config_file: Option<&Path>) -> String {
    let mut out = String::new();
    out.push_str("CONFIG EXPLAIN\n");
    match config_file {
        Some(path) => out.push_str(&format!("  config file: {}\n", path.display())),
        None => out.push_str("  config file: (none; built-in defaults)\n"),
    }
    out.push_str("  precedence: cli > env > config > default\n\n");
    let width = rows.iter().map(|row| row.key.len()).max().unwrap_or(0);
    for row in rows {
        out.push_str(&format!(
            "  {:<width$}  {:<32}  {}\n",
            row.key, row.value, row.source
        ));
    }
    out
}

/// `{ config_file, settings: [{ key, value, source }] }`.
pub fn render_json(rows: &[Row], config_file: Option<&Path>) -> String {
    let settings: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| {
            serde_json::json!({
                "key": row.key,
                "value": row.value,
                "source": row.source,
            })
        })
        .collect();
    let value = serde_json::json!({
        "config_file": config_file.map(|path| path.display().to_string()),
        "settings": settings,
    });
    serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row<'a>(rows: &'a [Row], key: &str) -> &'a Row {
        rows.iter().find(|row| row.key == key).unwrap()
    }

    #[test]
    fn config_values_report_the_config_source() {
        let cfg = Config::parse("format = \"sarif\"\nhost_gap_ms = 50\nmax_major = 3\n").unwrap();
        let rows = rows(&cfg);
        assert_eq!(row(&rows, "format").value, "sarif");
        assert_eq!(row(&rows, "format").source, "config");
        assert_eq!(row(&rows, "host_gap_ms").value, "50");
        assert_eq!(row(&rows, "host_gap_ms").source, "config");
        assert_eq!(row(&rows, "max_major").source, "config");
        assert_eq!(row(&rows, "adaptive_aging").source, "default");
        assert_eq!(row(&rows, "adaptive_aging").value, "false");
    }

    #[test]
    fn defaults_are_reported_when_the_config_is_empty() {
        let cfg = Config::default();
        let rows = rows(&cfg);
        assert_eq!(row(&rows, "format").value, "text");
        assert_eq!(row(&rows, "format").source, "default");
        assert_eq!(row(&rows, "host_gap_ms").value, "20");
        assert_eq!(row(&rows, "host_gap_ms").source, "default");
        assert_eq!(row(&rows, "max_major").value, "(unlimited)");
    }

    #[test]
    fn pick_prefers_env_then_config_then_default() {
        assert_eq!(
            pick(Some("a".into()), Some("b".into()), "c"),
            ("a".to_string(), "env")
        );
        assert_eq!(
            pick(None, Some("b".into()), "c"),
            ("b".to_string(), "config")
        );
        assert_eq!(pick(None, None, "c"), ("c".to_string(), "default"));
    }

    #[test]
    fn json_lists_each_setting() {
        let cfg = Config::default();
        let text = render_json(&rows(&cfg), None);
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert!(value["config_file"].is_null());
        assert!(value["settings"].as_array().unwrap().iter().any(|s| {
            s["key"] == "host_gap_ms" && s["value"] == "20" && s["source"] == "default"
        }));
    }
}
