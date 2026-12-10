//! Conditional HTTP cache: `ETag` / `Last-Modified` revalidation of GET bodies.
//!
//! Registry feeds are big and stable (a single npm packument can reach several
//! MiB). The last body per URL is kept on disk together with its validators;
//! the next request sends `If-None-Match` / `If-Modified-Since`, and a
//! `304 Not Modified` answers straight from the cached bytes. A body is never
//! served without a successful revalidation, so this cache adds no staleness —
//! it only saves bandwidth.
//!
//! Only responses that carry at least one validator are stored: without one a
//! cached body could never be revalidated, so it would be dead weight.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// Hard cap on cached URLs; the least recently revalidated go first.
const MAX_ENTRIES: usize = 256;
/// Hard cap on total cached body bytes.
const MAX_BYTES: usize = 32 * 1024 * 1024;
/// Bodies larger than this are not cached (a 10 MiB packument still fits).
const MAX_ENTRY_BYTES: usize = 16 * 1024 * 1024;
/// Entries not revalidated for this long are dropped on save.
const MAX_AGE_SECS: u64 = 7 * 24 * 60 * 60;

/// Hard cap on a derived payload; oversized ones are simply not cached.
const MAX_DERIVED_BYTES: usize = 16 * 1024;

pub struct Entry {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub body: String,
    /// Parsed view of `body` (e.g. `latest version`, an advisory), keyed by a
    /// caller-chosen `shape`. A fresh `200` body clears it, so it can never
    /// describe bytes that have since changed.
    derived: Option<Derived>,
    ts: u64,
}

#[derive(Clone)]
struct Derived {
    shape: String,
    json: String,
}

struct State {
    path: PathBuf,
    map: HashMap<String, Entry>,
    bytes: usize,
}

static CACHE: LazyLock<Mutex<Option<State>>> = LazyLock::new(|| Mutex::new(None));

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Load `<dir>/http-cache.json` and enable conditional caching. A missing
/// directory leaves the cache off, which is what `--no-cache` ends up doing.
pub fn init(dir: Option<PathBuf>) {
    let Some(dir) = dir else { return };
    let path = dir.join("http-cache.json");
    let mut map = load(&path);
    let mut bytes = map.values().map(|e| e.body.len()).sum();
    prune(&mut map, &mut bytes);
    *CACHE.lock().unwrap() = Some(State { path, map, bytes });
}

/// `If-None-Match` / `If-Modified-Since` headers for `url`, or an empty string
/// when there is nothing to revalidate.
pub fn conditional_headers(url: &str) -> String {
    let guard = CACHE.lock().unwrap();
    let Some(state) = guard.as_ref() else {
        return String::new();
    };
    let Some(entry) = state.map.get(url) else {
        return String::new();
    };
    let mut out = String::new();
    if let Some(etag) = &entry.etag {
        out.push_str("If-None-Match: ");
        out.push_str(etag);
        out.push_str("\r\n");
    }
    if let Some(last_modified) = &entry.last_modified {
        out.push_str("If-Modified-Since: ");
        out.push_str(last_modified);
        out.push_str("\r\n");
    }
    out
}

/// Cached body for `url` (used to answer a `304 Not Modified`).
pub fn body(url: &str) -> Option<String> {
    let guard = CACHE.lock().unwrap();
    guard.as_ref()?.map.get(url).map(|e| e.body.clone())
}

/// Cached derived value for `url` when its `shape` matches. It is present only
/// while the raw body is still the one the value was parsed from (a fresh `200`
/// body clears it), so a warm `304` scan can reuse it without any staleness.
pub fn derived(url: &str, shape: &str) -> Option<String> {
    let guard = CACHE.lock().unwrap();
    let entry = guard.as_ref()?.map.get(url)?;
    let d = entry.derived.as_ref()?;
    (d.shape == shape).then(|| d.json.clone())
}

/// Remember the parsed `json` derived from `url`'s current body under `shape`.
/// Requires an existing cached entry: bodies without validators are not stored,
/// so there is nothing to attach a derived value to.
pub fn remember_derived(url: &str, shape: &str, json: String) {
    if json.len() > MAX_DERIVED_BYTES {
        return;
    }
    let mut guard = CACHE.lock().unwrap();
    let Some(state) = guard.as_mut() else { return };
    if let Some(entry) = state.map.get_mut(url) {
        entry.derived = Some(Derived {
            shape: shape.to_string(),
            json,
        });
    }
}

/// Mark `url` as just revalidated, so it is not evicted before fresher entries.
pub fn refresh(url: &str) {
    let mut guard = CACHE.lock().unwrap();
    let Some(state) = guard.as_mut() else { return };
    if let Some(entry) = state.map.get_mut(url) {
        entry.ts = now_secs();
    }
}

/// Store the body and validators of a fresh `200` reply for `url`.
///
/// A reply without validators is not stored: it could never answer a 304.
pub fn put(url: &str, etag: Option<&str>, last_modified: Option<&str>, body: &str) {
    if etag.is_none() && last_modified.is_none() {
        return;
    }
    if body.len() > MAX_ENTRY_BYTES {
        return;
    }
    let mut guard = CACHE.lock().unwrap();
    let Some(state) = guard.as_mut() else { return };
    if let Some(old) = state.map.remove(url) {
        state.bytes = state.bytes.saturating_sub(old.body.len());
    }
    state.bytes += body.len();
    state.map.insert(
        url.to_string(),
        Entry {
            etag: etag.map(String::from),
            last_modified: last_modified.map(String::from),
            body: body.to_string(),
            // A new body invalidates any previously parsed view.
            derived: None,
            ts: now_secs(),
        },
    );
    prune(&mut state.map, &mut state.bytes);
}

/// Persist the cache to disk (temp file + rename to avoid torn writes).
pub fn save() {
    let mut guard = CACHE.lock().unwrap();
    let Some(state) = guard.as_mut() else { return };
    prune(&mut state.map, &mut state.bytes);
    let mut out = serde_json::Map::new();
    for (url, entry) in &state.map {
        out.insert(
            url.clone(),
            serde_json::json!({
                "etag": entry.etag,
                "last_modified": entry.last_modified,
                "body": entry.body,
                "derived": entry.derived.as_ref().map(|d| serde_json::json!({
                    "shape": d.shape,
                    "json": d.json,
                })),
                "ts": entry.ts,
            }),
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

fn load(path: &Path) -> HashMap<String, Entry> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    let Ok(serde_json::Value::Object(obj)) = serde_json::from_str(&text) else {
        return HashMap::new();
    };
    let now = now_secs();
    // Offline serves stale bytes: an imported snapshot must survive the age cut
    // so an air-gapped scan can answer from it.
    let keep_stale = crate::offline::enabled();
    obj.iter()
        .filter_map(|(url, entry)| {
            let ts = entry.get("ts").and_then(|v| v.as_u64())?;
            if !keep_stale && now.saturating_sub(ts) > MAX_AGE_SECS {
                return None;
            }
            let body = entry.get("body").and_then(|v| v.as_str())?.to_string();
            if body.len() > MAX_ENTRY_BYTES {
                return None;
            }
            Some((
                url.clone(),
                Entry {
                    etag: entry.get("etag").and_then(|v| v.as_str()).map(String::from),
                    last_modified: entry
                        .get("last_modified")
                        .and_then(|v| v.as_str())
                        .map(String::from),
                    body,
                    derived: entry.get("derived").and_then(|d| {
                        let json = d.get("json")?.as_str()?.to_string();
                        // A payload that grew past the cap on disk is no better
                        // than one that was too big to store.
                        if json.len() > MAX_DERIVED_BYTES {
                            return None;
                        }
                        Some(Derived {
                            shape: d.get("shape")?.as_str()?.to_string(),
                            json,
                        })
                    }),
                    ts,
                },
            ))
        })
        .collect()
}

/// Drop expired entries, then evict the least recently revalidated until the
/// entry and byte caps are met.
fn prune(map: &mut HashMap<String, Entry>, bytes: &mut usize) {
    let now = now_secs();
    // Offline keeps aged bodies: they are the only data an air-gapped scan has.
    if !crate::offline::enabled() {
        map.retain(|_, e| now.saturating_sub(e.ts) <= MAX_AGE_SECS);
    }
    *bytes = map.values().map(|e| e.body.len()).sum();
    while map.len() > MAX_ENTRIES || *bytes > MAX_BYTES {
        let Some(oldest) = map
            .iter()
            .min_by_key(|(_, e)| e.ts)
            .map(|(url, _)| url.clone())
        else {
            break;
        };
        if let Some(removed) = map.remove(&oldest) {
            *bytes = bytes.saturating_sub(removed.body.len());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_dir() -> PathBuf {
        std::env::temp_dir().join(format!("deps-watch-http-cache-{}", std::process::id()))
    }

    #[test]
    fn stores_revalidates_and_reloads_a_body() {
        let dir = test_dir();
        let _ = std::fs::remove_dir_all(&dir);
        init(Some(dir.clone()));

        // Without validators nothing is stored.
        put("https://example.test/none", None, None, "ignored");
        assert!(body("https://example.test/none").is_none());
        assert_eq!(conditional_headers("https://example.test/none"), "");

        put("https://example.test/a", Some("\"v1\""), None, "payload");
        assert_eq!(body("https://example.test/a").as_deref(), Some("payload"));
        assert_eq!(
            conditional_headers("https://example.test/a"),
            "If-None-Match: \"v1\"\r\n"
        );

        // A derived (parsed) view is reused while the body stays put and is
        // dropped the moment a fresh body replaces it.
        remember_derived("https://example.test/a", "shape-a", "{\"v\":1}".to_string());
        assert_eq!(
            derived("https://example.test/a", "shape-a").as_deref(),
            Some("{\"v\":1}")
        );
        assert!(derived("https://example.test/a", "shape-b").is_none());

        put(
            "https://example.test/b",
            None,
            Some("Wed, 21 Oct 2015 07:28:00 GMT"),
            "second",
        );
        assert_eq!(
            conditional_headers("https://example.test/b"),
            "If-Modified-Since: Wed, 21 Oct 2015 07:28:00 GMT\r\n"
        );

        // Oversized bodies are skipped, not truncated.
        let huge = "x".repeat(MAX_ENTRY_BYTES + 1);
        put("https://example.test/huge", Some("\"v1\""), None, &huge);
        assert!(body("https://example.test/huge").is_none());

        refresh("https://example.test/a");
        save();

        // A fresh process loads the saved entries back.
        *CACHE.lock().unwrap() = None;
        init(Some(dir.clone()));
        assert_eq!(body("https://example.test/a").as_deref(), Some("payload"));
        assert_eq!(body("https://example.test/b").as_deref(), Some("second"));
        // The derived view survives the save/load round-trip.
        assert_eq!(
            derived("https://example.test/a", "shape-a").as_deref(),
            Some("{\"v\":1}")
        );
        // A new body (a real `200`) invalidates it.
        put("https://example.test/a", Some("\"v2\""), None, "payload2");
        assert!(derived("https://example.test/a", "shape-a").is_none());

        *CACHE.lock().unwrap() = None;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_evicts_the_oldest_entries() {
        let mut map = HashMap::new();
        let now = now_secs();
        let count = MAX_ENTRIES + 5;
        for i in 0..count {
            map.insert(
                format!("url-{i}"),
                Entry {
                    etag: Some("e".into()),
                    last_modified: None,
                    body: "b".into(),
                    derived: None,
                    // `url-0` is the oldest, `url-{count-1}` the newest.
                    ts: now.saturating_sub((count - i) as u64),
                },
            );
        }
        let mut bytes = map.values().map(|e| e.body.len()).sum();
        prune(&mut map, &mut bytes);
        assert_eq!(map.len(), MAX_ENTRIES);
        assert!(!map.contains_key("url-0"));
        assert!(map.contains_key(&format!("url-{}", count - 1)));
    }

    #[test]
    fn load_drops_oversized_derived_but_keeps_body() {
        let dir =
            std::env::temp_dir().join(format!("deps-watch-http-cache-load-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("http-cache.json");
        let huge = "x".repeat(MAX_DERIVED_BYTES + 1);
        let file = serde_json::json!({
            "https://example.test/a": {
                "etag": "\"v1\"",
                "last_modified": null,
                "body": "payload",
                "derived": { "shape": "s", "json": huge },
                "ts": now_secs(),
            }
        });
        std::fs::write(&path, file.to_string()).unwrap();

        let map = load(&path);
        let entry = map.get("https://example.test/a").unwrap();
        assert_eq!(entry.body, "payload");
        assert!(entry.derived.is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
