//! Discover a Cargo registry mirror from `.cargo/config.toml`.
//!
//! Many teams redirect crates.io to a corporate sparse mirror:
//!
//! ```toml
//! [source.crates-io]
//! replace-with = "mirror"
//! [source.mirror]
//! registry = "sparse+https://mirror.example/index/"
//! ```
//!
//! When `--cargo-registry` is not given, deps-watch can honour that redirect
//! itself. Only **sparse** registries are accepted: the scanner speaks the
//! sparse protocol, and a git-index mirror would need a different layout.

use std::path::{Path, PathBuf};

/// Nearest `.cargo/config.toml`/`config` at or above `start`, if it redirects
/// crates.io to a sparse registry. Returns the `sparse+…` URL.
pub fn from_project(start: &Path) -> Option<String> {
    let file = find_config(start)?;
    let text = std::fs::read_to_string(file).ok()?;
    let value = toml::from_str::<toml::Value>(&text).ok()?;
    let source = value.get("source")?.as_table()?;
    let replace_with = source.get("crates-io")?.get("replace-with")?.as_str()?;
    let url = source
        .get(replace_with)?
        .get("registry")?
        .as_str()?;
    if url.starts_with("sparse+") {
        Some(url.to_string())
    } else {
        None
    }
}

fn find_config(start: &Path) -> Option<PathBuf> {
    let mut dir = Some(start);
    while let Some(d) = dir {
        for name in ["config.toml", "config"] {
            let path = d.join(".cargo").join(name);
            if path.is_file() {
                return Some(path);
            }
        }
        dir = d.parent();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("dw-cargo-{tag}-{}", std::process::id()))
    }

    #[test]
    fn discovers_sparse_mirror() {
        let root = tmp("mirror");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("proj/.cargo")).unwrap();
        std::fs::write(
            root.join("proj/.cargo/config.toml"),
            "[source.crates-io]\nreplace-with = \"mirror\"\n\n\
             [source.mirror]\nregistry = \"sparse+https://mirror.example/index/\"\n",
        )
        .unwrap();
        assert_eq!(
            from_project(&root.join("proj")).as_deref(),
            Some("sparse+https://mirror.example/index/")
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn git_registry_is_not_used() {
        let root = tmp("git");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("proj/.cargo")).unwrap();
        std::fs::write(
            root.join("proj/.cargo/config.toml"),
            "[source.crates-io]\nreplace-with = \"m\"\n[source.m]\nregistry = \"https://git.example/index\"\n",
        )
        .unwrap();
        // Only sparse registries are compatible; a git index yields None.
        assert_eq!(from_project(&root.join("proj")), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn config_without_redirect_returns_none() {
        let root = tmp("plain");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("proj/.cargo")).unwrap();
        std::fs::write(root.join("proj/.cargo/config.toml"), "[net]\nretry = 3\n").unwrap();
        assert_eq!(from_project(&root.join("proj")), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
