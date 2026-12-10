//! `--replay` answers from a recording and never opens a socket. The mode is
//! process-wide, so these tests live in their own binary and run serially.

use deps_watch::{http, replay};
use std::sync::{Mutex, MutexGuard};

static LOCK: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn recording(responses: serde_json::Value) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("deps-watch-replay-it-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("recording.json");
    let bundle = serde_json::json!({
        "format": replay::FORMAT,
        "version": replay::VERSION,
        "responses": responses,
    });
    std::fs::write(&path, serde_json::to_string(&bundle).unwrap()).unwrap();
    path
}

#[test]
fn replay_serves_recorded_responses_and_fails_on_a_miss() {
    let _guard = lock();
    let get = replay::get_key("https", "index.test", 443, "/api");
    let post = replay::post_key("POST", "https", "osv.test", 443, "/v1/query", "{\"q\":1}");
    let path = recording(serde_json::json!({
        get: "get-payload",
        post: "post-payload",
    }));

    replay::start_replay(&path).unwrap();
    assert!(replay::replaying());

    let body = http::https_get_addr("index.test", 443, "/api").unwrap();
    assert_eq!(body, "get-payload");

    let body =
        http::post_url("https://osv.test/v1/query", "application/json", "{\"q\":1}").unwrap();
    assert_eq!(body, "post-payload");

    let error = http::https_get_addr("index.test", 443, "/missing").unwrap_err();
    assert!(error.contains("replay:"), "{error}");

    replay::stop();
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}
