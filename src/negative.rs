//! Process-local negative cache with a short TTL.
//!
//! Remembers lookups that *authoritatively* found nothing — a registry answer of
//! `404`/`410`, or an advisory query with no results — so a repeated scan (the
//! MCP server can run several portfolio scans in one process) does not re-ask
//! the same hosts about the same missing packages.
//!
//! Only definitive "nothing here" answers are cached. Transport failures and
//! server errors are never remembered, so a transient outage cannot turn into a
//! false "package does not exist".

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// Hard cap so a very large portfolio cannot grow the map without bound.
const MAX_ENTRIES: usize = 20_000;

/// Default lifetime of a negative entry.
pub const DEFAULT_TTL: Duration = Duration::from_secs(300);

struct Entry {
    until: Instant,
    message: String,
}

static CACHE: LazyLock<Mutex<HashMap<String, Entry>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// The remembered message for `key`, if the entry is still fresh.
pub fn get(key: &str) -> Option<String> {
    let mut map = CACHE.lock().unwrap();
    match map.get(key) {
        Some(entry) if entry.until > Instant::now() => Some(entry.message.clone()),
        Some(_) => {
            map.remove(key);
            None
        }
        None => None,
    }
}

/// Remember that `key` authoritatively found nothing.
pub fn put(key: &str, message: &str, ttl: Duration) {
    let mut map = CACHE.lock().unwrap();
    if map.len() >= MAX_ENTRIES {
        let now = Instant::now();
        map.retain(|_, entry| entry.until > now);
        if map.len() >= MAX_ENTRIES {
            map.clear();
        }
    }
    map.insert(
        key.to_string(),
        Entry {
            until: Instant::now() + ttl,
            message: message.to_string(),
        },
    );
}

/// Forget every entry (used by tests and by `offline` mode transitions).
pub fn clear() {
    CACHE.lock().unwrap().clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    // The cache is process-wide; serialise the tests that touch it.
    static LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn put_then_get_returns_the_message() {
        let _guard = LOCK.lock().unwrap();
        clear();
        put("k", "http error: 404", DEFAULT_TTL);
        assert_eq!(get("k").as_deref(), Some("http error: 404"));
        clear();
    }

    #[test]
    fn expired_entries_are_forgotten() {
        let _guard = LOCK.lock().unwrap();
        clear();
        put("k", "nothing", Duration::from_millis(0));
        // `until` is `now`, which is not strictly greater than a later `now`.
        assert!(get("k").is_none());
        clear();
    }

    #[test]
    fn clear_empties_the_cache() {
        let _guard = LOCK.lock().unwrap();
        put("a", "x", DEFAULT_TTL);
        put("b", "y", DEFAULT_TTL);
        clear();
        assert!(get("a").is_none());
        assert!(get("b").is_none());
    }
}
