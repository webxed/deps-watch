//! Portable cache snapshot: `cache export` writes the registry, changelog, HTTP
//! and upgrade-note caches into one JSON file, and `cache import` merges such a
//! file back into a cache directory.
//!
//! The bundle is plain JSON so an air-gapped CI can seed its cache from an
//! artifact store, a committed file or a stdin pipe; `--offline` then runs the
//! whole scan without touching the network. Import merges instead of replacing:
//! an entry already on disk with an equal or newer `ts` wins, so a snapshot
//! never rolls a fresher local entry back.

use serde_json::{Map, Value};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Marker stored in every bundle so a foreign JSON file is rejected early.
pub const FORMAT: &str = "deps-watch-cache";
/// Bundle layout version; import accepts older bundles and rejects newer ones.
pub const VERSION: u64 = 1;

const REGISTRY_FILE: &str = "registry-cache.json";
const CHANGELOG_FILE: &str = "changelog-cache.json";
const HTTP_FILE: &str = "http-cache.json";
const NOTES_DIR: &str = "upgrade-notes";

/// How many entries each cache section contributed or received.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub registry: usize,
    pub changelog: usize,
    pub http: usize,
    pub notes: usize,
}

impl Summary {
    pub fn total(&self) -> usize {
        self.registry + self.changelog + self.http + self.notes
    }

    /// One-line description for CLI progress on stderr.
    pub fn describe(&self) -> String {
        format!(
            "registry {}, changelog {}, http {}, upgrade-notes {} ({} entries)",
            self.registry,
            self.changelog,
            self.http,
            self.notes,
            self.total()
        )
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Build the bundle for `dir` and return its counts together with the JSON text.
pub fn export_to_string(dir: &Path) -> Result<(Summary, String), String> {
    if !dir.is_dir() {
        return Err(format!("{}: cache directory not found", dir.display()));
    }
    let registry = read_object(&dir.join(REGISTRY_FILE));
    let changelog = read_object(&dir.join(CHANGELOG_FILE));
    let http = read_object(&dir.join(HTTP_FILE));
    let notes = read_notes(&dir.join(NOTES_DIR));
    let summary = Summary {
        registry: registry.len(),
        changelog: changelog.len(),
        http: http.len(),
        notes: notes.len(),
    };

    let mut root = Map::new();
    root.insert("format".to_string(), Value::String(FORMAT.to_string()));
    root.insert("version".to_string(), Value::from(VERSION));
    root.insert("created".to_string(), Value::from(now_secs()));
    root.insert("registry".to_string(), Value::Object(registry));
    root.insert("changelog".to_string(), Value::Object(changelog));
    root.insert("http".to_string(), Value::Object(http));
    root.insert("upgrade_notes".to_string(), Value::Object(notes));

    let text = serde_json::to_string_pretty(&Value::Object(root))
        .map_err(|e| format!("cannot encode cache bundle: {e}"))?;
    Ok((summary, text))
}

/// Write a bundle to `path` via a temp file, so a reader never sees a torn file.
pub fn write_snapshot(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    if std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(path);
        std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// Merge a bundle's JSON text into the cache under `dir`.
pub fn import_text(text: &str, dir: &Path) -> Result<Summary, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|e| format!("not a cache bundle: {e}"))?;
    let object = match &value {
        Value::Object(object) => object,
        _ => return Err("not a cache bundle: expected a JSON object".to_string()),
    };
    match object.get("format").and_then(Value::as_str) {
        Some(FORMAT) => {}
        Some(other) => {
            return Err(format!(
                "not a deps-watch cache bundle: found format {other:?}"
            ));
        }
        None => return Err("not a deps-watch cache bundle: missing `format`".to_string()),
    }
    let version = object.get("version").and_then(Value::as_u64).unwrap_or(0);
    if version > VERSION {
        return Err(format!(
            "cache bundle version {version} is newer than this binary supports ({VERSION})"
        ));
    }

    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let registry = merge_section(&dir.join(REGISTRY_FILE), object.get("registry"))?;
    let changelog = merge_section(&dir.join(CHANGELOG_FILE), object.get("changelog"))?;
    let http = merge_section(&dir.join(HTTP_FILE), object.get("http"))?;
    let notes = import_notes(&dir.join(NOTES_DIR), object.get("upgrade_notes"))?;
    Ok(Summary {
        registry,
        changelog,
        http,
        notes,
    })
}

/// Merge one timestamped cache file; returns how many entries were written.
fn merge_section(path: &Path, incoming: Option<&Value>) -> Result<usize, String> {
    let Some(Value::Object(incoming)) = incoming else {
        return Ok(0);
    };
    if incoming.is_empty() {
        return Ok(0);
    }
    let mut merged = read_object(path);
    let mut written = 0;
    for (key, entry) in incoming {
        if let Some(existing) = merged.get(key)
            && entry_ts(existing) >= entry_ts(entry)
        {
            continue;
        }
        merged.insert(key.clone(), entry.clone());
        written += 1;
    }
    if written > 0 {
        write_json(path, &Value::Object(merged))?;
    }
    Ok(written)
}

fn import_notes(dir: &Path, incoming: Option<&Value>) -> Result<usize, String> {
    let Some(Value::Object(incoming)) = incoming else {
        return Ok(0);
    };
    if incoming.is_empty() {
        return Ok(0);
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut written = 0;
    for (name, content) in incoming {
        let Some(content) = content.as_str() else {
            continue;
        };
        if !safe_note_name(name) {
            return Err(format!(
                "cache bundle has an unsafe upgrade-note name: {name:?}"
            ));
        }
        let path = dir.join(name);
        if std::fs::read_to_string(&path).ok().as_deref() == Some(content) {
            continue;
        }
        std::fs::write(&path, content).map_err(|e| format!("{}: {e}", path.display()))?;
        written += 1;
    }
    Ok(written)
}

/// Notes are cached as `<sha256>.html`; only plain filenames are accepted so an
/// imported bundle can never write outside `upgrade-notes/`.
fn safe_note_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn entry_ts(value: &Value) -> u64 {
    value.get("ts").and_then(Value::as_u64).unwrap_or(0)
}

fn read_object(path: &Path) -> Map<String, Value> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Map::new();
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(object)) => object,
        _ => Map::new(),
    }
}

fn read_notes(dir: &Path) -> Map<String, Value> {
    let mut notes = Map::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return notes;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !safe_note_name(name) || !entry.path().is_file() {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        notes.insert(name.to_string(), Value::String(content));
    }
    notes
}

fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|e| format!("cannot encode {}: {e}", path.display()))?;
    write_snapshot(path, &text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("deps-watch-bundle-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(dir: &Path, name: &str, text: &str) {
        std::fs::write(dir.join(name), text).unwrap();
    }

    #[test]
    fn roundtrip_moves_every_section_into_a_fresh_directory() {
        let src = temp_dir("src");
        write(
            &src,
            REGISTRY_FILE,
            r#"{"npm:public:react":{"version":"19.0.0","repo":null,"ts":100}}"#,
        );
        write(
            &src,
            CHANGELOG_FILE,
            r#"{"facebook/react":{"text":"notes","ts":100}}"#,
        );
        write(
            &src,
            HTTP_FILE,
            r#"{"https://r.test/a":{"etag":"\"e\"","last_modified":null,"body":"payload","ts":100}}"#,
        );
        std::fs::create_dir_all(src.join(NOTES_DIR)).unwrap();
        write(&src.join(NOTES_DIR), "abc.html", "<h1>node</h1>");

        let (summary, text) = export_to_string(&src).unwrap();
        assert_eq!(
            summary,
            Summary {
                registry: 1,
                changelog: 1,
                http: 1,
                notes: 1
            }
        );
        assert!(text.contains(FORMAT));

        let dst = temp_dir("dst");
        let imported = import_text(&text, &dst).unwrap();
        assert_eq!(imported, summary);

        let registry = read_object(&dst.join(REGISTRY_FILE));
        assert_eq!(
            registry
                .get("npm:public:react")
                .unwrap()
                .get("version")
                .unwrap(),
            "19.0.0"
        );
        let http = read_object(&dst.join(HTTP_FILE));
        assert_eq!(
            http.get("https://r.test/a").unwrap().get("body").unwrap(),
            "payload"
        );
        assert_eq!(
            std::fs::read_to_string(dst.join(NOTES_DIR).join("abc.html")).unwrap(),
            "<h1>node</h1>"
        );

        let _ = std::fs::remove_dir_all(&src);
        let _ = std::fs::remove_dir_all(&dst);
    }

    #[test]
    fn import_keeps_newer_local_entries_and_adds_the_rest() {
        let dst = temp_dir("merge");
        write(
            &dst,
            REGISTRY_FILE,
            r#"{"k:public:a":{"version":"local-new","repo":null,"ts":300},
                "k:public:b":{"version":"local-only","repo":null,"ts":10}}"#,
        );
        let bundle = format!(
            r#"{{"format":"{FORMAT}","version":1,
                 "registry":{{"k:public:a":{{"version":"snapshot-old","repo":null,"ts":100}},
                                "k:public:c":{{"version":"snapshot-new","repo":null,"ts":200}}}}}}"#
        );
        let summary = import_text(&bundle, &dst).unwrap();
        assert_eq!(summary.registry, 1);

        let registry = read_object(&dst.join(REGISTRY_FILE));
        assert_eq!(
            registry.get("k:public:a").unwrap().get("version").unwrap(),
            "local-new"
        );
        assert_eq!(
            registry.get("k:public:b").unwrap().get("version").unwrap(),
            "local-only"
        );
        assert_eq!(
            registry.get("k:public:c").unwrap().get("version").unwrap(),
            "snapshot-new"
        );

        let _ = std::fs::remove_dir_all(&dst);
    }

    #[test]
    fn rejects_foreign_and_newer_bundles() {
        let dir = temp_dir("reject");
        let foreign = import_text(r#"{"format":"something-else","version":1}"#, &dir).unwrap_err();
        assert!(foreign.contains("format"), "{foreign}");

        let newer =
            import_text(&format!(r#"{{"format":"{FORMAT}","version":999}}"#), &dir).unwrap_err();
        assert!(newer.contains("999"), "{newer}");

        assert!(import_text("not json", &dir).is_err());
        assert!(export_to_string(&dir.join("misssing")).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_unsafe_note_names() {
        let dir = temp_dir("unsafe");
        let bundle = format!(
            r#"{{"format":"{FORMAT}","version":1,"upgrade_notes":{{"../escape.html":"x"}}}}"#
        );
        assert!(import_text(&bundle, &dir).is_err());
        assert!(!dir.parent().unwrap().join("escape.html").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
