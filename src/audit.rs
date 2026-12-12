//! Consolidated dependency audit (`--audit`).
//!
//! The regular scan keeps three signals apart: advisories (`--security`),
//! version freshness (`outdated`) and usage. This module folds the risk
//! signals into one place:
//!
//! * advisories from OSV — including maintenance advisories, which are split
//!   out as [`Kind::Unmaintained`] (RustSec/GHSA publish "is unmaintained"
//!   advisories for abandoned crates);
//! * registry metadata for cargo, npm and pypi: yanked versions, npm
//!   `deprecated` versions and licenses, which can be denied with
//!   `--deny-license`.
//!
//! Ecosystems without a metadata API still contribute advisories; their
//! license is simply not checked, so the audit never pretends to know more
//! than the registry exposes.

use crate::http::https_get;
use crate::model::{Dep, SecurityFinding, Vuln};
use serde_json::{Value, json};
use std::time::Instant;

/// Ecosystems with a per-version metadata endpoint (license, yanked/deprecated).
const METADATA_ECOSYSTEMS: [&str; 3] = ["cargo", "npm", "pypi"];

/// Cap on parallel metadata requests, matching the scan's worker pool budget.
const MAX_WORKERS: usize = 8;

/// One worker's partial result: licenses, findings, errors, truncated.
type Slot = std::sync::Mutex<(Vec<License>, Vec<Finding>, usize, bool)>;

/// What kind of problem an audit finding represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Advisory,
    Unmaintained,
    Yanked,
    Deprecated,
    License,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Advisory => "advisory",
            Kind::Unmaintained => "unmaintained",
            Kind::Yanked => "yanked",
            Kind::Deprecated => "deprecated",
            Kind::License => "license",
        }
    }

    pub fn parse(value: &str) -> Option<Kind> {
        Some(match value {
            "advisory" => Kind::Advisory,
            "unmaintained" => Kind::Unmaintained,
            "yanked" => Kind::Yanked,
            "deprecated" => Kind::Deprecated,
            "license" => Kind::License,
            _ => return None,
        })
    }
}

/// One audit finding. Advisories carry the OSV id and severity; the registry
/// signals (yanked/deprecated/license) carry a human-readable `detail`.
#[derive(Debug, Clone)]
pub struct Finding {
    pub ecosystem: &'static str,
    pub name: String,
    pub version: String,
    pub kind: Kind,
    pub id: Option<String>,
    pub detail: String,
    pub severity: Option<String>,
    pub indirect: bool,
}

/// The license detected for one dependency (`None` = registry had none).
#[derive(Debug, Clone)]
pub struct License {
    pub ecosystem: &'static str,
    pub name: String,
    pub version: String,
    pub license: Option<String>,
    /// True when the dependency comes from the lockfile graph and is not declared
    /// directly in a manifest.
    pub indirect: bool,
}

/// One registry metadata lookup for the audit.
#[derive(Debug, Clone)]
pub struct Target {
    pub ecosystem: &'static str,
    pub name: String,
    pub version: String,
    pub indirect: bool,
}

/// Result of one audit run.
#[derive(Debug, Clone, Default)]
pub struct Report {
    pub findings: Vec<Finding>,
    pub licenses: Vec<License>,
    /// Metadata lookups that failed (an outage must not look like "clean").
    pub errors: usize,
    /// True when the `--max-time` deadline stopped the audit early.
    pub truncated: bool,
}

impl Report {
    pub fn count(&self, kind: Kind) -> usize {
        self.findings.iter().filter(|f| f.kind == kind).count()
    }
}

/// True when an advisory is really a maintenance notice.
fn is_unmaintained(vuln: &Vuln) -> bool {
    let summary = vuln.summary.to_ascii_lowercase();
    ["unmaintained", "no longer maintained", "not maintained"]
        .iter()
        .any(|marker| summary.contains(marker))
}

/// A parsed SPDX license expression: identifiers with optional `WITH`
/// exceptions, joined by `AND`/`OR` and grouped with parentheses.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Spdx {
    Id(String),
    And(Box<Spdx>, Box<Spdx>),
    Or(Box<Spdx>, Box<Spdx>),
}

/// Split an SPDX expression into identifiers, parentheses and operators.
fn spdx_tokens(text: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut start: Option<usize> = None;
    for (i, ch) in text.char_indices() {
        if ch == '(' || ch == ')' {
            if let Some(s) = start.take() {
                tokens.push(&text[s..i]);
            }
            tokens.push(&text[i..i + 1]);
        } else if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '.' | '+') {
            start.get_or_insert(i);
        } else if let Some(s) = start.take() {
            tokens.push(&text[s..i]);
        }
    }
    if let Some(s) = start {
        tokens.push(&text[s..]);
    }
    tokens
}

fn is_spdx_operator(token: &str) -> bool {
    ["AND", "OR", "WITH"]
        .iter()
        .any(|op| token.eq_ignore_ascii_case(op))
}

/// Recursive-descent parser: `OR` binds loosest, then `AND`, then `WITH`,
/// and parentheses override the precedence.
struct SpdxParser<'a> {
    tokens: Vec<&'a str>,
    pos: usize,
}

impl<'a> SpdxParser<'a> {
    fn peek(&self) -> Option<&'a str> {
        self.tokens.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<&'a str> {
        let token = self.peek()?;
        self.pos += 1;
        Some(token)
    }

    fn eat(&mut self, word: &str) -> bool {
        if self.peek().is_some_and(|t| t.eq_ignore_ascii_case(word)) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn parse_or(&mut self) -> Option<Spdx> {
        let mut left = self.parse_and()?;
        while self.eat("OR") {
            left = Spdx::Or(Box::new(left), Box::new(self.parse_and()?));
        }
        Some(left)
    }

    fn parse_and(&mut self) -> Option<Spdx> {
        let mut left = self.parse_with()?;
        while self.eat("AND") {
            left = Spdx::And(Box::new(left), Box::new(self.parse_with()?));
        }
        Some(left)
    }

    fn parse_with(&mut self) -> Option<Spdx> {
        let base = self.parse_primary()?;
        // `ID WITH exception`: the exception narrows the id, so the id is what
        // the policy decides. A parenthesised expression is already complete.
        if self.eat("WITH") {
            let Spdx::Id(id) = base else {
                return None;
            };
            let exception = self.bump()?;
            if is_spdx_operator(exception) {
                return None;
            }
            return Some(Spdx::Id(id));
        }
        Some(base)
    }

    fn parse_primary(&mut self) -> Option<Spdx> {
        match self.bump()? {
            "(" => {
                let expr = self.parse_or()?;
                if self.bump()? != ")" {
                    return None;
                }
                Some(expr)
            }
            token if !is_spdx_operator(token) => Some(Spdx::Id(token.to_string())),
            _ => None,
        }
    }
}

/// Parse a registry license string as an SPDX expression. Unparseable strings
/// (for example PyPI free text like `MIT License`) return `None` and fall back
/// to token matching.
fn parse_spdx(text: &str) -> Option<Spdx> {
    let tokens = spdx_tokens(text);
    if tokens.is_empty() {
        return None;
    }
    let len = tokens.len();
    let mut parser = SpdxParser { tokens, pos: 0 };
    let expr = parser.parse_or()?;
    (parser.pos == len).then_some(expr)
}

/// Named license groups accepted in `--allow-license` / `--deny-license`.
const LICENSE_GROUPS: &[(&str, &[&str])] = &[
    (
        "permissive",
        &[
            "MIT",
            "Apache-2.0",
            "BSD-2-Clause",
            "BSD-3-Clause",
            "ISC",
            "Zlib",
            "CC0-1.0",
            "Unlicense",
            "0BSD",
        ],
    ),
    (
        "weak-copyleft",
        &["LGPL-2.1", "LGPL-3.0", "MPL-2.0", "EPL-2.0"],
    ),
    (
        "copyleft",
        &[
            "GPL-2.0", "GPL-3.0", "AGPL-3.0", "LGPL-2.1", "LGPL-3.0", "MPL-2.0", "EPL-2.0",
        ],
    ),
];

/// True when the expression can be satisfied using only allowed licenses:
/// every `AND` operand must be allowed, an `OR` needs one allowed branch.
fn spdx_allowed(expr: &Spdx, allow: &[&str]) -> bool {
    match expr {
        Spdx::Id(id) => allow.iter().any(|entry| id_matches(id, entry)),
        Spdx::And(a, b) => spdx_allowed(a, allow) && spdx_allowed(b, allow),
        Spdx::Or(a, b) => spdx_allowed(a, allow) || spdx_allowed(b, allow),
    }
}

/// True when any identifier reachable through the expression matches a denied
/// entry. A deny list is conservative: an id on any branch is denied.
fn spdx_denied(expr: &Spdx, deny: &[&str]) -> bool {
    match expr {
        Spdx::Id(id) => deny.iter().any(|entry| id_matches(id, entry)),
        Spdx::And(a, b) | Spdx::Or(a, b) => spdx_denied(a, deny) || spdx_denied(b, deny),
    }
}

/// Compare one SPDX identifier with a policy entry: a group name or an id.
fn id_matches(id: &str, entry: &str) -> bool {
    let entry = entry.trim();
    if entry.is_empty() {
        return false;
    }
    if let Some((_, ids)) = LICENSE_GROUPS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(entry))
    {
        return ids.iter().any(|group_id| spdx_id_eq(id, group_id));
    }
    spdx_id_eq(id, entry)
}

/// Exact or SPDX-suffix match: `GPL-3.0` matches `GPL-3.0-only` and
/// `GPL-3.0-or-later`; a trailing `+` is treated as the base id.
fn spdx_id_eq(id: &str, entry: &str) -> bool {
    let id = id.trim().to_ascii_lowercase();
    let entry = entry.trim().to_ascii_lowercase();
    let base = entry.strip_suffix('+').unwrap_or(&entry);
    !base.is_empty()
        && (id == base
            || id
                .strip_prefix(base)
                .is_some_and(|rest| rest.starts_with('-')))
}

/// Legacy fallback for unparseable license strings: any matching token counts.
fn text_matches_entry(license: &str, entry: &str) -> bool {
    license
        .split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '+')))
        .filter(|token| !token.is_empty())
        .any(|token| id_matches(token, entry))
}

/// True when `license` is allowed by the `allow` list.
fn expression_allowed(license: &str, allow: &[&str]) -> bool {
    match parse_spdx(license) {
        Some(expr) => spdx_allowed(&expr, allow),
        None => allow.iter().any(|entry| text_matches_entry(license, entry)),
    }
}

/// True when `license` matches any denied entry.
fn expression_denied(license: &str, deny: &[&str]) -> bool {
    match parse_spdx(license) {
        Some(expr) => spdx_denied(&expr, deny),
        None => deny.iter().any(|entry| text_matches_entry(license, entry)),
    }
}

#[cfg(test)]
fn license_denied(license: &str, denied: &str) -> bool {
    expression_denied(license, &[denied])
}

#[cfg(test)]
fn license_matches_entry(license: &str, entry: &str) -> bool {
    expression_allowed(license, &[entry])
}

/// Accept only concrete versions. A requirement (`^1.2`, `~> 7.1`) or a range
/// (`1.x`, `*`) is not a version, and asking a registry about it would produce
/// a misleading license. Semver-ish shapes like `1.0rc1` and `2024.1` pass.
fn looks_like_version(value: &str) -> bool {
    let value = value.trim();
    let value = value
        .strip_prefix('v')
        .or_else(|| value.strip_prefix('V'))
        .unwrap_or(value);
    value.chars().next().is_some_and(|c| c.is_ascii_digit())
        && value
            .split(['-', '+'])
            .next()
            .unwrap_or(value)
            .split('.')
            .all(|part| {
                !part.is_empty()
                    && part.chars().all(|c| c.is_ascii_alphanumeric())
                    && part.chars().any(|c| c.is_ascii_digit())
            })
}

fn worker_count(n: usize) -> usize {
    let hw = std::thread::available_parallelism().map_or(4, |v| v.get());
    hw.clamp(1, MAX_WORKERS).min(n.max(1))
}

/// License shape as returned by npm: `"MIT"` or `{ "type": "MIT" }`.
fn npm_license(value: Option<&Value>) -> Option<String> {
    let value = value?;
    let text = match value {
        Value::String(text) => text.as_str(),
        Value::Object(map) => map.get("type").and_then(Value::as_str)?,
        _ => return None,
    };
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// License from a PyPI JSON document: `license_expression` is the SPDX field,
/// `license` is the legacy free-text field.
fn pypi_license(doc: &Value) -> Option<String> {
    let info = doc.get("info");
    for key in ["license_expression", "license"] {
        if let Some(text) = info
            .and_then(|i| i.get(key))
            .and_then(Value::as_str)
            .map(str::trim)
            && !text.is_empty()
            && !text.eq_ignore_ascii_case("unknown")
        {
            return Some(text.to_string());
        }
    }
    None
}

/// A PyPI release is yanked when every published file is yanked.
fn pypi_yanked(doc: &Value) -> bool {
    let Some(files) = doc.get("urls").and_then(Value::as_array) else {
        return false;
    };
    !files.is_empty()
        && files
            .iter()
            .all(|file| file.get("yanked").and_then(Value::as_bool).unwrap_or(false))
}

/// Metadata extracted from one registry document.
#[derive(Debug, Clone)]
struct Meta {
    license: Option<String>,
    yanked: bool,
    deprecated: Option<String>,
}

/// Parse the per-ecosystem metadata document. `None` means "the registry has
/// no entry for this version" (e.g. a workspace crate that was never
/// published), which is not an error.
fn parse_meta(ecosystem: &str, doc: &Value) -> Option<Meta> {
    match ecosystem {
        "cargo" => {
            let version = doc.get("version")?;
            let license = version
                .get("license")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(String::from);
            Some(Meta {
                license,
                yanked: version
                    .get("yanked")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                deprecated: None,
            })
        }
        "npm" => Some(Meta {
            license: npm_license(doc.get("license")),
            yanked: false,
            deprecated: doc
                .get("deprecated")
                .and_then(Value::as_str)
                .map(String::from),
        }),
        "pypi" => Some(Meta {
            license: pypi_license(doc),
            yanked: pypi_yanked(doc),
            deprecated: None,
        }),
        _ => None,
    }
}

/// Fetch and parse metadata for one `(ecosystem, name, version)`.
///
/// `Ok(None)` = not published (HTTP 404); `Err` = transport/parse failure.
fn fetch_meta(ecosystem: &str, name: &str, version: &str) -> Result<Option<Meta>, String> {
    let (host, path) = match ecosystem {
        "cargo" => ("crates.io", format!("/api/v1/crates/{name}/{version}")),
        "npm" => ("registry.npmjs.org", format!("/{name}/{version}")),
        "pypi" => ("pypi.org", format!("/pypi/{name}/{version}/json")),
        _ => return Ok(None),
    };
    let body = match https_get(host, &path) {
        Ok(body) => body,
        Err(e) if e.contains("http error: 404") => return Ok(None),
        Err(e) => return Err(e),
    };
    let doc: Value = serde_json::from_str(&body).map_err(|e| format!("{host}{path}: json: {e}"))?;
    Ok(parse_meta(ecosystem, &doc))
}

/// Advisory findings, split into plain advisories and maintenance notices.
fn advisory_findings(security: &[SecurityFinding]) -> Vec<Finding> {
    let mut out = Vec::new();
    for finding in security {
        for vuln in &finding.vulns {
            out.push(Finding {
                ecosystem: finding.ecosystem,
                name: finding.name.clone(),
                version: finding.current.clone(),
                kind: if is_unmaintained(vuln) {
                    Kind::Unmaintained
                } else {
                    Kind::Advisory
                },
                id: Some(vuln.id.clone()),
                detail: vuln.summary.clone(),
                severity: vuln.severity.clone(),
                indirect: finding.indirect,
            });
        }
    }
    out
}

/// Metadata targets: direct deps first (so they win), then the lockfile graph.
/// One entry per distinct `(ecosystem, name, version)`, with the indirect flag.
pub(crate) fn metadata_targets(
    deps: &[Dep],
    transitive: &[crate::manifest::TransDep],
) -> Vec<Target> {
    let mut seen = std::collections::HashSet::new();
    let mut targets = Vec::new();
    let mut add = |ecosystem: &'static str, name: &str, version: &str, indirect: bool| {
        if !METADATA_ECOSYSTEMS.contains(&ecosystem) || !looks_like_version(version) {
            return;
        }
        let key = (ecosystem, name.to_ascii_lowercase(), version.to_string());
        if seen.insert(key) {
            targets.push(Target {
                ecosystem,
                name: name.to_string(),
                version: version.to_string(),
                indirect,
            });
        }
    };
    for dep in deps {
        add(dep.ecosystem, &dep.name, &dep.current, false);
    }
    for dep in transitive {
        add(dep.ecosystem, &dep.name, &dep.version, true);
    }
    targets
}

/// Run the audit over precomputed metadata `targets` and fold in the security
/// findings. `scan::run` builds the targets once (for its progress line) and
/// passes them here, so the lockfile graph is not walked twice.
pub fn run(
    targets: &[Target],
    security: &[SecurityFinding],
    deny_license: &[String],
    allow_license: &[String],
    timeout_secs: Option<u64>,
    deadline: Option<Instant>,
) -> Report {
    let mut findings = advisory_findings(security);
    let mut licenses = Vec::new();
    let mut errors = 0usize;
    let mut truncated = false;

    if !targets.is_empty() {
        let workers = worker_count(targets.len());
        let targets_ref = &targets;
        let deny_entries: Vec<&str> = deny_license.iter().map(String::as_str).collect();
        let allow_entries: Vec<&str> = allow_license.iter().map(String::as_str).collect();
        let deny_ref = &deny_entries;
        let allow_ref = &allow_entries;
        let slots: Vec<Slot> = (0..workers)
            .map(|_| std::sync::Mutex::new((Vec::new(), Vec::new(), 0, false)))
            .collect();
        std::thread::scope(|scope| {
            for (ti, slot) in slots.iter().enumerate() {
                scope.spawn(move || {
                    crate::http::set_thread_timeout(timeout_secs);
                    let mut licenses = Vec::new();
                    let mut found = Vec::new();
                    let mut worker_errors = 0usize;
                    let mut worker_truncated = false;
                    for (i, target) in targets_ref.iter().enumerate() {
                        if i % workers != ti {
                            continue;
                        }
                        if deadline.is_some_and(|end| Instant::now() >= end) {
                            worker_truncated = true;
                            continue;
                        }
                        let ecosystem = target.ecosystem;
                        let name = &target.name;
                        let version = &target.version;
                        let indirect = target.indirect;
                        match fetch_meta(ecosystem, name, version) {
                            Ok(Some(meta)) => {
                                match &meta.license {
                                    Some(text) => {
                                        let denied = !deny_ref.is_empty()
                                            && expression_denied(text, deny_ref);
                                        let allowed = allow_ref.is_empty()
                                            || expression_allowed(text, allow_ref);
                                        if denied {
                                            found.push(Finding {
                                                ecosystem,
                                                name: name.clone(),
                                                version: version.clone(),
                                                kind: Kind::License,
                                                id: None,
                                                detail: format!("license `{text}` is denied"),
                                                severity: None,
                                                indirect,
                                            });
                                        } else if !allowed {
                                            found.push(Finding {
                                                ecosystem,
                                                name: name.clone(),
                                                version: version.clone(),
                                                kind: Kind::License,
                                                id: None,
                                                detail: format!("license `{text}` is not allowed"),
                                                severity: None,
                                                indirect,
                                            });
                                        }
                                    }
                                    // With an allow-list, an unknown license cannot be allowed.
                                    None if !allow_ref.is_empty() => {
                                        found.push(Finding {
                                            ecosystem,
                                            name: name.clone(),
                                            version: version.clone(),
                                            kind: Kind::License,
                                            id: None,
                                            detail: "license unknown".to_string(),
                                            severity: None,
                                            indirect,
                                        });
                                    }
                                    None => {}
                                }
                                if meta.yanked {
                                    found.push(Finding {
                                        ecosystem,
                                        name: name.clone(),
                                        version: version.clone(),
                                        kind: Kind::Yanked,
                                        id: None,
                                        detail: "version is yanked from the registry".to_string(),
                                        severity: None,
                                        indirect,
                                    });
                                }
                                if let Some(reason) = meta.deprecated {
                                    found.push(Finding {
                                        ecosystem,
                                        name: name.clone(),
                                        version: version.clone(),
                                        kind: Kind::Deprecated,
                                        id: None,
                                        detail: reason,
                                        severity: None,
                                        indirect,
                                    });
                                }
                                licenses.push(License {
                                    ecosystem,
                                    name: name.clone(),
                                    version: version.clone(),
                                    license: meta.license,
                                    indirect,
                                });
                            }
                            Ok(None) => {
                                licenses.push(License {
                                    ecosystem,
                                    name: name.clone(),
                                    version: version.clone(),
                                    license: None,
                                    indirect,
                                });
                                // An allow-list cannot verify a version the
                                // registry does not publish.
                                if !allow_ref.is_empty() {
                                    found.push(Finding {
                                        ecosystem,
                                        name: name.clone(),
                                        version: version.clone(),
                                        kind: Kind::License,
                                        id: None,
                                        detail: "license unknown (not published)".to_string(),
                                        severity: None,
                                        indirect,
                                    });
                                }
                            }
                            Err(_) => worker_errors += 1,
                        }
                    }
                    if let Ok(mut guard) = slot.lock() {
                        *guard = (licenses, found, worker_errors, worker_truncated);
                    }
                });
            }
        });
        for slot in slots {
            let (mut slot_licenses, mut slot_findings, slot_errors, slot_truncated) =
                slot.into_inner().unwrap_or_default();
            licenses.append(&mut slot_licenses);
            findings.append(&mut slot_findings);
            errors += slot_errors;
            truncated |= slot_truncated;
        }
    }

    licenses.sort_by(|a, b| {
        a.ecosystem
            .cmp(b.ecosystem)
            .then(a.name.cmp(&b.name))
            .then(a.version.cmp(&b.version))
    });
    findings.sort_by(|a, b| {
        a.ecosystem
            .cmp(b.ecosystem)
            .then(a.name.cmp(&b.name))
            .then(a.version.cmp(&b.version))
            .then(a.kind.cmp(&b.kind))
    });

    Report {
        findings,
        licenses,
        errors,
        truncated,
    }
}

/// JSON form of an audit block.
pub fn to_json(report: &Report) -> Value {
    json!({
        "findings": report.findings.iter().map(|f| json!({
            "ecosystem": f.ecosystem,
            "name": f.name,
            "version": f.version,
            "kind": f.kind.as_str(),
            "id": f.id,
            "detail": f.detail,
            "severity": f.severity,
            "indirect": f.indirect,
        })).collect::<Vec<_>>(),
        "licenses": report.licenses.iter().map(|l| json!({
            "ecosystem": l.ecosystem,
            "name": l.name,
            "version": l.version,
            "license": l.license,
            "indirect": l.indirect,
        })).collect::<Vec<_>>(),
        "errors": report.errors,
        "truncated": report.truncated,
    })
}

fn ecosystem(value: &str) -> Option<&'static str> {
    Some(match value {
        "cargo" => "cargo",
        "pypi" => "pypi",
        "pub" => "pub",
        "npm" => "npm",
        "go" => "go",
        "composer" => "composer",
        "nuget" => "nuget",
        "ruby" => "ruby",
        "maven" => "maven",
        _ => return None,
    })
}

/// Rebuild an audit block from its JSON form (incremental state reuse).
///
/// Returns `None` on an unexpected shape, so a stale state file degrades to a
/// fresh scan instead of a crash.
pub fn from_json(value: &Value) -> Option<Report> {
    let object = value.as_object()?;
    let findings = object
        .get("findings")?
        .as_array()?
        .iter()
        .map(|f| {
            Some(Finding {
                ecosystem: ecosystem(f.get("ecosystem")?.as_str()?)?,
                name: f.get("name")?.as_str()?.to_string(),
                version: f
                    .get("version")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                kind: Kind::parse(f.get("kind")?.as_str()?)?,
                id: f.get("id").and_then(Value::as_str).map(String::from),
                detail: f
                    .get("detail")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                severity: f.get("severity").and_then(Value::as_str).map(String::from),
                indirect: f.get("indirect").and_then(Value::as_bool).unwrap_or(false),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let licenses = object
        .get("licenses")?
        .as_array()?
        .iter()
        .map(|l| {
            Some(License {
                ecosystem: ecosystem(l.get("ecosystem")?.as_str()?)?,
                name: l.get("name")?.as_str()?.to_string(),
                version: l
                    .get("version")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                license: l.get("license").and_then(Value::as_str).map(String::from),
                indirect: l.get("indirect").and_then(Value::as_bool).unwrap_or(false),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Report {
        findings,
        licenses,
        errors: object.get("errors").and_then(Value::as_u64).unwrap_or(0) as usize,
        truncated: object
            .get("truncated")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Vuln;

    fn vuln(summary: &str) -> Vuln {
        Vuln {
            id: "RUSTSEC-2024-0001".to_string(),
            summary: summary.to_string(),
            aliases: vec![],
            severity: None,
            fixed: None,
            published: None,
            cvss: None,
            epss: None,
        }
    }

    fn direct(ecosystem: &'static str, name: &str, current: &str) -> Dep {
        Dep {
            ecosystem,
            name: name.to_string(),
            current: current.to_string(),
            file: "Cargo.toml".to_string(),
            indirect: false,
            dev: None,
            alias: None,
        }
    }

    #[test]
    fn maintenance_advisories_are_split_out() {
        assert!(is_unmaintained(&vuln("`demo` is unmaintained")));
        assert!(is_unmaintained(&vuln("This crate is no longer maintained")));
        assert!(!is_unmaintained(&vuln("Heap buffer overflow")));
    }

    #[test]
    fn advisories_split_by_summary() {
        let security = vec![SecurityFinding {
            ecosystem: "cargo",
            name: "demo".to_string(),
            current: "1.0.0".to_string(),
            indirect: false,
            dev: None,
            usage: None,
            path: Vec::new(),
            paths: Vec::new(),
            risk: crate::model::Risk::default(),
            provenance: None,
            vulns: vec![vuln("Heap buffer overflow"), vuln("`demo` is unmaintained")],
        }];
        let findings = advisory_findings(&security);
        assert_eq!(findings.len(), 2);
        assert_eq!(
            findings
                .iter()
                .filter(|f| f.kind == Kind::Unmaintained)
                .count(),
            1
        );
        assert_eq!(
            findings.iter().filter(|f| f.kind == Kind::Advisory).count(),
            1
        );
    }

    #[test]
    fn license_denial_handles_spdx_expressions() {
        assert!(license_denied("MIT OR Apache-2.0", "MIT"));
        assert!(license_denied("MIT OR Apache-2.0", "apache-2.0"));
        assert!(license_denied("GPL-3.0-only", "GPL-3.0"));
        assert!(!license_denied("MIT OR Apache-2.0", "GPL-3.0"));
        assert!(!license_denied("MIT", ""));
    }

    #[test]
    fn license_entries_match_ids_and_groups() {
        // SPDX id, case-insensitive.
        assert!(license_matches_entry("MIT OR Apache-2.0", "mit"));
        // Named groups.
        assert!(license_matches_entry("Apache-2.0", "permissive"));
        assert!(!license_matches_entry("GPL-3.0-only", "permissive"));
        assert!(license_matches_entry("GPL-3.0-only", "copyleft"));
        assert!(license_matches_entry("MPL-2.0", "weak-copyleft"));
        assert!(!license_matches_entry("MIT", "copyleft"));
        // Empty entry never matches.
        assert!(!license_matches_entry("MIT", "  "));
    }

    #[test]
    fn allow_list_requires_every_and_operand() {
        // `AND` needs all operands to be allowed; `OR` needs one branch.
        assert!(!license_matches_entry(
            "(MIT OR Apache-2.0) AND Unicode-3.0",
            "MIT"
        ));
        // Allowing only the second operand still leaves the first unsatisfied.
        assert!(!license_matches_entry(
            "(MIT OR Apache-2.0) AND Unicode-3.0",
            "Unicode-3.0"
        ));
        // `permissive` covers the first operand but not Unicode-3.0.
        assert!(!license_matches_entry(
            "(MIT OR Apache-2.0) AND Unicode-3.0",
            "permissive"
        ));
        // `AND` binds tighter than `OR`.
        assert!(license_matches_entry(
            "MIT OR Apache-2.0 AND GPL-3.0",
            "MIT"
        ));
        assert!(!license_matches_entry(
            "MIT OR Apache-2.0 AND GPL-3.0",
            "Apache-2.0"
        ));
    }

    #[test]
    fn with_exception_evaluates_the_base_license() {
        assert!(license_matches_entry(
            "GPL-2.0-only WITH Classpath-exception-2.0",
            "GPL-2.0"
        ));
        assert!(license_matches_entry(
            "GPL-2.0-only WITH Classpath-exception-2.0",
            "copyleft"
        ));
        assert!(!license_matches_entry(
            "GPL-2.0-only WITH Classpath-exception-2.0",
            "permissive"
        ));
    }

    #[test]
    fn unparseable_licenses_fall_back_to_token_matching() {
        // PyPI-style free text is not SPDX: tokens still decide.
        assert!(license_matches_entry("MIT License", "MIT"));
        assert!(license_denied("Some Custom License", "Custom"));
    }

    #[test]
    fn denial_is_conservative_across_or_branches() {
        assert!(license_denied("MIT OR GPL-3.0", "GPL-3.0"));
        assert!(license_denied("MIT AND GPL-3.0", "GPL-3.0"));
        assert!(!license_denied("MIT AND Apache-2.0", "GPL-3.0"));
    }

    #[test]
    fn requirements_are_not_versions() {
        assert!(looks_like_version("1.2.3"));
        assert!(looks_like_version("v2.0.0-beta.1"));
        assert!(looks_like_version("V1.2.3"));
        assert!(looks_like_version("2024.1"));
        assert!(looks_like_version("1.0rc1"));
        assert!(looks_like_version("1.0.dev1"));
        assert!(!looks_like_version("^1.2.3"));
        assert!(!looks_like_version("~> 7.1"));
        assert!(!looks_like_version("1.x"));
        assert!(!looks_like_version("1.2.*"));
        assert!(!looks_like_version("vv1.2"));
        assert!(!looks_like_version(""));
    }

    #[test]
    fn cargo_metadata_is_parsed() {
        let doc = serde_json::json!({
            "version": { "num": "1.0.0", "license": "MIT OR Apache-2.0", "yanked": true }
        });
        let meta = parse_meta("cargo", &doc).unwrap();
        assert_eq!(meta.license.as_deref(), Some("MIT OR Apache-2.0"));
        assert!(meta.yanked);
        assert!(meta.deprecated.is_none());
    }

    #[test]
    fn npm_metadata_handles_both_license_shapes() {
        let plain = serde_json::json!({ "license": "MIT", "deprecated": "use @scope/new" });
        let meta = parse_meta("npm", &plain).unwrap();
        assert_eq!(meta.license.as_deref(), Some("MIT"));
        assert_eq!(meta.deprecated.as_deref(), Some("use @scope/new"));

        let object = serde_json::json!({ "license": { "type": "Apache-2.0", "url": "x" } });
        let meta = parse_meta("npm", &object).unwrap();
        assert_eq!(meta.license.as_deref(), Some("Apache-2.0"));
        assert!(meta.deprecated.is_none());
    }

    #[test]
    fn pypi_metadata_prefers_expression_and_detects_yanked() {
        let doc = serde_json::json!({
            "info": { "license_expression": "MIT", "license": "MIT License" },
            "urls": [{ "yanked": true }, { "yanked": true }],
        });
        let meta = parse_meta("pypi", &doc).unwrap();
        assert_eq!(meta.license.as_deref(), Some("MIT"));
        assert!(meta.yanked);

        let mixed = serde_json::json!({
            "info": { "license": "BSD-3-Clause" },
            "urls": [{ "yanked": true }, { "yanked": false }],
        });
        assert!(!parse_meta("pypi", &mixed).unwrap().yanked);
    }

    #[test]
    fn unsupported_ecosystem_has_no_metadata() {
        assert!(parse_meta("maven", &serde_json::json!({})).is_none());
    }

    #[test]
    fn transitive_targets_are_added_and_marked_indirect() {
        let deps = vec![direct("cargo", "serde", "1.0.0")];
        let transitive = vec![
            crate::manifest::TransDep {
                ecosystem: "cargo",
                name: "serde_core".to_string(),
                version: "1.0.0".to_string(),
                dev: None,
                file: "Cargo.lock".to_string(),
            },
            crate::manifest::TransDep {
                ecosystem: "maven",
                name: "junit".to_string(),
                version: "4.13".to_string(),
                dev: None,
                file: "pom.xml".to_string(),
            },
        ];
        let targets = metadata_targets(&deps, &transitive);
        assert_eq!(targets.len(), 2, "maven has no metadata API");
        assert!(!targets[0].indirect, "the direct dep is not indirect");
        assert_eq!(targets[1].name, "serde_core");
        assert!(targets[1].indirect, "lockfile-only deps are indirect");
    }

    #[test]
    fn direct_wins_over_a_transitive_duplicate() {
        let deps = vec![direct("cargo", "serde", "1.0.0")];
        let transitive = vec![crate::manifest::TransDep {
            ecosystem: "cargo",
            name: "Serde".to_string(),
            version: "1.0.0".to_string(),
            dev: None,
            file: "Cargo.lock".to_string(),
        }];
        let targets = metadata_targets(&deps, &transitive);
        assert_eq!(targets.len(), 1);
        assert!(!targets[0].indirect);
    }

    #[test]
    fn non_version_requirements_are_skipped() {
        let deps = vec![direct("cargo", "serde", "^1.0")];
        assert!(metadata_targets(&deps, &[]).is_empty());
    }

    #[test]
    fn json_roundtrip_preserves_the_audit() {
        let report = Report {
            findings: vec![Finding {
                ecosystem: "cargo",
                name: "demo".to_string(),
                version: "1.0.0".to_string(),
                kind: Kind::Yanked,
                id: None,
                detail: "yanked".to_string(),
                severity: None,
                indirect: true,
            }],
            licenses: vec![License {
                ecosystem: "cargo",
                name: "demo".to_string(),
                version: "1.0.0".to_string(),
                license: Some("MIT".to_string()),
                indirect: true,
            }],
            errors: 2,
            truncated: true,
        };
        let back = from_json(&to_json(&report)).expect("roundtrip");
        assert_eq!(back.findings.len(), 1);
        assert_eq!(back.findings[0].kind, Kind::Yanked);
        assert!(back.findings[0].indirect);
        assert_eq!(back.licenses.len(), 1);
        assert!(back.licenses[0].indirect);
        assert_eq!(back.errors, 2);
        assert!(back.truncated);
        assert_eq!(back.count(Kind::Yanked), 1);
        assert_eq!(back.count(Kind::Advisory), 0);
    }

    #[test]
    fn malformed_audit_json_is_rejected() {
        assert!(from_json(&serde_json::json!({ "findings": [] })).is_none());
        assert!(
            from_json(&serde_json::json!({
                "findings": [{ "ecosystem": "nope", "name": "x", "kind": "yanked" }],
                "licenses": [], "errors": 0, "truncated": false
            }))
            .is_none()
        );
    }
}
