//! Best-effort changelog fetch from a dependency's GitHub repository.
//!
//! An on-disk TTL cache (positive *and* negative) keeps repeated scans and
//! portfolio runs from re-probing GitHub for the same repository: a repo is
//! looked at most once per TTL window, and a repo without a changelog is
//! remembered so its up-to-four misses are not repeated every run.

use crate::http::https_get;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// Candidate changelog filenames at the repository root, most common first.
const FILES: &[&str] = &["CHANGELOG.md", "CHANGES.md", "RELEASES.md", "CHANGELOG"];
/// Longest snippet kept per repository.
const MAX_CHARS: usize = 6000;
/// Hard cap on cached repositories; expired entries are dropped first.
const MAX_ENTRIES: usize = 10_000;

struct Entry {
    /// `None` caches "this repo has no changelog" so it is not re-probed.
    text: Option<String>,
    ts: u64,
}

struct State {
    path: PathBuf,
    ttl: u64,
    map: HashMap<String, Entry>,
}

static CACHE: LazyLock<Mutex<Option<State>>> = LazyLock::new(|| Mutex::new(None));

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Load `<dir>/changelog-cache.json` and enable caching with `ttl_secs`.
///
/// Mirrors the registry cache: a missing directory or `ttl_secs == 0` disables
/// it, which is what `--no-cache` ends up doing.
pub fn init(dir: Option<PathBuf>, ttl_secs: u64) {
    let Some(dir) = dir else { return };
    if ttl_secs == 0 {
        return;
    }
    let path = dir.join("changelog-cache.json");
    let map = load(&path);
    *CACHE.lock().unwrap() = Some(State {
        path,
        ttl: ttl_secs,
        map,
    });
}

fn load(path: &Path) -> HashMap<String, Entry> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    let Ok(serde_json::Value::Object(obj)) = serde_json::from_str(&text) else {
        return HashMap::new();
    };
    let mut map = HashMap::new();
    for (repo, v) in obj {
        let Some(ts) = v.get("ts").and_then(|x| x.as_u64()) else {
            continue;
        };
        let text = match v.get("text") {
            Some(serde_json::Value::String(s)) => Some(s.clone()),
            _ => None,
        };
        map.insert(repo, Entry { text, ts });
    }
    map
}

/// `None` = not cached; `Some(None)` = cached "no changelog"; `Some(Some(_))` =
/// cached snippet.
fn get(repo: &str) -> Option<Option<String>> {
    let mut guard = CACHE.lock().unwrap();
    let state = guard.as_mut()?;
    let entry = state.map.get(repo)?;
    // Offline still serves a cached snippet past its TTL.
    if !crate::offline::enabled() && now_secs().saturating_sub(entry.ts) > state.ttl {
        return None;
    }
    Some(entry.text.clone())
}

fn put(repo: &str, text: Option<String>) {
    let mut guard = CACHE.lock().unwrap();
    let Some(state) = guard.as_mut() else {
        return;
    };
    if state.map.len() >= MAX_ENTRIES {
        let now = now_secs();
        let ttl = state.ttl;
        state.map.retain(|_, e| now.saturating_sub(e.ts) <= ttl);
        if state.map.len() >= MAX_ENTRIES {
            return;
        }
    }
    state.map.insert(
        repo.to_string(),
        Entry {
            text,
            ts: now_secs(),
        },
    );
}

/// Persist the cache to disk (temp file + rename to avoid torn writes).
pub fn save() {
    let guard = CACHE.lock().unwrap();
    let Some(state) = guard.as_ref() else {
        return;
    };
    let mut out = serde_json::Map::new();
    for (repo, e) in &state.map {
        out.insert(
            repo.clone(),
            serde_json::json!({ "text": e.text, "ts": e.ts }),
        );
    }
    let text = serde_json::to_string(&serde_json::Value::Object(out)).unwrap_or_default();
    if let Some(parent) = state.path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = state
        .path
        .with_extension(format!("{}.tmp", std::process::id()));
    if std::fs::write(&tmp, &text).is_ok() {
        let _ = std::fs::rename(&tmp, &state.path);
    }
}

/// In-flight coalescer for changelog fetches: several dependencies can point
/// at the same GitHub repository, and the stage fetches them in parallel.
static FLIGHT: LazyLock<crate::flight::Coalescer<Option<String>>> =
    LazyLock::new(crate::flight::Coalescer::default);

/// Fetch a changelog snippet for `repo` (GitHub only), cached across runs.
/// Returns `None` if the repository is not on GitHub or has no recognisable
/// changelog file.
pub fn fetch(repo: &str) -> Option<String> {
    FLIGHT.run(repo, || fetch_cached(repo))
}

fn fetch_cached(repo: &str) -> Option<String> {
    if let Some(cached) = get(repo) {
        return cached;
    }
    let text = fetch_uncached(repo);
    put(repo, text.clone());
    text
}

fn fetch_uncached(repo: &str) -> Option<String> {
    let (owner, name) = github_owner_repo(repo)?;
    for file in FILES {
        if let Ok(text) = https_get(
            "raw.githubusercontent.com",
            &format!("/{owner}/{name}/HEAD/{file}"),
        ) {
            let trimmed: String = text.chars().take(MAX_CHARS).collect();
            return Some(trimmed);
        }
    }
    None
}

fn github_owner_repo(url: &str) -> Option<(String, String)> {
    let idx = url.find("github.com")?;
    let rest = &url[idx + "github.com".len()..];
    let rest = rest.trim_start_matches(['/', ':']);
    let mut parts = rest.split('/');
    let owner = parts.next()?;
    let name = parts.next()?.trim_end_matches(".git");
    if owner.is_empty() || name.is_empty() {
        return None;
    }
    Some((owner.to_string(), name.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_repo_parsed() {
        assert_eq!(
            github_owner_repo("https://github.com/rust-lang/rust.git"),
            Some(("rust-lang".to_string(), "rust".to_string()))
        );
        assert_eq!(
            github_owner_repo("git@github.com:foo/bar"),
            Some(("foo".to_string(), "bar".to_string()))
        );
        assert_eq!(github_owner_repo("https://gitlab.com/foo/bar"), None);
    }
}
