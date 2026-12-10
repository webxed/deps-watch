//! `--offline` never opens a socket: cached bodies are served, cache misses and
//! every POST fail loudly. The offline switch is process-wide, so these tests
//! live in their own binary and take a lock to run one at a time.

use deps_watch::{http, http_cache, offline};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

/// Serializes tests that flip the process-wide offline flag.
static OFFLINE_LOCK: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    OFFLINE_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn cache_dir(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("deps-watch-offline-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn offline_get_serves_cache_and_refuses_uncached() {
    let _guard = lock();
    let dir = cache_dir("get");
    http_cache::init(Some(dir.clone()));
    let url = "https://example.test:443/api";
    http_cache::put(url, Some("\"etag\""), None, "cached-body");

    offline::set(true);
    let body = http::https_get_addr("example.test", 443, "/api").unwrap();
    assert_eq!(body, "cached-body");

    let missing = http::https_get_addr("example.test", 443, "/missing");
    let error = missing.unwrap_err();
    assert!(error.contains("offline"), "{error}");

    // Writes never leave the process, cached or not.
    let post = http::post_url(url, "application/json", "{}");
    let error = post.unwrap_err();
    assert!(error.contains("offline"), "{error}");

    offline::set(false);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn offline_plain_http_get_uses_the_cache() {
    let _guard = lock();
    let dir = cache_dir("plain");
    http_cache::init(Some(dir.clone()));
    http_cache::put("http://mirror.test:80/index", Some("\"e\""), None, "plain");

    offline::set(true);
    let body = http::get_url("http://mirror.test:80/index").unwrap();
    assert_eq!(body, "plain");
    offline::set(false);
    let _ = std::fs::remove_dir_all(&dir);
}
