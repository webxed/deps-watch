//! System `hosts` file lookup for the direct path.
//!
//! The custom DNS resolver in [`crate::dns`] talks to the configured servers
//! directly, so it would also bypass the OS `hosts` file. This module restores
//! the usual order: static overrides (`--resolve`) first, then the hosts file,
//! then DNS.
//!
//! Only direct targets consult it. A proxy endpoint is resolved by the system
//! resolver, which already honours the hosts file.

use std::collections::HashMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// Explicit hosts file (`--hosts-file` / `DEPS_WATCH_HOSTS` / config).
static CONFIGURED: Mutex<Option<PathBuf>> = Mutex::new(None);

static CACHE: LazyLock<Mutex<Option<Cache>>> = LazyLock::new(|| Mutex::new(None));

/// Serialises tests that mutate the process-wide hosts override.
#[cfg(test)]
pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

struct Cache {
    path: PathBuf,
    mtime: Option<SystemTime>,
    map: HashMap<String, Vec<IpAddr>>,
}

/// Override the hosts file. `None` restores the OS default.
pub fn set_file(path: Option<PathBuf>) {
    *CONFIGURED.lock().unwrap() = path;
    // Force a reload on the next lookup so a path switch is never masked by a
    // stale cache entry.
    *CACHE.lock().unwrap() = None;
}

/// Canonical form used to key the incremental state: the resolved path plus
/// its modification time, so editing the file (even the OS default) changes
/// the key. A missing or unreadable file is marked as such.
pub fn signature() -> String {
    let path = path();
    let stamp = std::fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos().to_string())
        .unwrap_or_else(|| "missing".to_string());
    format!("{}@{stamp}", path.display())
}

/// The hosts file to read: the explicit override or the OS default.
pub fn path() -> PathBuf {
    if let Some(path) = CONFIGURED.lock().unwrap().clone() {
        return path;
    }
    default_path()
}

fn default_path() -> PathBuf {
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("SystemRoot") {
        return PathBuf::from(root)
            .join("System32")
            .join("drivers")
            .join("etc")
            .join("hosts");
    }
    PathBuf::from("/etc/hosts")
}

/// Look up `host` in the hosts file, returning every address listed for the
/// name in file order. Matching is case-insensitive and ignores a trailing dot.
///
/// The file is re-read when its modification time changes; a missing file
/// simply yields `None`.
pub fn lookup(host: &str) -> Option<Vec<IpAddr>> {
    let key = normalize(host);
    if key.is_empty() {
        return None;
    }
    let file = path();
    let mtime = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
    {
        let cache = CACHE.lock().unwrap();
        if let Some(cache) = cache.as_ref()
            && cache.path == file
            && cache.mtime == mtime
        {
            return cache.map.get(&key).cloned();
        }
    }
    let map = match std::fs::read_to_string(&file) {
        Ok(text) => parse(&text),
        Err(_) => HashMap::new(),
    };
    let result = map.get(&key).cloned();
    {
        let mut cache = CACHE.lock().unwrap();
        // Only store the entry if the configured path did not change while we
        // read the file; a concurrent `set_file` must not be masked.
        if path() == file {
            *cache = Some(Cache {
                path: file,
                mtime,
                map,
            });
        }
    }
    result
}

/// Normalise a host name for matching: trim, drop IPv6 brackets, drop a
/// trailing dot, lower-case.
fn normalize(host: &str) -> String {
    let host = host.trim();
    let host = host.strip_prefix('[').unwrap_or(host);
    let host = host.strip_suffix(']').unwrap_or(host);
    host.trim_end_matches('.').to_ascii_lowercase()
}

/// Parse a hosts file body into a name -> addresses map. Blank lines and
/// `#` comments are ignored; a line holds an address followed by one or more
/// names.
fn parse(text: &str) -> HashMap<String, Vec<IpAddr>> {
    let mut map: HashMap<String, Vec<IpAddr>> = HashMap::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("");
        let mut fields = line.split_whitespace();
        let Some(ip) = fields.next().and_then(|f| f.parse::<IpAddr>().ok()) else {
            continue;
        };
        for name in fields {
            let key = normalize(name);
            if key.is_empty() {
                continue;
            }
            let addrs = map.entry(key).or_default();
            if !addrs.contains(&ip) {
                addrs.push(ip);
            }
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> PathBuf {
        // `std::env::temp_dir()` may point outside the sandbox on Windows
        // (`TEMP=/tmp`), so keep test files inside the crate.
        std::env::current_dir()
            .unwrap()
            .join(".deps-watch-test-tmp")
    }

    fn tmp(tag: &str) -> PathBuf {
        let dir = dir();
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(format!(
            "hosts-{tag}-{}-{}.txt",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ))
    }

    /// Removes the shared test directory on drop. Every hosts test that touches
    /// it holds `TEST_LOCK`, and this guard is declared after the lock guard, so
    /// it drops (and cleans up) before the lock is released.
    struct TestDir;

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(dir());
        }
    }

    #[test]
    fn parses_comments_aliases_and_several_addresses() {
        let map = parse(
            "# comment\n\
             127.0.0.1 localhost loopback\n\
             \t10.0.0.5   goproxy.corp nexus.corp  # trailing\n\
             10.0.0.6 goproxy.corp\n\
             ::1 ip6-localhost\n\
             not-an-ip ignored\n\
             10.0.0.5 goproxy.corp\n",
        );
        assert_eq!(
            map.get("localhost"),
            Some(&vec!["127.0.0.1".parse::<IpAddr>().unwrap()])
        );
        assert_eq!(
            map.get("loopback"),
            Some(&vec!["127.0.0.1".parse::<IpAddr>().unwrap()])
        );
        assert_eq!(
            map.get("goproxy.corp"),
            Some(&vec![
                "10.0.0.5".parse::<IpAddr>().unwrap(),
                "10.0.0.6".parse::<IpAddr>().unwrap(),
            ])
        );
        assert_eq!(
            map.get("ip6-localhost"),
            Some(&vec!["::1".parse::<IpAddr>().unwrap()])
        );
        assert!(!map.contains_key("ignored"));
    }

    #[test]
    fn lookup_reads_the_configured_file() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _dir = TestDir;
        let path = tmp("read");
        std::fs::write(&path, "10.1.2.3 dev.internal\n").unwrap();
        set_file(Some(path.clone()));
        assert_eq!(
            lookup("DEV.INTERNAL."),
            Some(vec!["10.1.2.3".parse::<IpAddr>().unwrap()])
        );
        // An unknown name is not an error, just no answer.
        assert_eq!(lookup("missing.internal"), None);
        let _ = std::fs::remove_file(&path);
        set_file(None);
    }

    #[test]
    fn missing_file_yields_none() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _dir = TestDir;
        set_file(Some(tmp("does-not-exist")));
        assert_eq!(lookup("anything"), None);
        set_file(None);
    }

    #[test]
    fn signature_tracks_path_and_mtime() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _dir = TestDir;
        let path = tmp("signature");
        std::fs::write(&path, "10.0.0.1 svc.internal\n").unwrap();
        set_file(Some(path.clone()));
        let first = signature();
        assert!(first.starts_with(&path.display().to_string()));
        assert!(!first.ends_with("@missing"));
        // Editing the file (and bumping its mtime) changes the key.
        std::fs::write(&path, "10.0.0.2 svc.internal\n").unwrap();
        let now = SystemTime::now();
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(now + std::time::Duration::from_secs(1))
            .unwrap();
        assert_ne!(first, signature());
        let _ = std::fs::remove_file(&path);
        set_file(None);
    }

    #[test]
    fn signature_marks_a_missing_file() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _dir = TestDir;
        set_file(Some(tmp("signature-missing")));
        assert!(signature().ends_with("@missing"));
        set_file(None);
    }

    #[test]
    fn reloads_when_the_file_changes() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _dir = TestDir;
        let path = tmp("reload");
        std::fs::write(&path, "10.0.0.1 svc.internal\n").unwrap();
        set_file(Some(path.clone()));
        assert_eq!(
            lookup("svc.internal"),
            Some(vec!["10.0.0.1".parse::<IpAddr>().unwrap()])
        );
        // Bump the mtime explicitly so the change is visible even on coarse
        // filesystems.
        std::fs::write(&path, "10.0.0.2 svc.internal\n").unwrap();
        let now = SystemTime::now();
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(now + std::time::Duration::from_secs(1))
            .unwrap();
        assert_eq!(
            lookup("svc.internal"),
            Some(vec!["10.0.0.2".parse::<IpAddr>().unwrap()])
        );
        let _ = std::fs::remove_file(&path);
        set_file(None);
    }
}
