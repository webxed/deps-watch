//! Record and replay HTTP responses for deterministic scans.
//!
//! `--record FILE` stores every reply, keyed by method, URL and (for writes) a
//! hash of the request body. `--replay FILE` answers the same requests from that
//! file and never opens a socket; a missing key is a hard error, so a replay
//! cannot silently fall back to the network. The file is plain JSON, so it can be
//! committed as a regression fixture or attached to a bug report.
//!
//! Recording is process-wide and merged with an existing file: running the same
//! scan twice extends the recording instead of replacing it.
//!
//! Metadata-only recording stores a SHA-256 and byte length per response instead
//! of the body, so a trace never keeps sensitive payloads. Such a file is marked
//! `metadata_only` and is rejected by replay, which cannot answer without bodies.

use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

/// Marker stored in every recording so a foreign JSON file is rejected early.
pub const FORMAT: &str = "deps-watch-replay";
/// Layout version; replay accepts older files and rejects newer ones.
pub const VERSION: u64 = 1;

enum Mode {
    Off,
    Record {
        path: PathBuf,
        responses: BTreeMap<String, String>,
        metadata_only: bool,
    },
    Replay {
        responses: BTreeMap<String, String>,
    },
}

static MODE: LazyLock<Mutex<Mode>> = LazyLock::new(|| Mutex::new(Mode::Off));

fn lock() -> std::sync::MutexGuard<'static, Mode> {
    MODE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Key for a GET: `GET <scheme>://<host>:<port><path>`.
pub fn get_key(scheme: &str, host: &str, port: u16, path: &str) -> String {
    format!("GET {scheme}://{host}:{port}{path}")
}

/// Key for a write: method, URL and a body hash so different payloads (batch
/// chunks) never collide.
pub fn post_key(
    method: &str,
    scheme: &str,
    host: &str,
    port: u16,
    path: &str,
    body: &str,
) -> String {
    format!(
        "{method} {scheme}://{host}:{port}{path} sha256:{}",
        crate::upgrade::sha256_hex(body.as_bytes())
    )
}

/// Start recording into `path`, keeping any responses already in that file.
/// `metadata_only` stores a digest and length instead of the body; an existing
/// file must match that choice, so bodies and descriptors never mix.
pub fn start_record(path: &Path, metadata_only: bool) -> Result<(), String> {
    let responses = if path.exists() {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let existing = parse(&text)?;
        if existing.metadata_only != metadata_only {
            let kind = if existing.metadata_only {
                "metadata-only"
            } else {
                "full"
            };
            return Err(format!(
                "{}: existing recording is {kind}; use a different FILE or a matching mode",
                path.display()
            ));
        }
        existing.responses
    } else {
        BTreeMap::new()
    };
    *lock() = Mode::Record {
        path: path.to_path_buf(),
        responses,
        metadata_only,
    };
    Ok(())
}

/// Start answering from `path`; a missing or empty file is an error.
pub fn start_replay(path: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let recording = parse(&text)?;
    if recording.metadata_only {
        return Err(format!(
            "{}: metadata-only recording stores no bodies and cannot be replayed",
            path.display()
        ));
    }
    if recording.responses.is_empty() {
        return Err(format!("{}: no recorded responses", path.display()));
    }
    *lock() = Mode::Replay {
        responses: recording.responses,
    };
    Ok(())
}

/// In replay mode, answer `key` from the recording (or fail loudly); `None`
/// means "not replaying, do the real request".
pub fn replay(key: &str) -> Option<Result<String, String>> {
    match &*lock() {
        Mode::Replay { responses } => Some(
            responses
                .get(key)
                .cloned()
                .ok_or_else(|| format!("replay: no recorded response for {key}")),
        ),
        _ => None,
    }
}

/// Store a successful reply while recording; a no-op in any other mode.
/// In metadata-only mode the body is replaced by a digest and its byte length.
pub fn record(key: &str, body: &str) {
    if let Mode::Record {
        responses,
        metadata_only,
        ..
    } = &mut *lock()
    {
        let stored = if *metadata_only {
            describe_body(body)
        } else {
            body.to_string()
        };
        responses.insert(key.to_string(), stored);
    }
}

/// `sha256:<hex> bytes:<len>` — enough to fingerprint a reply without keeping it.
fn describe_body(body: &str) -> String {
    format!(
        "sha256:{} bytes:{}",
        crate::upgrade::sha256_hex(body.as_bytes()),
        body.len()
    )
}

pub fn recording() -> bool {
    matches!(&*lock(), Mode::Record { .. })
}

pub fn replaying() -> bool {
    matches!(&*lock(), Mode::Replay { .. })
}

/// Return to plain network mode (used by tests).
pub fn stop() {
    *lock() = Mode::Off;
}

/// Persist a recording to its file. Replay and off modes are a no-op.
pub fn flush() -> Result<(), String> {
    let guard = lock();
    let Mode::Record {
        path,
        responses,
        metadata_only,
    } = &*guard
    else {
        return Ok(());
    };
    let mut root = Map::new();
    root.insert("format".to_string(), Value::String(FORMAT.to_string()));
    root.insert("version".to_string(), Value::from(VERSION));
    if *metadata_only {
        root.insert("metadata_only".to_string(), Value::Bool(true));
    }
    let mut map = Map::new();
    for (key, body) in responses {
        map.insert(key.clone(), Value::String(body.clone()));
    }
    root.insert("responses".to_string(), Value::Object(map));
    let text = serde_json::to_string_pretty(&Value::Object(root))
        .map_err(|e| format!("cannot encode recording: {e}"))?;
    crate::cache_bundle::write_snapshot(path, &text)
}

struct Recording {
    metadata_only: bool,
    responses: BTreeMap<String, String>,
}

fn parse(text: &str) -> Result<Recording, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("not a recording: {e}"))?;
    let object = match &value {
        Value::Object(object) => object,
        _ => return Err("not a recording: expected a JSON object".to_string()),
    };
    match object.get("format").and_then(Value::as_str) {
        Some(FORMAT) => {}
        Some(other) => {
            return Err(format!(
                "not a deps-watch recording: found format {other:?}"
            ));
        }
        None => return Err("not a deps-watch recording: missing `format`".to_string()),
    }
    let version = object.get("version").and_then(Value::as_u64).unwrap_or(0);
    if version > VERSION {
        return Err(format!(
            "recording version {version} is newer than this binary supports ({VERSION})"
        ));
    }
    let metadata_only = object
        .get("metadata_only")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut responses = BTreeMap::new();
    if let Some(Value::Object(map)) = object.get("responses") {
        for (key, body) in map {
            if let Some(body) = body.as_str() {
                responses.insert(key.clone(), body.to_string());
            }
        }
    }
    Ok(Recording {
        metadata_only,
        responses,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Modes are process-wide, so tests that flip them must not run in parallel.
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn test_guard() -> std::sync::MutexGuard<'static, ()> {
        TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("deps-watch-replay-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        dir.join(format!("{name}.json"))
    }

    #[test]
    fn keys_do_not_collide_across_methods_and_bodies() {
        let _guard = test_guard();
        let get = get_key("https", "r.test", 443, "/a");
        let post1 = post_key("POST", "https", "r.test", 443, "/q", "one");
        let post2 = post_key("POST", "https", "r.test", 443, "/q", "two");
        assert_eq!(get, "GET https://r.test:443/a");
        assert!(post1.starts_with("POST https://r.test:443/q sha256:"));
        assert_ne!(post1, post2);
    }

    #[test]
    fn record_flush_and_replay_round_trip() {
        let _guard = test_guard();
        let path = temp_path("roundtrip");
        let _ = std::fs::remove_file(&path);
        start_record(&path, false).unwrap();
        let key = get_key("https", "r.test", 443, "/api");
        record(&key, "payload");
        flush().unwrap();

        // The recording is valid JSON with our marker.
        let text = std::fs::read_to_string(&path).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["format"], FORMAT);
        assert_eq!(value["responses"][&key], "payload");

        start_replay(&path).unwrap();
        assert_eq!(replay(&key).unwrap().unwrap(), "payload");
        let missing = replay(&get_key("https", "r.test", 443, "/nope")).unwrap();
        assert!(missing.unwrap_err().contains("replay:"));

        // A second record pass extends the same file instead of dropping keys.
        start_record(&path, false).unwrap();
        record(&get_key("https", "r.test", 443, "/two"), "second");
        flush().unwrap();
        start_replay(&path).unwrap();
        assert_eq!(replay(&key).unwrap().unwrap(), "payload");
        assert_eq!(
            replay(&get_key("https", "r.test", 443, "/two"))
                .unwrap()
                .unwrap(),
            "second"
        );

        off();
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn rejects_foreign_and_empty_recordings() {
        let _guard = test_guard();
        let path = temp_path("foreign");
        std::fs::write(&path, r#"{"format":"something-else","version":1}"#).unwrap();
        assert!(start_replay(&path).unwrap_err().contains("format"));

        std::fs::write(&path, format!(r#"{{"format":"{FORMAT}","version":9}}"#)).unwrap();
        assert!(start_replay(&path).unwrap_err().contains("9"));

        std::fs::write(
            &path,
            format!(r#"{{"format":"{FORMAT}","version":1,"responses":{{}}}}"#),
        )
        .unwrap();
        assert!(start_replay(&path).unwrap_err().contains("no recorded"));

        off();
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn metadata_only_recording_stores_a_digest_and_rejects_replay() {
        let _guard = test_guard();
        let path = temp_path("metadata");
        let _ = std::fs::remove_file(&path);
        start_record(&path, true).unwrap();
        let key = get_key("https", "r.test", 443, "/secret");
        record(&key, "top-secret-body");
        flush().unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("top-secret-body"), "body must not be stored");
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["metadata_only"], true);
        let stored = value["responses"][&key].as_str().unwrap();
        assert!(stored.starts_with("sha256:"), "got {stored}");
        assert!(stored.contains(" bytes:15"), "got {stored}");

        // A metadata-only trace cannot answer a replay.
        let error = start_replay(&path).unwrap_err();
        assert!(error.contains("metadata-only"), "got {error}");

        // Switching modes on an existing file is rejected, not silently mixed.
        let error = start_record(&path, false).unwrap_err();
        assert!(error.contains("metadata-only"), "got {error}");

        off();
        let _ = std::fs::remove_file(&path);
    }

    /// Reset the process-wide mode; tests in this module share it.
    fn off() {
        *lock() = Mode::Off;
    }
}
