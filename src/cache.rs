//! Registry response cache (on-disk JSON, TTL-based).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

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
pub fn get(ecosystem: &str, name: &str) -> Option<(String, Option<String>)> {
    let mut guard = CACHE.lock().unwrap();
    let state = guard.as_mut()?;
    if state.ttl == 0 {
        return None;
    }
    let key = format!("{ecosystem}:{}", name.to_lowercase());
    let entry = state.map.get(&key)?;
    if now_secs().saturating_sub(entry.ts) > state.ttl {
        return None;
    }
    Some((entry.version.clone(), entry.repo.clone()))
}

pub fn put(ecosystem: &str, name: &str, version: &str, repo: Option<&str>) {
    let mut guard = CACHE.lock().unwrap();
    let Some(state) = guard.as_mut() else { return };
    let key = format!("{ecosystem}:{}", name.to_lowercase());
    state.map.insert(
        key,
        Entry {
            version: version.to_string(),
            repo: repo.map(String::from),
            ts: now_secs(),
        },
    );
}

/// Persist the cache to disk.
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
    let _ = std::fs::write(&state.path, text);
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
