//! Process-wide offline switch.
//!
//! When enabled, the HTTP layer refuses every network request and serves only
//! bytes already stored in `http_cache`; the registry and changelog caches keep
//! serving entries past their TTL. The flag is set once per process from the
//! `--offline` CLI flag or the `DEPS_WATCH_OFFLINE` environment variable, so a
//! scan never reaches the network and any gap the cache cannot fill surfaces as
//! an explicit lookup error (`unknown`), never as "up to date".

use std::sync::atomic::{AtomicBool, Ordering};

static OFFLINE: AtomicBool = AtomicBool::new(false);

/// Enable or disable offline mode for the rest of the process.
pub fn set(flag: bool) {
    OFFLINE.store(flag, Ordering::Relaxed);
}

/// Whether the process runs without network access.
pub fn enabled() -> bool {
    OFFLINE.load(Ordering::Relaxed)
}

/// Interpret `DEPS_WATCH_OFFLINE`: any non-empty value other than `0`/`false`
/// enables offline mode.
fn parse_flag(value: Option<String>) -> bool {
    value
        .map(|v| {
            let v = v.trim().to_ascii_lowercase();
            !v.is_empty() && v != "0" && v != "false"
        })
        .unwrap_or(false)
}

/// Read `DEPS_WATCH_OFFLINE` and enable offline mode when set.
///
/// Returns whether offline mode is now on, so a caller can log or branch on it.
pub fn init_from_env() -> bool {
    if parse_flag(std::env::var("DEPS_WATCH_OFFLINE").ok()) {
        set(true);
        true
    } else {
        enabled()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_flag_parsing() {
        assert!(!parse_flag(None));
        assert!(!parse_flag(Some(String::new())));
        assert!(!parse_flag(Some("  ".into())));
        assert!(!parse_flag(Some("0".into())));
        assert!(!parse_flag(Some("false".into())));
        assert!(!parse_flag(Some("FALSE".into())));
        assert!(parse_flag(Some("1".into())));
        assert!(parse_flag(Some("true".into())));
        assert!(parse_flag(Some("yes".into())));
    }
}
