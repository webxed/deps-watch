//! `pr-check`: would a pull request be welcome here, and what must it contain?
//!
//! Read-only: it reads policy files from a local checkout or, for
//! `owner/repo`, the public GitHub API. It never writes and never asks a
//! package registry anything. When the files do not say, the verdict is
//! `unknown` — never a guess.

use std::path::{Path, PathBuf};

/// Verdict for one repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// No gate found: a pull request can be opened.
    Open,
    /// The policy requires an invitation, a CLA, a specific base branch or a
    /// linked issue before a pull request is accepted.
    Gated,
    /// Nothing in the repository says one way or the other.
    Unknown,
}

impl Verdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Open => "open",
            Verdict::Gated => "gated",
            Verdict::Unknown => "unknown",
        }
    }

    fn sentence(self) -> &'static str {
        match self {
            Verdict::Open => "a pull request is welcome",
            Verdict::Gated => "do not open a pull request without meeting the requirements",
            Verdict::Unknown => "read the project policy before opening a pull request",
        }
    }
}

/// One finding behind the verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reason {
    /// Stable machine kind: `invitation-required`, `cla-required`,
    /// `base-branch`, `issue-link-required`, `policy-bot`, `no-policy`,
    /// `lookup-failed`.
    pub kind: &'static str,
    /// Parsed value, e.g. the required base branch.
    pub value: Option<String>,
    /// File the signal came from (a path, or the URL host for remote lookups).
    pub source: String,
    /// One human sentence.
    pub detail: String,
}

/// Result of one readiness check.
#[derive(Debug, Clone)]
pub struct Report {
    pub target: String,
    /// `local` or `github`.
    pub source: &'static str,
    pub verdict: Verdict,
    pub reasons: Vec<Reason>,
    pub requirements: Vec<String>,
    /// Policy files that were read.
    pub files: Vec<String>,
}

const GATES: &[&str] = &[
    "invitation-required",
    "cla-required",
    "base-branch",
    "issue-link-required",
];

/// Check a local path or `owner/repo`. An existing path always wins: a
/// checkout can live in a directory tree that is spelled like `owner/repo`.
pub fn check(target: &str, offline: bool) -> Report {
    if Path::new(target).exists() {
        return check_local(target);
    }
    if let Some((owner, repo)) = parse_repo(target) {
        if offline {
            return unknown(
                target,
                "github",
                "lookup-failed",
                "skipped (--offline): pass a local checkout instead".to_string(),
            );
        }
        return check_github(target, &owner, &repo);
    }
    unknown(
        target,
        "local",
        "no-policy",
        format!("no such path: {target}"),
    )
}

// ---- local ---------------------------------------------------------------

fn check_local(target: &str) -> Report {
    let root = Path::new(target);
    let mut files = Vec::new();
    let mut reasons = Vec::new();
    let mut requirements = Vec::new();

    let mut policy_seen = false;
    for (path, kind) in local_candidates(root) {
        let Ok(text) = read_capped(&path) else {
            continue;
        };
        policy_seen |= kind != Kind::Workflow;
        files.push(relative_label(root, &path));
        analyze(
            kind,
            &relative_label(root, &path),
            &text,
            &mut reasons,
            &mut requirements,
        );
    }

    finish(target, "local", files, policy_seen, reasons, requirements)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Template,
    Contributing,
    Cla,
    Workflow,
}

fn local_candidates(root: &Path) -> Vec<(PathBuf, Kind)> {
    let mut out = Vec::new();
    let mut push = |p: PathBuf, kind: Kind| {
        if p.is_file() {
            out.push((p, kind));
        }
    };
    for name in [
        "PULL_REQUEST_TEMPLATE.md",
        "PULL_REQUEST_TEMPLATE",
        ".github/PULL_REQUEST_TEMPLATE.md",
        ".github/pull_request_template.md",
        ".github/PULL_REQUEST_TEMPLATE",
        ".github/PULL_REQUEST_TEMPLATE.txt",
        "docs/PULL_REQUEST_TEMPLATE.md",
        "CONTRIBUTING.md",
        "CONTRIBUTING",
        ".github/CONTRIBUTING.md",
        "docs/CONTRIBUTING.md",
        "docs/CONTRIBUTING",
        "CLA.md",
        "CLA",
        ".github/CLA.md",
        ".github/CLA",
        ".github/cla.md",
        "docs/CLA.md",
    ] {
        let kind = if name.contains("PULL_REQUEST") || name.contains("pull_request") {
            Kind::Template
        } else if name.contains("CONTRIBUTING") {
            Kind::Contributing
        } else {
            Kind::Cla
        };
        push(root.join(name), kind);
    }
    // GitHub also accepts a directory of templates.
    for dir in [
        ".github/PULL_REQUEST_TEMPLATE",
        "PULL_REQUEST_TEMPLATE",
        "docs/PULL_REQUEST_TEMPLATE",
    ] {
        if let Ok(entries) = std::fs::read_dir(root.join(dir)) {
            let mut found: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .collect();
            found.sort();
            for p in found {
                push(p, Kind::Template);
            }
        }
    }
    // Workflows can carry a CLA assistant.
    if let Ok(entries) = std::fs::read_dir(root.join(".github/workflows")) {
        let mut found: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .and_then(|x| x.to_str())
                    .is_some_and(|x| x == "yml" || x == "yaml")
            })
            .collect();
        found.sort();
        for p in found {
            push(p, Kind::Workflow);
        }
    }
    // Windows and macOS resolve `PULL_REQUEST_TEMPLATE.md` and
    // `pull_request_template.md` to the same file, so de-duplicate by real path.
    let mut seen = std::collections::HashSet::new();
    out.retain(|(p, _)| seen.insert(p.canonicalize().unwrap_or_else(|_| p.clone())));
    out
}

fn read_capped(path: &Path) -> Result<String, ()> {
    const MAX: u64 = 1024 * 1024;
    let meta = std::fs::metadata(path).map_err(|_| ())?;
    if meta.len() > MAX {
        return Err(());
    }
    std::fs::read_to_string(path).map_err(|_| ())
}

fn relative_label(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

// ---- GitHub --------------------------------------------------------------

/// True when `target` names a GitHub repository (`owner/repo` or its URL).
pub fn looks_like_repo(target: &str) -> bool {
    parse_repo(target).is_some()
}

fn parse_repo(target: &str) -> Option<(String, String)> {
    let t = target.trim().trim_end_matches('/');
    let t = t
        .strip_prefix("https://github.com/")
        .or_else(|| t.strip_prefix("http://github.com/"))
        .unwrap_or(t)
        .trim_end_matches('/');
    // A filesystem path, not a repository spec. `.`/`/`/`~` lead a path, a
    // backslash is a Windows separator, and a colon starts a drive or a URL
    // scheme, so none of them can be an owner.
    if t.is_empty()
        || t.starts_with('.')
        || t.starts_with('/')
        || t.starts_with('~')
        || t.contains('\\')
        || t.contains(':')
    {
        return None;
    }
    let (owner, repo) = t.split_once('/')?;
    if owner.is_empty() || repo.is_empty() || repo.contains('/') {
        return None;
    }
    let ok = |s: &str| {
        s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    (ok(owner) && ok(repo)).then(|| (owner.to_string(), repo.to_string()))
}

fn check_github(target: &str, owner: &str, repo: &str) -> Report {
    let api = format!("https://api.github.com/repos/{owner}/{repo}");
    let meta = match get_json(&api) {
        Ok(v) => v,
        Err(e) => return unknown(target, "github", "lookup-failed", e),
    };
    let branch = meta
        .get("default_branch")
        .and_then(|b| b.as_str())
        .unwrap_or("HEAD")
        .to_string();

    let mut files = Vec::new();
    let mut reasons = Vec::new();
    let mut requirements = Vec::new();

    // Listings tell us which template/workflow names exist.
    let mut paths: Vec<(String, Kind)> = Vec::new();
    if let Ok(entries) = get_json(&format!("{api}/contents/.github")) {
        collect_listing(&entries, ".github/", None, &mut paths);
    }
    // GitHub also accepts a directory of templates at each of these places.
    for (dir, prefix) in [
        (
            ".github/PULL_REQUEST_TEMPLATE",
            ".github/PULL_REQUEST_TEMPLATE/",
        ),
        ("PULL_REQUEST_TEMPLATE", "PULL_REQUEST_TEMPLATE/"),
        ("docs/PULL_REQUEST_TEMPLATE", "docs/PULL_REQUEST_TEMPLATE/"),
    ] {
        if let Ok(entries) = get_json(&format!("{api}/contents/{dir}")) {
            collect_listing(&entries, prefix, Some(Kind::Template), &mut paths);
        }
    }
    if let Ok(entries) = get_json(&format!("{api}/contents/.github/workflows")) {
        collect_listing(&entries, ".github/workflows/", None, &mut paths);
    }
    for (name, kind) in [
        ("PULL_REQUEST_TEMPLATE.md", Kind::Template),
        ("PULL_REQUEST_TEMPLATE", Kind::Template),
        ("docs/PULL_REQUEST_TEMPLATE.md", Kind::Template),
        ("CONTRIBUTING.md", Kind::Contributing),
        ("CONTRIBUTING", Kind::Contributing),
        (".github/CONTRIBUTING.md", Kind::Contributing),
        ("docs/CONTRIBUTING.md", Kind::Contributing),
        ("docs/CONTRIBUTING", Kind::Contributing),
        ("CLA.md", Kind::Cla),
        ("CLA", Kind::Cla),
        (".github/CLA.md", Kind::Cla),
        (".github/cla.md", Kind::Cla),
        ("docs/CLA.md", Kind::Cla),
    ] {
        paths.push((name.to_string(), kind));
    }
    paths.sort_by(|a, b| a.0.cmp(&b.0));
    paths.dedup_by(|a, b| a.0 == b.0);

    let mut policy_seen = false;
    for (path, kind) in paths {
        let url = format!("https://raw.githubusercontent.com/{owner}/{repo}/{branch}/{path}");
        match get_text(&url) {
            Ok(Some(text)) => {
                policy_seen |= kind != Kind::Workflow;
                files.push(path.clone());
                analyze(kind, &path, &text, &mut reasons, &mut requirements);
            }
            Ok(None) => {}
            Err(e) => {
                return unknown(target, "github", "lookup-failed", e);
            }
        }
    }

    finish(target, "github", files, policy_seen, reasons, requirements)
}

/// Turn a `contents` listing into candidate files. `all` names the kind every
/// file in the listing has, which is how a `PULL_REQUEST_TEMPLATE/` directory
/// of arbitrarily named files is picked up.
fn collect_listing(
    entries: &serde_json::Value,
    prefix: &str,
    all: Option<Kind>,
    out: &mut Vec<(String, Kind)>,
) {
    let Some(items) = entries.as_array() else {
        return;
    };
    for item in items {
        let (Some(name), Some(kind)) = (
            item.get("name").and_then(|n| n.as_str()),
            item.get("type").and_then(|t| t.as_str()),
        ) else {
            continue;
        };
        if kind == "dir" {
            continue;
        }
        let path = format!("{prefix}{name}");
        if let Some(kind) = all {
            out.push((path, kind));
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if lower.starts_with("pull_request_template") {
            out.push((path, Kind::Template));
        } else if lower == "contributing.md" || lower == "contributing" {
            out.push((path, Kind::Contributing));
        } else if lower == "cla.md" || lower == "cla" {
            out.push((path, Kind::Cla));
        } else if prefix.contains("workflows")
            && (lower.ends_with(".yml") || lower.ends_with(".yaml"))
        {
            out.push((path, Kind::Workflow));
        }
    }
}

fn get_json(url: &str) -> Result<serde_json::Value, String> {
    let body = crate::http::get_url(url)?;
    serde_json::from_str(&body).map_err(|e| format!("{url}: invalid JSON: {e}"))
}

fn get_text(url: &str) -> Result<Option<String>, String> {
    match crate::http::get_url(url) {
        Ok(body) => Ok(Some(body)),
        Err(e) if e == "http error: 404" => Ok(None),
        Err(e) => Err(format!("{url}: {e}")),
    }
}

// ---- analysis ------------------------------------------------------------

/// Scan one policy file for the signals a pull request has to satisfy.
fn analyze(
    kind: Kind,
    source: &str,
    text: &str,
    reasons: &mut Vec<Reason>,
    requirements: &mut Vec<String>,
) {
    let lower = text.to_ascii_lowercase();

    if kind == Kind::Template {
        for line in text.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("- [ ]") || trimmed.starts_with("* [ ]") {
                let item = trimmed
                    .trim_start_matches("- [ ]")
                    .trim_start_matches("* [ ]")
                    .trim()
                    .trim_end_matches('*')
                    .trim();
                if !item.is_empty() {
                    requirements.push(truncate(item, 140));
                }
            }
        }
    }

    if matches!(kind, Kind::Template | Kind::Contributing | Kind::Cla)
        && (mentions(&lower, &["invitation", "invited", "by-invitation"])
            || lower.contains("explicitly asked")
            || lower.contains("asked me to open")
            || lower.contains("do not open a pull request")
            || lower.contains("do not open pull request"))
    {
        push(
            reasons,
            Reason {
                kind: "invitation-required",
                value: None,
                source: source.to_string(),
                detail: format!("{source}: the project accepts invited contributions only"),
            },
        );
    }

    // The file itself is the signal: a repository that ships `CLA.md` requires
    // a CLA even when the text never spells it out. Missing this would make the
    // check say `open` exactly where a PR would be rejected.
    if kind == Kind::Cla {
        push(
            reasons,
            Reason {
                kind: "cla-required",
                value: None,
                source: source.to_string(),
                detail: format!("{source}: a CLA file is present"),
            },
        );
        require(requirements, "CLA text in the pull request description");
    } else if matches!(kind, Kind::Template | Kind::Contributing) && contains_word(&lower, "cla") {
        push(
            reasons,
            Reason {
                kind: "cla-required",
                value: None,
                source: source.to_string(),
                detail: format!("{source}: a CLA (Contributor License Agreement) is required"),
            },
        );
        require(requirements, "CLA text in the pull request description");
    }

    if kind == Kind::Workflow
        && (lower.contains("cla-assistant") || lower.contains("clacontribution"))
    {
        push(
            reasons,
            Reason {
                kind: "cla-required",
                value: None,
                source: source.to_string(),
                detail: format!("{source}: the CLA assistant workflow enforces a CLA"),
            },
        );
        require(requirements, "CLA text in the pull request description");
    }

    if matches!(kind, Kind::Template | Kind::Contributing | Kind::Cla)
        && let Some(branch) = base_branch(&lower)
    {
        push(
            reasons,
            Reason {
                kind: "base-branch",
                value: Some(branch.clone()),
                source: source.to_string(),
                detail: format!("{source}: pull requests must target `{branch}`"),
            },
        );
        require(requirements, &format!("base branch {branch}"));
    }

    if matches!(kind, Kind::Template | Kind::Contributing) && issue_link(&lower) {
        push(
            reasons,
            Reason {
                kind: "issue-link-required",
                value: None,
                source: source.to_string(),
                detail: format!("{source}: a pull request must link an issue or discussion"),
            },
        );
        require(requirements, "link to an issue or discussion");
    }

    if kind == Kind::Workflow {
        for bot in ["pull-request-size", "stale", "welcome"] {
            if lower.contains(bot) {
                push(
                    reasons,
                    Reason {
                        kind: "policy-bot",
                        value: Some(bot.to_string()),
                        source: source.to_string(),
                        detail: format!(
                            "{source}: the `{bot}` bot comments on pull requests; its notice is not an invitation"
                        ),
                    },
                );
            }
        }
    }
}

fn mentions(lower: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| lower.contains(n))
}

/// A whole word, so `cla` matches "CLA" and "CLA." but not "class".
fn contains_word(lower: &str, word: &str) -> bool {
    lower.match_indices(word).any(|(i, _)| {
        let before = lower[..i].chars().next_back();
        let after = lower[i + word.len()..].chars().next();
        let ok = |c: Option<char>| c.is_none_or(|c| !c.is_ascii_alphanumeric());
        ok(before) && ok(after)
    })
}

fn issue_link(lower: &str) -> bool {
    [
        "fixes #",
        "closes #",
        "resolves #",
        "link to an issue",
        "link an issue",
        "links an issue",
        "issue or discussion",
        "linked issue",
    ]
    .iter()
    .any(|n| lower.contains(n))
}

/// Extract a branch name from "must target `dev`", "base branch: dev" and
/// friends. Only lines that talk about targeting count.
fn base_branch(lower: &str) -> Option<String> {
    for line in lower.lines() {
        let about_target = line.contains("must target")
            || line.contains("should target")
            || line.contains("base branch")
            || line.contains("target the ")
            || line.contains("targets the ");
        if !about_target {
            continue;
        }
        if let Some(name) = backticked(line) {
            return Some(name);
        }
        let after = ["base branch", "must target", "should target"]
            .iter()
            .find_map(|key| line.split_once(key).map(|(_, rest)| rest.trim()));
        if let Some(rest) = after {
            let word = rest
                .split(|c: char| c.is_whitespace() || matches!(c, ',' | '.' | ';' | ')'))
                .next()
                .unwrap_or("")
                .trim_matches(|c: char| matches!(c, '`' | '"' | '\''));
            if !word.is_empty()
                && word
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "/-._".contains(c))
            {
                return Some(word.to_string());
            }
        }
    }
    None
}

fn backticked(line: &str) -> Option<String> {
    let start = line.find('`')?;
    let rest = &line[start + 1..];
    let end = rest.find('`')?;
    let value = rest[..end].trim();
    (!value.is_empty()).then(|| value.to_string())
}

fn push(reasons: &mut Vec<Reason>, reason: Reason) {
    if reasons
        .iter()
        .any(|r| r.kind == reason.kind && r.value == reason.value)
    {
        return;
    }
    reasons.push(reason);
}

fn require(requirements: &mut Vec<String>, item: &str) {
    if !requirements.iter().any(|r| r.eq_ignore_ascii_case(item)) {
        requirements.push(item.to_string());
    }
}

fn truncate(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", s[..i].trim_end()),
        None => s.to_string(),
    }
}

fn finish(
    target: &str,
    source: &'static str,
    files: Vec<String>,
    policy_seen: bool,
    mut reasons: Vec<Reason>,
    mut requirements: Vec<String>,
) -> Report {
    let gated = reasons.iter().any(|r| GATES.contains(&r.kind));
    let verdict = if gated {
        Verdict::Gated
    } else if !policy_seen {
        reasons.push(Reason {
            kind: "no-policy",
            value: None,
            source: target.to_string(),
            detail: "no PR template, CONTRIBUTING or CLA file found".to_string(),
        });
        Verdict::Unknown
    } else {
        Verdict::Open
    };
    if requirements.is_empty() {
        requirements.shrink_to_fit();
    }
    Report {
        target: target.to_string(),
        source,
        verdict,
        reasons,
        requirements,
        files,
    }
}

fn unknown(target: &str, source: &'static str, kind: &'static str, detail: String) -> Report {
    Report {
        target: target.to_string(),
        source,
        verdict: Verdict::Unknown,
        reasons: vec![Reason {
            kind,
            value: None,
            source: target.to_string(),
            detail,
        }],
        requirements: Vec::new(),
        files: Vec::new(),
    }
}

// ---- output --------------------------------------------------------------

pub fn to_json(report: &Report) -> serde_json::Value {
    serde_json::json!({
        "target": report.target,
        "source": report.source,
        "verdict": report.verdict.as_str(),
        "reasons": report.reasons.iter().map(|r| serde_json::json!({
            "kind": r.kind,
            "value": r.value,
            "source": r.source,
            "detail": r.detail,
        })).collect::<Vec<_>>(),
        "requirements": report.requirements,
        "files": report.files,
    })
}

pub fn to_text(report: &Report) -> String {
    let mut out = format!("pr-check {}\n", report.target);
    out.push_str(&format!(
        "{}: {}\n",
        report.verdict.as_str(),
        match report.verdict {
            Verdict::Gated => "the policy adds requirements before a pull request is accepted",
            Verdict::Open => "no gate found in the project policy",
            Verdict::Unknown => "the project policy does not say",
        }
    ));
    for reason in &report.reasons {
        out.push_str(&format!("  - {}\n", reason.detail));
    }
    if !report.requirements.is_empty() {
        out.push_str("\nrequirements:\n");
        for item in &report.requirements {
            out.push_str(&format!("  - {item}\n"));
        }
    }
    out.push_str(&format!("\nverdict: {}\n", report.verdict.sentence()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("deps-watch-prcheck-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(dir: &Path, rel: &str, body: &str) {
        let p = dir.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(p, body).unwrap();
    }

    #[test]
    fn gated_project_lists_all_four_reasons() {
        let dir = temp("gated");
        write(
            &dir,
            ".github/PULL_REQUEST_TEMPLATE.md",
            "- [ ] A maintainer explicitly asked me to open this PR\n- [ ] I included the CLA text\n\nFixes #\n",
        );
        write(
            &dir,
            "CONTRIBUTING.md",
            "Pull requests must target `dev`, not `main`.\n",
        );
        let report = check_local(dir.to_str().unwrap());
        assert_eq!(report.verdict, Verdict::Gated);
        let kinds: Vec<&str> = report.reasons.iter().map(|r| r.kind).collect();
        for kind in [
            "invitation-required",
            "cla-required",
            "base-branch",
            "issue-link-required",
        ] {
            assert!(kinds.contains(&kind), "missing {kind}: {kinds:?}");
        }
        assert!(
            report
                .reasons
                .iter()
                .any(|r| r.value.as_deref() == Some("dev"))
        );
        assert!(report.requirements.iter().any(|r| r.contains("CLA")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn template_without_gates_is_open() {
        let dir = temp("open");
        write(
            &dir,
            ".github/PULL_REQUEST_TEMPLATE.md",
            "- [ ] Describe the change\n- [ ] Add a test\n",
        );
        let report = check_local(dir.to_str().unwrap());
        assert_eq!(report.verdict, Verdict::Open, "{:?}", report.reasons);
        assert_eq!(report.requirements.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_project_is_unknown() {
        let dir = temp("unknown");
        let report = check_local(dir.to_str().unwrap());
        assert_eq!(report.verdict, Verdict::Unknown);
        assert_eq!(report.reasons[0].kind, "no-policy");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cla_word_matching_ignores_class() {
        let dir = temp("cla-word");
        write(&dir, "CONTRIBUTING.md", "Use a class with a classifier.\n");
        let report = check_local(dir.to_str().unwrap());
        assert!(!report.reasons.iter().any(|r| r.kind == "cla-required"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cla_assistant_workflow_is_a_gate() {
        let dir = temp("cla-workflow");
        write(
            &dir,
            ".github/workflows/cla.yml",
            "uses: contributor-assistant/github-action\n# cla-assistant\n",
        );
        let report = check_local(dir.to_str().unwrap());
        assert_eq!(report.verdict, Verdict::Gated);
        assert!(report.reasons.iter().any(|r| r.kind == "cla-required"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn repo_spec_parsing() {
        assert_eq!(
            parse_repo("open-webui/open-webui"),
            Some(("open-webui".to_string(), "open-webui".to_string()))
        );
        assert_eq!(
            parse_repo("https://github.com/a/b/"),
            Some(("a".to_string(), "b".to_string()))
        );
        assert_eq!(parse_repo("./local/path"), None);
        assert_eq!(parse_repo("./local"), None, "a relative path is not a repo");
        assert_eq!(parse_repo("/abs/repo"), None);
        assert_eq!(parse_repo("~/checkout"), None);
        assert_eq!(parse_repo("C:/work/project"), None);
        assert_eq!(parse_repo("a/b/c"), None);
    }

    #[test]
    fn an_existing_path_wins_over_owner_repo_syntax() {
        // A checkout can live in `owner/repo`-shaped directories; the path must
        // be read locally instead of sent to GitHub.
        let dir =
            std::env::temp_dir().join(format!("deps-watch-prcheck-nested-{}", std::process::id()));
        let nested = dir.join("owner").join("repo");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(nested.join(".github")).unwrap();
        std::fs::write(
            nested.join(".github/PULL_REQUEST_TEMPLATE.md"),
            "- [ ] A maintainer explicitly asked me to open this PR\n",
        )
        .unwrap();

        // Absolute paths already fail `parse_repo` on Windows; pass a relative
        // one so the check exercises the ordering, not the separator rule.
        let cwd = std::env::current_dir().unwrap();
        let rel = nested.strip_prefix(&cwd).ok();
        let target = match rel {
            Some(rel) => rel.to_string_lossy().replace('\\', "/"),
            None => nested.to_string_lossy().to_string(),
        };
        let report = check(&target, true);
        assert_eq!(report.source, "local", "target: {target}");
        assert_eq!(report.verdict, Verdict::Gated);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cla_file_gates_without_the_word_cla() {
        let dir = temp("cla-file");
        write(
            &dir,
            "CLA.md",
            "By submitting a pull request you agree to the terms below.\n",
        );
        let report = check_local(dir.to_str().unwrap());
        assert_eq!(report.verdict, Verdict::Gated, "{:?}", report.reasons);
        assert!(report.reasons.iter().any(|r| r.kind == "cla-required"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn template_directory_listing_keeps_arbitrary_names() {
        let entries = serde_json::json!([
            { "name": "bug.md", "type": "file" },
            { "name": "feature.md", "type": "file" },
            { "name": "nested", "type": "dir" }
        ]);
        let mut out = Vec::new();
        collect_listing(
            &entries,
            ".github/PULL_REQUEST_TEMPLATE/",
            Some(Kind::Template),
            &mut out,
        );
        assert_eq!(
            out,
            vec![
                (
                    ".github/PULL_REQUEST_TEMPLATE/bug.md".to_string(),
                    Kind::Template
                ),
                (
                    ".github/PULL_REQUEST_TEMPLATE/feature.md".to_string(),
                    Kind::Template
                )
            ]
        );
    }
}
