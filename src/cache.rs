//! Registry response cache (on-disk JSON, TTL-based).
//!
//! Keys include the data source (`public`, `mirror:<url>`, `cargo-registry:<url>`)
//! so switching registries never serves stale versions from a different source.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// Hard cap on cached entries; older-than-TTL entries are dropped first.
const MAX_ENTRIES: usize = 10_000;

struct Entry {
    version: String,
    repo: Option<String>,
    ts: u64,
}

struct State {
    path: PathBuf,
    ttl: u64,
    map: HashMap<String, Entry>,
}

static CACHE: LazyLock<Mutex<Option<State>>> = LazyLock::new(|| Mutex::new(None));

/// Default cache directory for this platform (`LOCALAPPDATA` on Windows,
/// `XDG_CACHE_HOME`/`~/.cache` elsewhere).
pub fn default_dir() -> Option<PathBuf> {
    let dir = if let Some(v) = std::env::var_os("LOCALAPPDATA") {
        PathBuf::from(v)
    } else if let Some(v) = std::env::var_os("XDG_CACHE_HOME") {
        PathBuf::from(v)
    } else {
        PathBuf::from(std::env::var_os("HOME")?).join(".cache")
    };
    Some(dir.join("deps-watch"))
}

/// Load the cache from `<dir>/registry-cache.json` and enable it with `ttl_secs`
/// (0 disables).
pub fn init(dir: Option<PathBuf>, ttl_secs: u64) {
    let Some(dir) = dir else { return };
    let path = dir.join("registry-cache.json");
    let map = load(&path);
    *CACHE.lock().unwrap() = Some(State {
        path,
        ttl: ttl_secs,
        map,
    });
}

/// A cached `(version, repository)` entry that is still fresh.
pub fn get(source: &str, ecosystem: &str, name: &str) -> Option<(String, Option<String>)> {
    let mut guard = CACHE.lock().unwrap();
    let state = guard.as_mut()?;
    if state.ttl == 0 {
        return None;
    }
    let key = make_key(source, ecosystem, name);
    let entry = state.map.get(&key)?;
    // Offline keeps serving an entry past its TTL: a stale version beats no
    // answer, and a cache miss still surfaces as an explicit lookup error.
    if !crate::offline::enabled() && now_secs().saturating_sub(entry.ts) > state.ttl {
        return None;
    }
    Some((entry.version.clone(), entry.repo.clone()))
}

pub fn put(source: &str, ecosystem: &str, name: &str, version: &str, repo: Option<&str>) {
    let mut guard = CACHE.lock().unwrap();
    let Some(state) = guard.as_mut() else { return };
    if state.map.len() >= MAX_ENTRIES {
        let now = now_secs();
        let ttl = state.ttl;
        state.map.retain(|_, e| now.saturating_sub(e.ts) <= ttl);
        if state.map.len() >= MAX_ENTRIES {
            return;
        }
    }
    let key = make_key(source, ecosystem, name);
    state.map.insert(
        key,
        Entry {
            version: version.to_string(),
            repo: repo.map(String::from),
            ts: now_secs(),
        },
    );
}

/// Persist the cache to disk (temp file + rename to avoid torn writes).
pub fn save() {
    let guard = CACHE.lock().unwrap();
    let Some(state) = guard.as_ref() else { return };
    let mut out = serde_json::Map::new();
    for (k, e) in &state.map {
        out.insert(
            k.clone(),
            serde_json::json!({"version": e.version, "repo": e.repo, "ts": e.ts}),
        );
    }
    let text = serde_json::to_string_pretty(&serde_json::Value::Object(out)).unwrap_or_default();
    if let Some(parent) = state.path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = state
        .path
        .with_extension(format!("{}.tmp", std::process::id()));
    if std::fs::write(&tmp, &text).is_ok() {
        // rename() replaces atomically where the platform allows it; fall back to
        // remove+rename only when it does not.
        if std::fs::rename(&tmp, &state.path).is_err() {
            let _ = std::fs::remove_file(&state.path);
            let _ = std::fs::rename(&tmp, &state.path);
        }
    }
}

fn make_key(source: &str, ecosystem: &str, name: &str) -> String {
    format!("{ecosystem}:{source}:{}", name.to_lowercase())
}

fn load(path: &Path) -> HashMap<String, Entry> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return HashMap::new();
    };
    let Some(obj) = v.as_object() else {
        return HashMap::new();
    };
    let mut map = HashMap::new();
    for (k, e) in obj {
        let Some(version) = e.get("version").and_then(|x| x.as_str()) else {
            continue;
        };
        let repo = e.get("repo").and_then(|x| x.as_str()).map(String::from);
        let ts = e.get("ts").and_then(|x| x.as_u64()).unwrap_or(0);
        map.insert(
            k.clone(),
            Entry {
                version: version.to_string(),
                repo,
                ts,
            },
        );
    }
    map
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_includes_source() {
        assert_eq!(
            make_key("crates.io", "cargo", "Serde"),
            "cargo:crates.io:serde"
        );
        assert_ne!(
            make_key("public", "npm", "react"),
            make_key("mirror:https://nexus/repo/", "npm", "react")
        );
    }

    #[test]
    fn roundtrip_ttl_and_atomic_save() {
        let dir = PathBuf::from("target/test-cache");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("registry-cache.json");
        let _ = std::fs::remove_file(&path);

        init(Some(dir.clone()), 3600);
        put("crates.io", "cargo", "serde", "1.0.229", None);
        assert_eq!(get("crates.io", "cargo", "serde").unwrap().0, "1.0.229");
        assert!(get("other-source", "cargo", "serde").is_none());
        save();
        assert!(path.exists());

        // Saving over an existing file must replace it, not lose either entry.
        put("crates.io", "cargo", "toml", "0.9.0", None);
        save();
        init(Some(dir.clone()), 3600);
        assert_eq!(get("crates.io", "cargo", "serde").unwrap().0, "1.0.229");
        assert_eq!(get("crates.io", "cargo", "toml").unwrap().0, "0.9.0");

        // An entry from the past must be ignored.
        std::fs::write(
            &path,
            r#"{"cargo:crates.io:serde":{"version":"1.0.0","repo":null,"ts":1}}"#,
        )
        .unwrap();
        init(Some(dir), 60);
        assert!(get("crates.io", "cargo", "serde").is_none());
    }
}
