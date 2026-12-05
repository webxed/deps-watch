//! Offline coverage checks for the pinned testbed corpus.
//!
//! The corpus is not committed. Materialize it first:
//!
//! ```text
//! testbed/fetch.sh            # or testbed\fetch.ps1
//! cargo test --test testbed -- --ignored --nocapture
//! ```
//!
//! Every fetched project must parse to at least its declared minimum of
//! dependencies and, when it declares any, expose its declared ecosystem. The
//! test is ignored by default so a clean checkout needs neither network access
//! nor the corpus.
//!
//! Environment:
//! - `TESTBED_DIR`    corpus location (default `testbed/corpus`)
//! - `TESTBED_STRICT` `1` requires every pinned project to be present
//! - `TESTBED_ONLINE` `1` also runs registry lookups through `scan::run`

use deps_watch::manifest;
use deps_watch::scan::{self, Options};
use std::collections::BTreeSet;
use std::env;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const ALL_ECOSYSTEMS: [&str; 9] = [
    "cargo", "pypi", "npm", "go", "composer", "nuget", "ruby", "maven", "pub",
];

#[derive(Debug)]
struct Project {
    slug: String,
    ecosystem: String,
    subdir: String,
    source: String,
    min_deps: usize,
}

fn projects() -> Vec<Project> {
    include_str!("../testbed/projects.tsv")
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let fields: Vec<&str> = line.split('|').collect();
            assert!(fields.len() >= 8, "malformed projects.tsv line: {line}");
            Some(Project {
                slug: fields[0].to_string(),
                ecosystem: fields[3].to_string(),
                subdir: fields[4].to_string(),
                source: fields[5].to_string(),
                min_deps: fields[6].parse().unwrap_or_else(|_| {
                    panic!("malformed min_deps in projects.tsv for {}", fields[0])
                }),
            })
        })
        .collect()
}

fn corpus_root() -> PathBuf {
    env::var_os("TESTBED_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("testbed/corpus"))
}

fn project_dir(root: &Path, project: &Project) -> PathBuf {
    if project.subdir == "." {
        root.join(&project.slug)
    } else {
        root.join(&project.slug).join(&project.subdir)
    }
}

fn flag(name: &str) -> bool {
    env::var(name).is_ok_and(|v| v == "1")
}

#[test]
#[ignore = "needs the fetched testbed corpus"]
fn pinned_corpus_covers_declared_ecosystems() {
    let root = corpus_root();
    let projects = projects();
    assert!(!projects.is_empty(), "testbed/projects.tsv is empty");

    let strict = flag("TESTBED_STRICT");
    if !root.is_dir() {
        eprintln!(
            "testbed corpus not found at {}; run testbed/fetch.sh (or fetch.ps1)",
            root.display()
        );
        eprintln!("projects pinned: {}", projects.len());
        return;
    }

    let mut scanned = 0usize;
    let mut missing: Vec<String> = Vec::new();
    let mut failures: Vec<String> = Vec::new();
    let mut ecosystems: BTreeSet<&'static str> = BTreeSet::new();

    eprintln!(
        "{:<18} {:<9} {:<8} {:>6} {:>4}",
        "project", "ecosystem", "source", "deps", "ecos"
    );
    for project in &projects {
        let dir = project_dir(&root, project);
        if !dir.is_dir() {
            missing.push(project.slug.clone());
            continue;
        }
        let deps = manifest::scan(&dir);
        if deps.len() < project.min_deps {
            failures.push(format!(
                "{}: parsed {} dependency(ies), expected at least {}",
                project.slug,
                deps.len(),
                project.min_deps
            ));
            continue;
        }
        let found: BTreeSet<&'static str> = deps.iter().map(|d| d.ecosystem).collect();
        if project.min_deps > 0 && !found.contains(project.ecosystem.as_str()) {
            failures.push(format!(
                "{}: expected ecosystem `{}`, parsed {:?}",
                project.slug, project.ecosystem, found
            ));
            continue;
        }
        ecosystems.extend(found.iter().copied());
        scanned += 1;
        eprintln!(
            "{:<18} {:<9} {:<8} {:>6} {:>4}",
            project.slug,
            project.ecosystem,
            project.source,
            deps.len(),
            found.len()
        );
    }

    assert!(
        failures.is_empty(),
        "{} project(s) failed:\n  {}",
        failures.len(),
        failures.join("\n  ")
    );
    assert!(
        scanned > 0,
        "corpus at {} holds no pinned project; run testbed/fetch.sh",
        root.display()
    );

    if !missing.is_empty() {
        eprintln!("\nnot fetched: {}", missing.join(", "));
        eprintln!("run testbed/fetch.sh to add them");
        assert!(
            !strict,
            "TESTBED_STRICT=1 but {} project(s) are missing: {}",
            missing.len(),
            missing.join(", ")
        );
    }

    if strict {
        for eco in ALL_ECOSYSTEMS {
            assert!(
                ecosystems.contains(eco),
                "ecosystem `{eco}` is not represented in the strict corpus"
            );
        }
    }

    eprintln!(
        "\nscanned {} project(s), {} ecosystem(s): {}",
        scanned,
        ecosystems.len(),
        ecosystems.iter().copied().collect::<Vec<_>>().join(", ")
    );

    if flag("TESTBED_ONLINE") {
        assert_online_coverage(&root, &projects);
    }
}

fn assert_online_coverage(root: &Path, projects: &[Project]) {
    for project in projects {
        let dir = project_dir(root, project);
        if !dir.is_dir() {
            continue;
        }
        let options = Options {
            quiet: true,
            deadline: Some(Instant::now() + Duration::from_secs(90)),
            ..Default::default()
        };
        let report = scan::run(&dir, &options);
        assert!(
            report.total >= project.min_deps,
            "{}: registry scan returned {} dependencies, expected at least {}",
            project.slug,
            report.total,
            project.min_deps
        );
        eprintln!(
            "online {:<18} total={} outdated={} errors={} timed_out={}",
            project.slug,
            report.total,
            report.outdated.len(),
            report.errors,
            report.timed_out
        );
    }
}
