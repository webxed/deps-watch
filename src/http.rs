//! Minimal HTTPS client: rustls + HTTP/1.1 over `TcpStream`, with:
//! - per-host keep-alive connection reuse,
//! - per-host token-bucket pacing and full-jitter retry backoff,
//! - optional SOCKS5 / SOCKS4a / HTTP / HTTPS (CONNECT) egress proxies,
//! - optional plain-HTTP GET for LAN registry mirrors.

use std::cell::Cell;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

const UA: &str = "deps-watch/0.1";

/// Minimum gap between request starts to the same host (0 disables pacing).
static HOST_GAP_MS: AtomicU64 = AtomicU64::new(20);

/// How many requests may start back-to-back before the refill rate takes over.
const HOST_BUCKET_BURST: f64 = 4.0;

/// Per-host token bucket: `tokens` at the last refill instant `last`.
struct Bucket {
    tokens: f64,
    last: std::time::Instant,
}

static HOST_BUCKETS: std::sync::LazyLock<Mutex<HashMap<String, Bucket>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

/// Learned per-host penalty (ms) added on top of `HOST_GAP_MS` after a host
/// answers `429`/`503`. It halves again on every `2xx`, so a burst of rate
/// limits slows that one host down without penalising the others.
static HOST_EXTRA_MS: std::sync::LazyLock<Mutex<HashMap<String, u64>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

/// Upper bound on the learned penalty, so a rate-limited host cannot stall a
/// whole scan.
const ADAPTIVE_EXTRA_CAP_MS: u64 = 1000;

/// Set the per-host pacing gap in milliseconds.
pub fn set_host_gap_ms(ms: u64) {
    HOST_GAP_MS.store(ms, Ordering::Relaxed);
}

pub fn host_gap_ms() -> u64 {
    HOST_GAP_MS.load(Ordering::Relaxed)
}

/// Learned extra delay for `host` in milliseconds (0 = none).
fn host_extra_ms(host: &str) -> u64 {
    HOST_EXTRA_MS
        .lock()
        .unwrap()
        .get(host)
        .copied()
        .unwrap_or(0)
}

/// Next learned penalty given the current one, the base gap and the reply.
///
/// `429`/`503` double it (starting from twice the base gap); a `2xx` halves it;
/// any other status leaves it unchanged. The result is capped at
/// `ADAPTIVE_EXTRA_CAP_MS`.
fn next_extra_ms(current: u64, base: u64, status: u16) -> u64 {
    match status {
        429 | 503 => {
            let grown = if current == 0 {
                base.max(1).saturating_mul(2)
            } else {
                current.saturating_mul(2)
            };
            grown.min(ADAPTIVE_EXTRA_CAP_MS)
        }
        200..=299 => current / 2,
        _ => current,
    }
}

/// Feed one reply into the per-host learning tables.
fn note_status(host: &str, status: u16) {
    note_gate(host, status);
    let base = host_gap_ms();
    if base == 0 {
        return;
    }
    let mut table = HOST_EXTRA_MS.lock().unwrap();
    let current = table.get(host).copied().unwrap_or(0);
    let next = next_extra_ms(current, base, status);
    if next == 0 {
        table.remove(host);
    } else {
        table.insert(host.to_string(), next);
    }
}

/// Reserve a request slot for `host` and sleep until it is due.
///
/// A token bucket smooths the per-host rate: up to [`HOST_BUCKET_BURST`]
/// requests start immediately, then one token refills per pacing gap. When the
/// bucket is empty the caller reserves the next refill slot, so concurrent
/// workers queue without overshooting the average rate.
fn pace(host: &str) {
    let base = host_gap_ms();
    if base == 0 {
        return;
    }
    let gap = Duration::from_millis(base.saturating_add(host_extra_ms(host)));
    let wait = {
        let mut buckets = HOST_BUCKETS.lock().unwrap();
        let now = std::time::Instant::now();
        let bucket = buckets.entry(host.to_string()).or_insert(Bucket {
            tokens: HOST_BUCKET_BURST,
            last: now,
        });
        let (tokens, last, wait) = bucket_step(bucket.tokens, bucket.last, now, gap);
        bucket.tokens = tokens;
        bucket.last = last;
        wait
    };
    if !wait.is_zero() {
        thread::sleep(wait);
    }
}

/// One token-bucket step: refill for elapsed time, then spend a token or
/// reserve the next slot. Pure so it can be tested without sleeping.
fn bucket_step(
    mut tokens: f64,
    mut last: std::time::Instant,
    now: std::time::Instant,
    gap: Duration,
) -> (f64, std::time::Instant, Duration) {
    let gap_ms = gap.as_secs_f64() * 1000.0;
    if last <= now {
        let elapsed_ms = now.saturating_duration_since(last).as_secs_f64() * 1000.0;
        tokens = (tokens + elapsed_ms / gap_ms).min(HOST_BUCKET_BURST);
        last = now;
    }
    if tokens >= 1.0 {
        (tokens - 1.0, last, Duration::ZERO)
    } else {
        let (slot, wait) = plan_slot(Some(last), now, gap);
        (0.0, slot, wait)
    }
}

/// Starting per-host in-flight cap.
///
/// The `pace` gap already spaces request *starts*; this bounds how many can be
/// outstanding at once, so a slow or throttled host does not accumulate an open
/// connection from every worker (the MCP server can run several scans at once).
const HOST_CONCURRENCY_START: usize = 4;
/// Ceiling the cap climbs back to once throttling eases.
const HOST_CONCURRENCY_MAX: usize = 16;
/// Consecutive `2xx` replies needed before the cap grows by one (additive
/// increase); `429`/`503` halves it instead (multiplicative decrease).
const HOST_CONCURRENCY_GROW_AFTER: u32 = 8;

struct HostGate {
    limit: usize,
    inflight: usize,
    ok_streak: u32,
}

static HOST_GATES: std::sync::LazyLock<Mutex<HashMap<String, HostGate>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));
static GATE_CV: std::sync::Condvar = std::sync::Condvar::new();

/// One in-flight slot for a host; dropped when the reply is in, which wakes a
/// waiter.
struct Permit {
    host: String,
}

impl Drop for Permit {
    fn drop(&mut self) {
        let mut gates = HOST_GATES.lock().unwrap();
        if let Some(gate) = gates.get_mut(&self.host) {
            gate.inflight = gate.inflight.saturating_sub(1);
        }
        drop(gates);
        GATE_CV.notify_one();
    }
}

/// Wait for an in-flight slot on `host`, then take it. Blocks while the host is
/// at its adaptive cap, so a throttled host is probed by fewer connections
/// instead of the whole pool.
fn acquire_slot(host: &str) -> Permit {
    let mut gates = HOST_GATES.lock().unwrap();
    loop {
        let ready = {
            let gate = gates.entry(host.to_string()).or_insert(HostGate {
                limit: HOST_CONCURRENCY_START,
                inflight: 0,
                ok_streak: 0,
            });
            if gate.inflight < gate.limit {
                gate.inflight += 1;
                true
            } else {
                false
            }
        };
        if ready {
            return Permit {
                host: host.to_string(),
            };
        }
        gates = GATE_CV.wait(gates).unwrap();
    }
}

/// Feed one reply into the per-host concurrency cap (AIMD). Kept apart from the
/// latency penalty so the cap still works when pacing is disabled.
fn note_gate(host: &str, status: u16) {
    let grew = {
        let mut gates = HOST_GATES.lock().unwrap();
        let Some(gate) = gates.get_mut(host) else {
            return;
        };
        match status {
            429 | 503 => {
                gate.limit = (gate.limit / 2).max(1);
                gate.ok_streak = 0;
                false
            }
            200..=299 => {
                gate.ok_streak += 1;
                if gate.ok_streak >= HOST_CONCURRENCY_GROW_AFTER {
                    gate.limit = (gate.limit + 1).min(HOST_CONCURRENCY_MAX);
                    gate.ok_streak = 0;
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    };
    if grew {
        GATE_CV.notify_one();
    }
}

/// Feed a transport failure into the per-host cap. A timeout or a broken
/// connection says the host is at least as overloaded as a `429`, so halve the
/// cap the same way and reset the success streak. The result is passed through
/// unchanged so callers keep their `?`.
fn note_failure<T>(host: &str, result: Result<T, String>) -> Result<T, String> {
    if result.is_err() {
        let mut gates = HOST_GATES.lock().unwrap();
        if let Some(gate) = gates.get_mut(host) {
            gate.limit = (gate.limit / 2).max(1);
            gate.ok_streak = 0;
        }
    }
    result
}

/// Pure planner: when the next slot opens and how long to wait for it.
fn plan_slot(
    previous: Option<std::time::Instant>,
    now: std::time::Instant,
    gap: Duration,
) -> (std::time::Instant, Duration) {
    let start = previous.unwrap_or(now).max(now);
    (start + gap, start - now)
}

/// Egress proxy configuration.
#[derive(Clone, Debug)]
pub enum Proxy {
    Http {
        host: String,
        port: u16,
        auth: Option<(String, String)>,
    },
    Https {
        host: String,
        port: u16,
        auth: Option<(String, String)>,
    },
    Socks5 {
        host: String,
        port: u16,
        auth: Option<(String, String)>,
    },
    Socks4 {
        host: String,
        port: u16,
    },
}

static PROXY: Mutex<Option<Proxy>> = Mutex::new(None);

/// Hosts that stay off the egress proxy (LAN mirrors, metrics sinks).
///
/// Rules follow `NO_PROXY`: `example.com` also matches `*.example.com`, a
/// leading dot or `*.` is accepted, `host:port` pins the port, and IP literals
/// or CIDR blocks match by address. `*` bypasses the proxy entirely.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bypass {
    all: bool,
    rules: Vec<BypassRule>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum BypassRule {
    /// Host and every subdomain.
    Suffix(String),
    /// Host and every subdomain on one port.
    SuffixPort(String, u16),
    /// IP literal or CIDR block.
    Cidr(IpAddr, u8),
}

impl Bypass {
    /// Parse a comma/whitespace separated bypass list.
    pub fn parse(spec: &str) -> Result<Self, String> {
        let mut bypass = Self::default();
        for token in spec.split(|c: char| c == ',' || c.is_whitespace()) {
            if !token.is_empty() {
                bypass.push_token(token)?;
            }
        }
        Ok(bypass)
    }

    /// Register a host (and any subdomain) discovered from a configured source.
    pub fn add_host(&mut self, host: &str) {
        let host = normalize_host(host);
        if host.is_empty() {
            return;
        }
        let rule = cidr(&host)
            .ok()
            .flatten()
            .unwrap_or(BypassRule::Suffix(host));
        if !self.rules.contains(&rule) {
            self.rules.push(rule);
        }
    }

    /// Register the host of an absolute URL, ignoring scheme, userinfo and path.
    pub fn add_url(&mut self, url: &str) {
        let Some((_, rest)) = url.split_once("://") else {
            return;
        };
        let authority = rest.split('/').next().unwrap_or(rest);
        let authority = authority
            .rsplit_once('@')
            .map(|(_, host)| host)
            .unwrap_or(authority);
        let host = match authority.rsplit_once(':') {
            Some((host, port)) if port.parse::<u16>().is_ok() => host,
            _ => authority,
        };
        self.add_host(host);
    }

    fn push_token(&mut self, token: &str) -> Result<(), String> {
        if token == "*" {
            self.all = true;
            return Ok(());
        }
        let (host, port) = split_bypass_port(token)?;
        let host = normalize_host(&host);
        if host.is_empty() {
            return Err(format!("empty host in {token:?}"));
        }
        let block = cidr(&host)?;
        let rule = match (block, port) {
            (Some(_), Some(_)) => {
                return Err(format!("CIDR with a port is not supported: {token}"));
            }
            (Some(rule), None) => rule,
            (None, Some(port)) => BypassRule::SuffixPort(host, port),
            (None, None) => BypassRule::Suffix(host),
        };
        if !self.rules.contains(&rule) {
            self.rules.push(rule);
        }
        Ok(())
    }

    fn matches(&self, host: &str, port: u16) -> bool {
        if self.all {
            return true;
        }
        let host = normalize_host(host);
        let ip = host.parse::<IpAddr>().ok();
        self.rules.iter().any(|rule| match rule {
            BypassRule::Suffix(suffix) => host_matches(&host, suffix),
            BypassRule::SuffixPort(suffix, rule_port) => {
                *rule_port == port && host_matches(&host, suffix)
            }
            BypassRule::Cidr(net, prefix) => ip.is_some_and(|ip| cidr_contains(*net, *prefix, ip)),
        })
    }

    /// Canonical, order-independent form used to key the incremental state.
    pub fn signature(&self) -> String {
        if self.all {
            return "*".to_string();
        }
        let mut parts: Vec<String> = self
            .rules
            .iter()
            .map(|rule| match rule {
                BypassRule::Suffix(host) => format!("d:{host}"),
                BypassRule::SuffixPort(host, port) => format!("p:{host}:{port}"),
                BypassRule::Cidr(ip, prefix) => format!("n:{ip}/{prefix}"),
            })
            .collect();
        parts.sort();
        parts.join(",")
    }
}

/// The explicit bypass list, plus hosts learned from configured local sources.
static BYPASS: Mutex<Bypass> = Mutex::new(Bypass {
    all: false,
    rules: Vec::new(),
});
/// When set (`--proxy-all`), skip the automatic LAN detection; explicit rules
/// still apply.
static PROXY_ALL: AtomicBool = AtomicBool::new(false);

/// Replace the bypass list.
pub fn set_bypass(bypass: Bypass) {
    *BYPASS.lock().unwrap() = bypass;
}

/// Add a host that must be reached directly.
pub fn add_bypass_host(host: &str) {
    BYPASS.lock().unwrap().add_host(host);
}

/// Add the host of a configured source URL (Nexus, cargo registry, metrics sink).
pub fn add_bypass_url(url: &str) {
    BYPASS.lock().unwrap().add_url(url);
}

/// Disable the automatic LAN detection (`--proxy-all`).
pub fn set_proxy_all(on: bool) {
    PROXY_ALL.store(on, Ordering::Relaxed);
}

/// Custom resolver for the direct path (`--dns-server` / `--dns-search`).
/// `None` means "use the system resolver".
static DNS: Mutex<Option<crate::dns::DnsConfig>> = Mutex::new(None);

/// Replace the custom DNS resolver. A config without servers disables it.
pub fn set_dns(cfg: crate::dns::DnsConfig) {
    let mut slot = DNS.lock().unwrap();
    *slot = cfg.is_active().then_some(cfg);
}

/// Static `host:port -> IP` overrides (`--resolve`), applied before the system
/// resolver. IP-literal targets ignore it.
static RESOLVE: std::sync::LazyLock<Mutex<HashMap<(String, u16), IpAddr>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

/// Register a `host:port -> ip` override.
pub fn add_resolve(host: &str, port: u16, ip: IpAddr) {
    RESOLVE
        .lock()
        .unwrap()
        .insert((normalize_host(host), port), ip);
}

/// Parse a `host:port:ip` override (`--resolve`).
///
/// IPv6 literals may be bracketed on either side (`[fd00::1]:443:10.0.0.5`,
/// `nexus.corp:8443:[fd00::5]`); a bare IPv6 address is accepted as the
/// address part. An IPv6 *host* must be bracketed.
pub fn parse_resolve(spec: &str) -> Result<(String, u16, IpAddr), String> {
    let spec = spec.trim();
    let (host, rest) = if let Some(inner) = spec.strip_prefix('[') {
        let (host, after) = inner
            .split_once(']')
            .ok_or_else(|| format!("unterminated IPv6 host in {spec:?}"))?;
        let rest = after
            .strip_prefix(':')
            .ok_or_else(|| format!("missing port in {spec:?}"))?;
        (host, rest)
    } else {
        spec.split_once(':')
            .ok_or_else(|| format!("expected host:port:ip, got {spec:?}"))?
    };
    let (port, ip) = rest
        .split_once(':')
        .ok_or_else(|| format!("expected host:port:ip, got {spec:?}"))?;
    let host = normalize_host(host);
    if host.is_empty() {
        return Err(format!("empty host in {spec:?}"));
    }
    let port: u16 = port.parse().map_err(|_| format!("bad port in {spec:?}"))?;
    let ip = ip.trim();
    let ip = ip
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(ip);
    let ip: IpAddr = ip
        .parse()
        .map_err(|_| format!("bad IP address in {spec:?}"))?;
    Ok((host, port, ip))
}

fn resolve_override(host: &str, port: u16) -> Option<IpAddr> {
    RESOLVE
        .lock()
        .unwrap()
        .get(&(normalize_host(host), port))
        .copied()
}

/// Choose the egress route for one request. Explicit rules always win; the
/// automatic LAN rule can be turned off with `proxy_all`.
fn route(
    proxy: Option<Proxy>,
    bypass: &Bypass,
    proxy_all: bool,
    host: &str,
    port: u16,
) -> Option<Proxy> {
    if bypass.all || bypass.matches(host, port) || (!proxy_all && is_local_host(host)) {
        None
    } else {
        proxy
    }
}

fn proxy_for(host: &str, port: u16) -> Option<Proxy> {
    // Lock order is PROXY then BYPASS, matching `proxy_signature`.
    let proxy = proxy();
    let bypass = BYPASS.lock().unwrap();
    route(
        proxy,
        &bypass,
        PROXY_ALL.load(Ordering::Relaxed),
        host,
        port,
    )
}

/// Strip `*.`, a leading dot, IPv6 brackets and a trailing root dot; fold case.
fn normalize_host(host: &str) -> String {
    let host = host.trim();
    let host = host.strip_prefix("*.").unwrap_or(host);
    let host = host.strip_prefix('.').unwrap_or(host);
    let host = host.strip_prefix('[').unwrap_or(host);
    let host = host.strip_suffix(']').unwrap_or(host);
    host.trim_end_matches('.').to_ascii_lowercase()
}

fn host_matches(host: &str, suffix: &str) -> bool {
    host == suffix || host.ends_with(&format!(".{suffix}"))
}

/// Split an optional `:port` from a bypass token. A bare IPv6 literal carries
/// no port; with one it must be bracketed (`[::1]:8443`).
fn split_bypass_port(token: &str) -> Result<(String, Option<u16>), String> {
    if let Some(rest) = token.strip_prefix('[') {
        let Some((inner, tail)) = rest.split_once(']') else {
            return Err(format!("bad IPv6 literal: {token}"));
        };
        if inner.parse::<IpAddr>().is_err() {
            return Err(format!("bad IPv6 literal: {token}"));
        }
        return match tail {
            "" => Ok((inner.to_string(), None)),
            tail => match tail.strip_prefix(':').and_then(|p| p.parse::<u16>().ok()) {
                Some(port) => Ok((inner.to_string(), Some(port))),
                None => Err(format!("bad port in {token:?}")),
            },
        };
    }
    if token.parse::<IpAddr>().is_ok() {
        return Ok((token.to_string(), None));
    }
    match token.rsplit_once(':') {
        Some((host, port)) => {
            if host.contains(':') {
                // IPv6 CIDR such as `fd00::/8`.
                return Ok((token.to_string(), None));
            }
            match port.parse::<u16>() {
                Ok(port) => Ok((host.to_string(), Some(port))),
                Err(_) => Err(format!("bad port in {token:?}")),
            }
        }
        None => Ok((token.to_string(), None)),
    }
}

/// Parse an IP literal or CIDR block.
fn cidr(token: &str) -> Result<Option<BypassRule>, String> {
    if let Some((addr, prefix)) = token.split_once('/') {
        let ip: IpAddr = addr.parse().map_err(|_| format!("bad CIDR: {token}"))?;
        let prefix: u8 = prefix
            .parse()
            .map_err(|_| format!("bad CIDR prefix: {token}"))?;
        let max = if ip.is_ipv4() { 32 } else { 128 };
        if prefix > max {
            return Err(format!("CIDR prefix out of range: {token}"));
        }
        return Ok(Some(BypassRule::Cidr(ip, prefix)));
    }
    Ok(token
        .parse::<IpAddr>()
        .ok()
        .map(|ip| BypassRule::Cidr(ip, if ip.is_ipv4() { 32 } else { 128 })))
}

fn cidr_contains(net: IpAddr, prefix: u8, ip: IpAddr) -> bool {
    match (net, ip) {
        (IpAddr::V4(net), IpAddr::V4(ip)) => {
            let mask = if prefix == 0 {
                0
            } else {
                u32::MAX << (32 - u32::from(prefix))
            };
            (u32::from(net) & mask) == (u32::from(ip) & mask)
        }
        (IpAddr::V6(net), IpAddr::V6(ip)) => {
            let mask = if prefix == 0 {
                0
            } else {
                u128::MAX << (128 - u32::from(prefix))
            };
            (u128::from(net) & mask) == (u128::from(ip) & mask)
        }
        _ => false,
    }
}

/// Zero-config LAN detection: loopback/RFC1918/link-local addresses, single
/// label hosts (`nexus`, `goproxy`) and common internal suffixes.
fn is_local_host(host: &str) -> bool {
    let host = normalize_host(host);
    if host.is_empty() {
        return false;
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return is_local_ip(ip);
    }
    if host == "localhost" || !host.contains('.') {
        return true;
    }
    const SUFFIXES: &[&str] = &[
        ".local",
        ".internal",
        ".intranet",
        ".lan",
        ".corp",
        ".home",
        ".localdomain",
    ];
    SUFFIXES.iter().any(|suffix| host.ends_with(suffix))
}

fn is_local_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let octets = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || (octets[0] == 100 && (64..=127).contains(&octets[1]))
        }
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_unique_local()
                || v6.is_unicast_link_local()
        }
    }
}

/// Signature of the configured egress path (scheme/host/port plus bypass rules,
/// never the credentials), used to key the incremental state cache.
pub fn proxy_signature() -> String {
    let base = match PROXY.lock().unwrap().as_ref() {
        None => "none".to_string(),
        Some(Proxy::Http { host, port, .. }) => format!("http://{host}:{port}"),
        Some(Proxy::Https { host, port, .. }) => format!("https://{host}:{port}"),
        Some(Proxy::Socks5 { host, port, .. }) => format!("socks5://{host}:{port}"),
        Some(Proxy::Socks4 { host, port }) => format!("socks4://{host}:{port}"),
    };
    let lane = if PROXY_ALL.load(Ordering::Relaxed) {
        "explicit"
    } else {
        "auto"
    };
    let bypass = BYPASS.lock().unwrap().signature();
    let resolve = {
        let map = RESOLVE.lock().unwrap();
        let mut parts: Vec<String> = map
            .iter()
            .map(|((host, port), ip)| format!("{host}:{port}={ip}"))
            .collect();
        parts.sort();
        parts.join(",")
    };
    let dns = DNS
        .lock()
        .unwrap()
        .as_ref()
        .map(crate::dns::DnsConfig::signature)
        .unwrap_or_else(|| "none".to_string());
    let hosts = crate::hosts::signature();
    format!("{base}|bypass:{bypass}|lane:{lane}|resolve:{resolve}|hosts:{hosts}|dns:{dns}")
}

/// Did this error come from the network layer rather than from the server's
/// answer about a specific package?
///
/// Only transport failures mean "the mirror is down". An HTTP status (404, 401,
/// 403, 500) or a malformed document is the mirror answering — it is alive, and
/// the problem belongs to that one package, so it must not trip the circuit
/// breaker for the whole ecosystem.
pub fn is_transport_error(err: &str) -> bool {
    if err.starts_with("http error:") {
        return false;
    }
    const LAYER: &[&str] = &[
        "dns ",
        "no address for ",
        "proxy: eof before response",
        "connect ",
        "tls:",
        "write:",
        "read:",
        "eof",
        "bad status line",
        "proxy write:",
        "proxy read:",
        "socks5:",
        "socks4:",
        "bad host",
        "proxy port:",
    ];
    LAYER.iter().any(|p| err.starts_with(p))
}

static TIMEOUT_SECS: AtomicU64 = AtomicU64::new(20);

thread_local! {
    /// Per-thread timeout override, used by concurrent MCP requests so one
    /// call's `timeout_secs` never changes another call's network behavior.
    static TL_TIMEOUT: Cell<Option<u64>> = const { Cell::new(None) };
}

/// Set (or clear, with `None`) the timeout override for the current thread.
pub fn set_thread_timeout(secs: Option<u64>) {
    TL_TIMEOUT.with(|t| t.set(secs));
}
static CA_CERTS: Mutex<Option<Vec<Vec<u8>>>> = Mutex::new(None);

/// Set (or clear) the egress proxy.
pub fn set_proxy(proxy: Option<Proxy>) {
    *PROXY.lock().unwrap() = proxy;
}

fn proxy() -> Option<Proxy> {
    PROXY.lock().unwrap().clone()
}

/// Set the per-request timeout (connect + read + write) in seconds.
pub fn set_timeout_secs(secs: u64) {
    TIMEOUT_SECS.store(secs.max(1), Ordering::Relaxed);
}

pub(crate) fn timeout() -> Duration {
    let secs = TL_TIMEOUT
        .with(|t| t.get())
        .unwrap_or_else(|| TIMEOUT_SECS.load(Ordering::Relaxed));
    Duration::from_secs(secs.max(1))
}

/// Add a PEM CA bundle (e.g. a corporate CA) to the trust roots.
pub fn set_ca_cert(path: &std::path::Path) -> Result<(), String> {
    let pem = std::fs::read_to_string(path).map_err(|e| format!("ca cert: {e}"))?;
    let der = pem_to_der(&pem)?;
    *CA_CERTS.lock().unwrap() = Some(der);
    Ok(())
}

fn pem_to_der(pem: &str) -> Result<Vec<Vec<u8>>, String> {
    let mut out = Vec::new();
    let mut in_cert = false;
    let mut b64 = String::new();
    for line in pem.lines() {
        let l = line.trim();
        if l.contains("BEGIN CERTIFICATE") {
            in_cert = true;
            b64.clear();
        } else if l.contains("END CERTIFICATE") {
            if let Some(der) = b64_decode(&b64) {
                out.push(der);
            }
            in_cert = false;
        } else if in_cert {
            b64.push_str(l);
        }
    }
    if out.is_empty() {
        return Err("ca cert: no certificates found in PEM".into());
    }
    Ok(out)
}

fn b64_decode(s: &str) -> Option<Vec<u8>> {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0u32;
    for c in s.bytes() {
        if c == b'=' || c.is_ascii_whitespace() {
            continue;
        }
        let v = T.iter().position(|&x| x == c)? as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Some(out)
}

/// Parse a proxy URL such as `socks5://user:pass@host:1080` or `http://host:8080`.
pub fn parse_proxy(url: &str) -> Result<Proxy, String> {
    let url = url.trim();
    let (scheme, rest) = url
        .split_once("://")
        .ok_or("proxy URL needs `scheme://host:port`")?;
    let (auth, hostport) = match rest.rsplit_once('@') {
        Some((userinfo, hp)) => {
            let (u, p) = userinfo.split_once(':').unwrap_or((userinfo, ""));
            (Some((u.to_string(), p.to_string())), hp)
        }
        None => (None, rest),
    };
    let (host, port) = hostport.rsplit_once(':').ok_or("proxy URL needs a port")?;
    let port: u16 = port.parse().map_err(|e| format!("proxy port: {e}"))?;
    let host = host.trim_matches(['[', ']']).to_string();
    match scheme.to_lowercase().as_str() {
        "http" => Ok(Proxy::Http { host, port, auth }),
        "https" => Ok(Proxy::Https { host, port, auth }),
        "socks5" | "socks5h" => Ok(Proxy::Socks5 { host, port, auth }),
        "socks4" | "socks4a" => Ok(Proxy::Socks4 { host, port }),
        _ => Err(format!("unsupported proxy scheme: {scheme}")),
    }
}

fn base64(input: &str) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = input.as_bytes();
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Resolve a **direct** target: IP literal, then `--resolve`, then the hosts
/// file, then the custom DNS resolver (when configured), then the system
/// resolver.
fn resolve_target(host: &str, port: u16) -> Result<Vec<SocketAddr>, String> {
    let name = normalize_host(host);
    // An IP literal is used as-is; `--resolve` only maps names.
    if let Ok(ip) = name.parse::<IpAddr>() {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    if let Some(ip) = resolve_override(&name, port) {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    if let Some(ips) = crate::hosts::lookup(&name)
        && !ips.is_empty()
    {
        return Ok(sort_ipv4_first(
            ips.into_iter()
                .map(|ip| SocketAddr::new(ip, port))
                .collect(),
        ));
    }
    let dns = DNS.lock().unwrap().clone();
    if let Some(cfg) = dns {
        match crate::dns::resolve(&name, &cfg.servers, &cfg.search) {
            Ok(addrs) => {
                if addrs.is_empty() {
                    return Err(format!("dns {host}: no address"));
                }
                return Ok(sort_ipv4_first(
                    addrs
                        .into_iter()
                        .map(|ip| SocketAddr::new(ip, port))
                        .collect(),
                ));
            }
            // The name does not exist at the custom server: terminal, no
            // fallback to the system resolver.
            Err(crate::dns::DnsError::NotFound) => {
                return Err(format!("dns {host}: name not found"));
            }
            // The server was unreachable: fall back to the system resolver.
            Err(crate::dns::DnsError::Transport(_)) => {}
        }
    }
    system_resolve(host, port)
}

/// Resolve a **proxy endpoint**: system resolver only, so a custom DNS server
/// can never break the egress path.
fn resolve_target_system(host: &str, port: u16) -> Result<Vec<SocketAddr>, String> {
    let name = normalize_host(host);
    if let Ok(ip) = name.parse::<IpAddr>() {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    if let Some(ip) = resolve_override(&name, port) {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    system_resolve(host, port)
}

fn system_resolve(host: &str, port: u16) -> Result<Vec<SocketAddr>, String> {
    let addresses: Vec<SocketAddr> = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("dns {host}: {e}"))?
        .collect();
    if addresses.is_empty() {
        return Err(format!("no address for {host}"));
    }
    Ok(sort_ipv4_first(addresses))
}

/// Prefer IPv4: a host whose AAAA entry is unreachable (a broken IPv6 route)
/// otherwise burns the whole connect timeout before the A record is tried.
fn sort_ipv4_first(mut addresses: Vec<SocketAddr>) -> Vec<SocketAddr> {
    addresses.sort_by_key(|addr| !addr.is_ipv4());
    addresses
}

fn connect_addrs(host: &str, port: u16, addresses: Vec<SocketAddr>) -> Result<TcpStream, String> {
    let mut last = format!("no usable address for {host}:{port}");
    for addr in addresses {
        match TcpStream::connect_timeout(&addr, timeout()) {
            Ok(sock) => {
                let _ = sock.set_read_timeout(Some(timeout()));
                let _ = sock.set_write_timeout(Some(timeout()));
                return Ok(sock);
            }
            Err(e) => last = format!("connect {addr}: {e}"),
        }
    }
    Err(last)
}

fn tcp_connect(host: &str, port: u16) -> Result<TcpStream, String> {
    let addresses = resolve_target(host, port)?;
    connect_addrs(host, port, addresses)
}

fn tcp_connect_system(host: &str, port: u16) -> Result<TcpStream, String> {
    let addresses = resolve_target_system(host, port)?;
    connect_addrs(host, port, addresses)
}

/// A rustls client config trusting the bundled webpki roots plus any CA added
/// via [`set_ca_cert`]. Shared by HTTPS and DNS-over-TLS.
pub(crate) fn tls_client_config() -> Arc<rustls::ClientConfig> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    if let Some(ders) = CA_CERTS.lock().unwrap().clone() {
        for der in ders {
            let _ = roots.add(rustls::pki_types::CertificateDer::from(der));
        }
    }
    Arc::new(
        rustls::ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth(),
    )
}

fn rustls_conn(host: &str) -> Result<rustls::ClientConnection, String> {
    let server_name = rustls::pki_types::ServerName::try_from(host.to_string())
        .map_err(|e| format!("bad host {host}: {e:?}"))?;
    rustls::ClientConnection::new(tls_client_config(), server_name).map_err(|e| format!("tls: {e}"))
}

/// The transport under the target TLS session.
enum Underlying {
    /// Direct (or HTTP/SOCKS-tunneled) TCP to the target.
    Direct(TcpStream),
    /// TLS to an HTTPS proxy, with a CONNECT tunnel already established.
    ProxyTls {
        conn: Box<rustls::ClientConnection>,
        sock: TcpStream,
    },
}

struct Connection {
    target: rustls::ClientConnection,
    underlying: Underlying,
}

impl Connection {
    fn connect(host: &str, port: u16) -> Result<Self, String> {
        let underlying = match proxy_for(host, port) {
            Some(p) => connect_via_proxy(&p, host, port)?,
            None => Underlying::Direct(tcp_connect(host, port)?),
        };
        Ok(Self {
            target: rustls_conn(host)?,
            underlying,
        })
    }

    fn request(&mut self, request: &str) -> Result<Response, String> {
        match &mut self.underlying {
            Underlying::Direct(sock) => {
                // A pooled connection may carry another thread's timeout; apply
                // this thread's value before every request.
                let t = timeout();
                let _ = sock.set_read_timeout(Some(t));
                let _ = sock.set_write_timeout(Some(t));
                let mut stream = rustls::Stream::new(&mut self.target, sock);
                stream
                    .write_all(request.as_bytes())
                    .map_err(|e| format!("write: {e}"))?;
                read_response(&mut stream)
            }
            Underlying::ProxyTls { conn, sock } => {
                let t = timeout();
                let _ = sock.set_read_timeout(Some(t));
                let _ = sock.set_write_timeout(Some(t));
                let mut proxy_stream = rustls::Stream::new(conn.as_mut(), sock);
                let mut target_stream = rustls::Stream::new(&mut self.target, &mut proxy_stream);
                target_stream
                    .write_all(request.as_bytes())
                    .map_err(|e| format!("write: {e}"))?;
                read_response(&mut target_stream)
            }
        }
    }
}

fn connect_via_proxy(
    proxy: &Proxy,
    target_host: &str,
    target_port: u16,
) -> Result<Underlying, String> {
    match proxy {
        Proxy::Http { host, port, auth } => {
            let mut sock = tcp_connect_system(host, *port)?;
            http_connect(&mut sock, auth.as_ref(), target_host, target_port)?;
            read_connect_ok(&mut sock)?;
            Ok(Underlying::Direct(sock))
        }
        Proxy::Https { host, port, auth } => {
            let mut sock = tcp_connect_system(host, *port)?;
            let mut conn = rustls_conn(host)?;
            {
                let mut tls = rustls::Stream::new(&mut conn, &mut sock);
                http_connect(&mut tls, auth.as_ref(), target_host, target_port)?;
                read_connect_ok(&mut tls)?;
            }
            Ok(Underlying::ProxyTls {
                conn: Box::new(conn),
                sock,
            })
        }
        Proxy::Socks5 { host, port, auth } => {
            let mut sock = tcp_connect_system(host, *port)?;
            socks5(&mut sock, auth.as_ref(), target_host, target_port)?;
            Ok(Underlying::Direct(sock))
        }
        Proxy::Socks4 { host, port } => {
            let mut sock = tcp_connect_system(host, *port)?;
            socks4a(&mut sock, target_host, target_port)?;
            Ok(Underlying::Direct(sock))
        }
    }
}

fn http_connect(
    stream: &mut impl Write,
    auth: Option<&(String, String)>,
    host: &str,
    port: u16,
) -> Result<(), String> {
    let mut req = format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n");
    if let Some((user, pass)) = auth {
        req.push_str(&format!(
            "Proxy-Authorization: Basic {}\r\n",
            base64(&format!("{user}:{pass}"))
        ));
    }
    req.push_str("\r\n");
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("proxy write: {e}"))?;
    Ok(())
}

fn read_connect_ok(stream: &mut impl Read) -> Result<(), String> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        let n = stream
            .read(&mut chunk)
            .map_err(|e| format!("proxy read: {e}"))?;
        if n == 0 {
            return Err("proxy: eof before response".into());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find(&buf, b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buf[..pos]);
            let ok = head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200");
            return if ok {
                Ok(())
            } else {
                Err(format!(
                    "proxy CONNECT failed: {}",
                    head.lines().next().unwrap_or("")
                ))
            };
        }
        if buf.len() > 16 * 1024 {
            return Err("proxy: headers too large".into());
        }
    }
}

fn socks5(
    sock: &mut TcpStream,
    auth: Option<&(String, String)>,
    host: &str,
    port: u16,
) -> Result<(), String> {
    // Greeting: no-auth, and username/password if credentials are configured.
    let methods: &[u8] = if auth.is_some() {
        &[0x00, 0x02]
    } else {
        &[0x00]
    };
    let mut greet = vec![0x05, methods.len() as u8];
    greet.extend_from_slice(methods);
    sock.write_all(&greet).map_err(|e| format!("socks5: {e}"))?;
    let mut ver = [0u8; 2];
    sock.read_exact(&mut ver)
        .map_err(|e| format!("socks5: {e}"))?;
    if ver[0] != 0x05 {
        return Err("socks5: bad greeting version".into());
    }
    match ver[1] {
        0x00 => {}
        0x02 => {
            let (user, pass) = auth.ok_or("socks5: proxy requires auth")?;
            if user.len() > 255 || pass.len() > 255 {
                return Err("socks5: credentials too long (max 255 bytes)".into());
            }
            let mut req = vec![0x01, user.len() as u8];
            req.extend_from_slice(user.as_bytes());
            req.push(pass.len() as u8);
            req.extend_from_slice(pass.as_bytes());
            sock.write_all(&req).map_err(|e| format!("socks5: {e}"))?;
            let mut st = [0u8; 2];
            sock.read_exact(&mut st)
                .map_err(|e| format!("socks5: {e}"))?;
            if st[1] != 0x00 {
                return Err("socks5: authentication failed".into());
            }
        }
        other => return Err(format!("socks5: bad method {other}")),
    }
    let host_bytes = host.as_bytes();
    if host_bytes.len() > 255 {
        return Err("socks5: hostname too long (max 255 bytes)".into());
    }
    let mut req = vec![0x05, 0x01, 0x00, 0x03, host_bytes.len() as u8];
    req.extend_from_slice(host_bytes);
    req.extend_from_slice(&port.to_be_bytes());
    sock.write_all(&req).map_err(|e| format!("socks5: {e}"))?;
    let mut head = [0u8; 4];
    sock.read_exact(&mut head)
        .map_err(|e| format!("socks5: {e}"))?;
    if head[0] != 0x05 || head[1] != 0x00 {
        return Err(format!("socks5: connect failed (code {})", head[1]));
    }
    match head[3] {
        0x01 => {
            let mut b = [0u8; 6];
            sock.read_exact(&mut b)
                .map_err(|e| format!("socks5: {e}"))?;
        }
        0x03 => {
            let mut l = [0u8; 1];
            sock.read_exact(&mut l)
                .map_err(|e| format!("socks5: {e}"))?;
            let mut b = vec![0u8; l[0] as usize + 2];
            sock.read_exact(&mut b)
                .map_err(|e| format!("socks5: {e}"))?;
        }
        0x04 => {
            let mut b = [0u8; 18];
            sock.read_exact(&mut b)
                .map_err(|e| format!("socks5: {e}"))?;
        }
        _ => return Err("socks5: bad address type".into()),
    }
    Ok(())
}

fn socks4a(sock: &mut TcpStream, host: &str, port: u16) -> Result<(), String> {
    let mut req = vec![0x04, 0x01];
    req.extend_from_slice(&port.to_be_bytes());
    req.extend_from_slice(&[0, 0, 0, 1]); // 0.0.0.1 => SOCKS4a (domain name follows)
    req.push(0); // empty user id
    req.extend_from_slice(host.as_bytes());
    req.push(0);
    sock.write_all(&req).map_err(|e| format!("socks4: {e}"))?;
    let mut resp = [0u8; 8];
    sock.read_exact(&mut resp)
        .map_err(|e| format!("socks4: {e}"))?;
    if resp[0] != 0x00 || resp[1] != 0x5a {
        return Err(format!("socks4: connect failed (code {})", resp[1]));
    }
    Ok(())
}

struct Pool {
    inner: Mutex<HashMap<String, Vec<Connection>>>,
}

impl Pool {
    fn new() -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
        }
    }

    fn take(&self, key: &str) -> Option<Connection> {
        self.inner
            .lock()
            .unwrap()
            .get_mut(key)
            .and_then(|v| v.pop())
    }

    fn put(&self, key: &str, conn: Connection) {
        self.inner
            .lock()
            .unwrap()
            .entry(key.to_string())
            .or_default()
            .push(conn);
    }

    fn request(&self, host: &str, port: u16, request: &str) -> Result<Response, String> {
        // The same host on different ports (443 vs a metrics endpoint on :8428)
        // is a different endpoint, so the pool key carries the port. The route
        // is part of the key too: bypass settings can change between MCP calls.
        let route = if proxy_for(host, port).is_some() {
            "proxy"
        } else {
            "direct"
        };
        let key = format!("{host}:{port}:{route}");
        if let Some(mut conn) = self.take(&key)
            && let Ok(resp) = conn.request(request)
        {
            if resp.reusable {
                self.put(&key, conn);
            }
            return Ok(resp);
        }
        let mut conn = Connection::connect(host, port)?;
        let resp = conn.request(request)?;
        if resp.reusable {
            self.put(&key, conn);
        }
        Ok(resp)
    }
}

static POOL: OnceLock<Pool> = OnceLock::new();

fn pool() -> &'static Pool {
    POOL.get_or_init(Pool::new)
}

/// Default maximum response body we are willing to buffer (guards against
/// hostile servers). 32 MiB covers the largest real registry documents with
/// headroom (measured: PyPI `botocore` ~4 MiB). A package whose document is
/// larger — npm `vite`'s full packument is 39 MB — is refused; the npm lookup
/// avoids that by reading `/{name}/latest` instead, and other registries can
/// raise the limit with `DEPS_WATCH_MAX_BODY_BYTES`.
const DEFAULT_MAX_BODY: usize = 32 * 1024 * 1024;

/// Upper bound for `DEPS_WATCH_MAX_BODY_BYTES`, so a stray value cannot turn the
/// guard off or exhaust memory.
const MAX_BODY_CEILING: usize = 512 * 1024 * 1024;

/// Buffer limit for one response body. `DEPS_WATCH_MAX_BODY_BYTES` overrides the
/// default; values below 1 MiB or above [`MAX_BODY_CEILING`] are clamped.
fn max_body() -> usize {
    static LIMIT: OnceLock<usize> = OnceLock::new();
    *LIMIT
        .get_or_init(|| parse_max_body(std::env::var("DEPS_WATCH_MAX_BODY_BYTES").ok().as_deref()))
}

fn parse_max_body(raw: Option<&str>) -> usize {
    raw.and_then(|v| v.trim().parse::<usize>().ok())
        .map(|v| v.clamp(1024 * 1024, MAX_BODY_CEILING))
        .unwrap_or(DEFAULT_MAX_BODY)
}

/// A parsed HTTP response.
struct Response {
    status: u16,
    location: Option<String>,
    retry_after: Option<String>,
    /// `ETag` of the reply, kept for conditional revalidation.
    etag: Option<String>,
    /// `Last-Modified` of the reply, kept for conditional revalidation.
    last_modified: Option<String>,
    body: String,
    reusable: bool,
}

fn status_code(head: &str) -> Option<u16> {
    let line = head.lines().next()?;
    let mut parts = line.split_whitespace();
    parts.next()?;
    parts.next()?.parse().ok()
}

fn header_value(head: &str, name: &str) -> Option<String> {
    for line in head.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':')
            && k.trim().eq_ignore_ascii_case(name)
        {
            return Some(v.trim().to_string());
        }
    }
    None
}

/// Resolve a redirect `Location` against the request host.
fn redirect_target(
    base_host: &str,
    base_port: u16,
    location: &str,
    scheme: &str,
) -> Result<(String, u16, String), String> {
    let loc = location.trim();
    let default_port = if scheme.eq_ignore_ascii_case("https") {
        443
    } else {
        80
    };
    if let Some((sch, rest)) = loc.split_once("://") {
        if !sch.eq_ignore_ascii_case(scheme) {
            return Err(format!("redirect to unsupported scheme: {loc}"));
        }
        let (authority, path) = match rest.split_once('/') {
            Some((h, p)) => (h, format!("/{p}")),
            None => (rest, "/".to_string()),
        };
        let (host, port) = split_host_port(authority, default_port)?;
        return Ok((host, port, path));
    }
    if loc.starts_with('/') {
        return Ok((base_host.to_string(), base_port, loc.to_string()));
    }
    Err(format!("unsupported redirect Location: {loc}"))
}

/// How many times a 429 reply is retried.
const RETRY_ATTEMPTS: usize = 2;

/// Longest `Retry-After` we are willing to wait out. The worker pool is shared,
/// so a "come back in an hour" hint must not stall the whole scan: beyond this
/// cap we fail fast instead of retrying.
const RETRY_AFTER_CAP_SECS: u64 = 30;

/// `Retry-After` as delta-seconds. The HTTP-date form (and anything else) maps
/// to `None`, which falls back to the default backoff.
fn parse_retry_after(raw: &str) -> Option<u64> {
    raw.trim().parse::<u64>().ok()
}

/// Delays to sleep through before each retry of a 429 reply. Empty means "do
/// not retry at all".
///
/// Without a usable `Retry-After` the waits double from 2 s (2 s, then 4 s);
/// with a hint every retry waits what the server asked for.
fn retry_delays(retry_after: Option<&str>) -> Vec<Duration> {
    match retry_after.and_then(parse_retry_after) {
        Some(secs) if secs > RETRY_AFTER_CAP_SECS => Vec::new(),
        Some(secs) => vec![Duration::from_secs(secs); RETRY_ATTEMPTS],
        None => (0..RETRY_ATTEMPTS)
            .map(|i| Duration::from_secs(2 << i))
            .collect(),
    }
}

/// Scale `base` by `fraction` in `[0, 1]`, giving full-jitter backoff: the wait
/// is uniform in `[0, base]` instead of a fixed stride, so retries from many
/// workers spread out instead of synchronising.
fn full_jitter(base: Duration, fraction: f64) -> Duration {
    base.mul_f64(fraction.clamp(0.0, 1.0))
}

/// A pseudo-random fraction in `[0, 1)` for jitter. Uses a per-thread xorshift
/// seeded from the clock so no extra dependency is needed.
fn random_fraction() -> f64 {
    thread_local! {
        static STATE: Cell<u64> = const { Cell::new(0) };
    }
    STATE.with(|slot| {
        let mut x = slot.get();
        if x == 0 {
            x = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0x9E37_79B9_7F4A_7C15)
                | 1;
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        slot.set(x);
        (x >> 11) as f64 / (1u64 << 53) as f64
    })
}

/// Perform one HTTPS GET on the default port (following up to 5 redirects).
pub fn https_get(host: &str, path: &str) -> Result<String, String> {
    https_get_addr(host, 443, path)
}

/// Cache key the conditional HTTP cache uses for an `https://host/path` GET on
/// the default port, so callers with a parsed view can address the same entry.
pub fn https_cache_key(host: &str, path: &str) -> String {
    format!("https://{host}:443{path}")
}

/// Perform one HTTPS GET on an explicit port (following up to 5 redirects).
/// A relative (same-host) redirect keeps the request port; an absolute redirect
/// uses the port from `Location`, or the scheme default when it omits one.
pub fn https_get_addr(host: &str, port: u16, path: &str) -> Result<String, String> {
    // Replay answers from a recording; a miss is an explicit error, never a
    // silent network fallback.
    let key = crate::replay::get_key("https", host, port, path);
    if let Some(result) = crate::replay::replay(&key) {
        return result;
    }
    let result = https_get_addr_net(host, port, path);
    if let Ok(body) = &result {
        crate::replay::record(&key, body);
    }
    result
}

fn https_get_addr_net(host: &str, port: u16, path: &str) -> Result<String, String> {
    // Offline: never open a socket; answer from the cached body when we have it.
    if crate::offline::enabled() {
        let cache_key = format!("https://{host}:{port}{path}");
        return crate::http_cache::body(&cache_key)
            .ok_or_else(|| format!("offline: no cached response for {cache_key}"));
    }
    let mut host = host.to_string();
    let mut port = port;
    let mut path = path.to_string();
    for _ in 0..5 {
        // HTTP/1.1 requires the port in Host when it is not the scheme default.
        let host_header = if port == 443 {
            host.clone()
        } else {
            format!("{host}:{port}")
        };
        // A cached body revalidates with its validators instead of being
        // downloaded again: the registry answers 304 and we reuse the bytes.
        let cache_key = format!("https://{host}:{port}{path}");
        let conditional = crate::http_cache::conditional_headers(&cache_key);
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {host_header}\r\nUser-Agent: {UA}\r\nAccept: */*\r\n{conditional}Connection: keep-alive\r\n\r\n"
        );
        let mut resp = {
            let _slot = acquire_slot(&host);
            pace(&host);
            let started = std::time::Instant::now();
            let r = note_failure(&host, pool().request(&host, port, &req))?;
            crate::metrics::note_request(&host, started.elapsed().as_micros() as u64);
            crate::metrics::note_body_bytes(r.body.len());
            note_status(&host, r.status);
            r
        };
        // crates.io answers 429 when the worker pool bursts at it; waiting
        // turns rate limits into slow successes. `Retry-After` is honoured when
        // the server sends delta-seconds; a hint above `RETRY_AFTER_CAP_SECS`
        // means "come back much later", so we fail fast instead of burning the
        // pool time. Only 429 retries: a repeated 404/5xx is a real failure.
        if resp.status == 429 {
            // A server hint is honoured exactly; otherwise the exponential
            // backoff gets full jitter so retries from many workers do not
            // synchronise on the same instant.
            let jitter = resp
                .retry_after
                .as_deref()
                .and_then(parse_retry_after)
                .is_none();
            for delay in retry_delays(resp.retry_after.as_deref()) {
                let delay = if jitter {
                    full_jitter(delay, random_fraction())
                } else {
                    delay
                };
                thread::sleep(delay);
                resp = {
                    let _slot = acquire_slot(&host);
                    pace(&host);
                    let started = std::time::Instant::now();
                    let r = note_failure(&host, pool().request(&host, port, &req))?;
                    crate::metrics::note_request(&host, started.elapsed().as_micros() as u64);
                    crate::metrics::note_body_bytes(r.body.len());
                    note_status(&host, r.status);
                    r
                };
                if resp.status != 429 {
                    break;
                }
            }
        }
        if resp.status == 200 {
            crate::http_cache::put(
                &cache_key,
                resp.etag.as_deref(),
                resp.last_modified.as_deref(),
                &resp.body,
            );
            return Ok(resp.body);
        }
        if resp.status == 304 {
            crate::metrics::note_not_modified();
            return match crate::http_cache::body(&cache_key) {
                Some(body) => {
                    crate::metrics::note_body_hit();
                    crate::http_cache::refresh(&cache_key);
                    Ok(body)
                }
                None => Err("http 304 without a cached body".into()),
            };
        }
        if matches!(resp.status, 301 | 302 | 303 | 307 | 308) {
            let Some(loc) = resp.location else {
                return Err(format!("http {} without Location", resp.status));
            };
            let (h, p, target_path) = redirect_target(&host, port, &loc, "https")?;
            host = h;
            port = p;
            path = target_path;
            continue;
        }
        return Err(format!("http error: {}", resp.status));
    }
    Err("too many redirects".into())
}

/// Perform one HTTPS POST on the default port and return the response body.
pub fn https_post(
    host: &str,
    path: &str,
    content_type: &str,
    body: &str,
) -> Result<String, String> {
    https_request("POST", host, 443, path, content_type, body)
}

/// Perform one HTTPS request with an explicit method and port.
fn https_request(
    method: &str,
    host: &str,
    port: u16,
    path: &str,
    content_type: &str,
    body: &str,
) -> Result<String, String> {
    let key = crate::replay::post_key(method, "https", host, port, path, body);
    if let Some(result) = crate::replay::replay(&key) {
        return result;
    }
    let result = https_request_net(method, host, port, path, content_type, body);
    if let Ok(body) = &result {
        crate::replay::record(&key, body);
    }
    result
}

fn https_request_net(
    method: &str,
    host: &str,
    port: u16,
    path: &str,
    content_type: &str,
    body: &str,
) -> Result<String, String> {
    // Offline: no request leaves the process.
    if crate::offline::enabled() {
        return Err("offline: network disabled".to_string());
    }
    // The `Host` header carries the port when it is not the scheme default.
    let host_header = if port == 443 {
        host.to_string()
    } else {
        format!("{host}:{port}")
    };
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host_header}\r\nUser-Agent: {UA}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nAccept: */*\r\nConnection: keep-alive\r\n\r\n{body}",
        body.len()
    );
    let resp = {
        let _slot = acquire_slot(host);
        pace(host);
        let started = std::time::Instant::now();
        let r = note_failure(host, pool().request(host, port, &req))?;
        crate::metrics::note_request(host, started.elapsed().as_micros() as u64);
        crate::metrics::note_body_bytes(r.body.len());
        note_status(host, r.status);
        r
    };
    if (200..300).contains(&resp.status) {
        Ok(resp.body)
    } else {
        Err(format!("http error: {}", resp.status))
    }
}

/// Pushgateway replaces a whole job/instance group on PUT, which is what our
/// full-snapshot exposition wants (a stale series from an earlier push must not
/// linger). Everything else (VictoriaMetrics' `/api/v1/import/prometheus`) uses
/// POST.
fn push_method(path: &str) -> &'static str {
    if path.starts_with("/metrics/") {
        "PUT"
    } else {
        "POST"
    }
}

/// Split `host[:port]` into its parts, defaulting the port when absent.
pub(crate) fn split_host_port(authority: &str, default_port: u16) -> Result<(String, u16), String> {
    match authority.rsplit_once(':') {
        Some((host, port)) => match port.parse::<u16>() {
            Ok(port) => Ok((host.to_string(), port)),
            Err(_) => Err(format!("bad port in {authority:?}")),
        },
        None => Ok((authority.to_string(), default_port)),
    }
}

/// POST a body to an absolute URL. Plain HTTP is direct (LAN Pushgateway or
/// VictoriaMetrics); HTTPS uses the keep-alive pool on the default port.
pub fn post_url(url: &str, content_type: &str, body: &str) -> Result<String, String> {
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| format!("bad url: {url}"))?;
    let (authority, path) = match rest.split_once('/') {
        Some((h, p)) => (h, format!("/{p}")),
        None => (rest, "/".to_string()),
    };
    let method = push_method(&path);
    if scheme.eq_ignore_ascii_case("https") {
        let (host, port) = split_host_port(authority, 443)?;
        return https_request(method, &host, port, &path, content_type, body);
    }
    if !scheme.eq_ignore_ascii_case("http") {
        return Err(format!("bad url scheme: {scheme}"));
    }
    let (host, port) = split_host_port(authority, 80)?;
    // Replay answers a recorded plain-HTTP write; a miss is an explicit error.
    let key = crate::replay::post_key(method, "http", &host, port, &path, body);
    if let Some(result) = crate::replay::replay(&key) {
        return result;
    }
    let result = post_url_plain(method, &host, port, &path, content_type, body);
    if let Ok(body) = &result {
        crate::replay::record(&key, body);
    }
    result
}

fn post_url_plain(
    method: &str,
    host: &str,
    port: u16,
    path: &str,
    content_type: &str,
    body: &str,
) -> Result<String, String> {
    if crate::offline::enabled() {
        return Err("offline: network disabled".to_string());
    }
    let host_header = if port == 80 {
        host.to_string()
    } else {
        format!("{host}:{port}")
    };
    let _slot = acquire_slot(host);
    pace(host);
    let started = std::time::Instant::now();
    let mut sock = note_failure(host, tcp_connect(host, port))?;
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host_header}\r\nUser-Agent: {UA}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nAccept: */*\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    note_failure(
        host,
        sock.write_all(req.as_bytes())
            .map_err(|e| format!("write: {e}")),
    )?;
    let resp = note_failure(host, read_response(&mut sock))?;
    crate::metrics::note_request(host, started.elapsed().as_micros() as u64);
    crate::metrics::note_body_bytes(resp.body.len());
    note_status(host, resp.status);
    if (200..300).contains(&resp.status) {
        Ok(resp.body)
    } else {
        Err(format!("http error: {}", resp.status))
    }
}

/// GET an absolute URL (`http://` or `https://`). The explicit port is kept for
/// both schemes, so LAN registry mirrors on custom HTTPS ports work. Plain HTTP
/// is direct (no proxy, no keep-alive).
pub fn get_url(url: &str) -> Result<String, String> {
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| format!("bad url: {url}"))?;
    let (host, path) = match rest.split_once('/') {
        Some((h, p)) => (h, format!("/{p}")),
        None => (rest, "/".to_string()),
    };
    let default_port = if scheme.eq_ignore_ascii_case("http") {
        80
    } else {
        443
    };
    let (host, port) = split_host_port(host, default_port)?;
    if !scheme.eq_ignore_ascii_case("http") {
        return https_get_addr(&host, port, &path);
    }
    // Replay answers a recorded plain-HTTP fetch; a miss is an explicit error.
    let key = crate::replay::get_key("http", &host, port, &path);
    if let Some(result) = crate::replay::replay(&key) {
        return result;
    }
    let result = get_url_plain(host, port, path);
    if let Ok(body) = &result {
        crate::replay::record(&key, body);
    }
    result
}

fn get_url_plain(mut host: String, mut port: u16, path: String) -> Result<String, String> {
    let mut path = path;
    for _ in 0..5 {
        // Offline: plain HTTP has no revalidation path here, so serve a stored
        // body when present and fail loudly otherwise.
        if crate::offline::enabled() {
            let cache_key = format!("http://{host}:{port}{path}");
            return crate::http_cache::body(&cache_key)
                .ok_or_else(|| format!("offline: no cached response for {cache_key}"));
        }
        let _slot = acquire_slot(&host);
        pace(&host);
        let started = std::time::Instant::now();
        let mut sock = note_failure(&host, tcp_connect(&host, port))?;
        // HTTP/1.1 requires the port in Host when it is not the scheme default.
        let host_header = if port == 80 {
            host.clone()
        } else {
            format!("{host}:{port}")
        };
        let cache_key = format!("http://{host}:{port}{path}");
        let conditional = crate::http_cache::conditional_headers(&cache_key);
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {host_header}\r\nUser-Agent: {UA}\r\nAccept: */*\r\n{conditional}Connection: close\r\n\r\n"
        );
        note_failure(
            &host,
            sock.write_all(req.as_bytes())
                .map_err(|e| format!("write: {e}")),
        )?;
        let resp = note_failure(&host, read_response(&mut sock))?;
        crate::metrics::note_request(&host, started.elapsed().as_micros() as u64);
        crate::metrics::note_body_bytes(resp.body.len());
        note_status(&host, resp.status);
        if resp.status == 200 {
            crate::http_cache::put(
                &cache_key,
                resp.etag.as_deref(),
                resp.last_modified.as_deref(),
                &resp.body,
            );
            return Ok(resp.body);
        }
        if resp.status == 304 {
            crate::metrics::note_not_modified();
            return match crate::http_cache::body(&cache_key) {
                Some(body) => {
                    crate::metrics::note_body_hit();
                    crate::http_cache::refresh(&cache_key);
                    Ok(body)
                }
                None => Err("http 304 without a cached body".into()),
            };
        }
        if matches!(resp.status, 301 | 302 | 303 | 307 | 308) {
            let Some(loc) = resp.location else {
                return Err(format!("http {} without Location", resp.status));
            };
            let (h, new_port, p) = redirect_target(&host, port, &loc, "http")?;
            host = h;
            port = new_port;
            path = p;
            continue;
        }
        return Err(format!("http error: {}", resp.status));
    }
    Err("too many redirects".into())
}

fn read_response(stream: &mut impl Read) -> Result<Response, String> {
    let cap = max_body();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    let header_end = loop {
        let n = stream.read(&mut chunk).map_err(|e| format!("read: {e}"))?;
        if n == 0 {
            return Err("eof before headers".into());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find(&buf, b"\r\n\r\n") {
            if pos > 64 * 1024 {
                return Err("headers too large".into());
            }
            break pos;
        }
        if buf.len() > 64 * 1024 {
            return Err("headers too large".into());
        }
    };

    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let status = status_code(&head).ok_or_else(|| format!("bad status line: {head:?}"))?;
    let location = header_value(&head, "location");
    let retry_after = header_value(&head, "retry-after");
    let etag = header_value(&head, "etag");
    let last_modified = header_value(&head, "last-modified");
    let headers = head.to_lowercase();
    let mut body = buf[header_end + 4..].to_vec();

    // Statuses that never carry a body (1xx, 204 No Content, 304 Not Modified)
    // end at the header block, so a keep-alive reply is complete even without
    // `Content-Length` (VictoriaMetrics answers 204 on a successful import).
    // Stray body bytes mean the connection is out of sync, so it is not reused.
    let (body, reusable) = if matches!(status, 204 | 304) || (100..200).contains(&status) {
        let clean = body.is_empty();
        (Vec::new(), clean)
    } else if headers.contains("transfer-encoding: chunked") {
        // The decoder's bounded buffer can read into the next response. Drop
        // this connection rather than returning a potentially desynchronized
        // stream to the pool.
        let mut reader = Prefixed {
            prefix: &body,
            rest: stream,
        };
        (read_chunked(&mut reader, cap)?, false)
    } else if let Some(len) = content_length(&headers) {
        if len > cap {
            return Err(format!("body too large ({len} bytes)"));
        }
        let reusable = body.len() <= len;
        while body.len() < len {
            let remaining = len - body.len();
            let read_len = remaining.min(chunk.len());
            let n = stream
                .read(&mut chunk[..read_len])
                .map_err(|e| format!("read: {e}"))?;
            if n == 0 {
                return Err("eof in body".into());
            }
            body.extend_from_slice(&chunk[..n]);
        }
        body.truncate(len);
        (body, reusable)
    } else {
        // No framing: the server closes the connection to end the body, so the
        // connection is dead afterwards — report it as not reusable.
        loop {
            let n = stream.read(&mut chunk).map_err(|e| format!("read: {e}"))?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..n]);
            if body.len() > cap {
                return Err(format!("body too large (> {cap} bytes)"));
            }
        }
        (body, false)
    };

    Ok(Response {
        status,
        location,
        retry_after,
        etag,
        last_modified,
        body: String::from_utf8_lossy(&body).to_string(),
        reusable,
    })
}

/// Replay bytes already read past the header block before reading from the
/// underlying stream.
struct Prefixed<'a, R> {
    prefix: &'a [u8],
    rest: &'a mut R,
}

impl<R: Read> Read for Prefixed<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if !self.prefix.is_empty() && !buf.is_empty() {
            let n = self.prefix.len().min(buf.len());
            buf[..n].copy_from_slice(&self.prefix[..n]);
            self.prefix = &self.prefix[n..];
            return Ok(n);
        }
        self.rest.read(buf)
    }
}

fn content_length(headers: &str) -> Option<usize> {
    headers
        .lines()
        .find_map(|l| l.strip_prefix("content-length:"))
        .and_then(|v| v.trim().parse().ok())
}

/// Read one CRLF-terminated line (without the terminator) into `line`.
///
/// `cap` bounds the line so a hostile chunk-size or trailer line that never
/// ends cannot grow the buffer without limit.
fn read_line<R: BufRead>(reader: &mut R, line: &mut Vec<u8>, cap: usize) -> Result<(), String> {
    line.clear();
    loop {
        let (take, ended) = {
            let buf = reader.fill_buf().map_err(|e| format!("read: {e}"))?;
            if buf.is_empty() {
                return Err("eof in chunked body".into());
            }
            match buf.iter().position(|&b| b == b'\n') {
                Some(pos) => {
                    line.extend_from_slice(&buf[..pos]);
                    (pos + 1, true)
                }
                None => {
                    line.extend_from_slice(buf);
                    (buf.len(), false)
                }
            }
        };
        reader.consume(take);
        if line.len() > cap {
            return Err(format!("chunked line too large (> {cap} bytes)"));
        }
        if ended {
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            return Ok(());
        }
    }
}

/// Read a `Transfer-Encoding: chunked` body straight into one buffer.
///
/// The body is decoded as it arrives, so peak memory is the decoded body plus
/// the read buffer, not the raw framing plus a second copy. The cap is checked
/// against the decoded length before each chunk is read, so an oversized body
/// is rejected early instead of after it is fully buffered. Chunk-size
/// extensions (`1a;name=val`) are ignored; a trailer section is consumed.
fn read_chunked<R: Read>(stream: &mut R, cap: usize) -> Result<Vec<u8>, String> {
    let mut reader = BufReader::new(stream);
    let mut out: Vec<u8> = Vec::new();
    let mut line: Vec<u8> = Vec::new();
    loop {
        read_line(&mut reader, &mut line, 4 * 1024)?;
        let size_line = String::from_utf8_lossy(&line);
        let size_token = size_line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_token, 16)
            .map_err(|_| format!("invalid chunk size: {size_token:?}"))?;
        if size > cap || out.len().saturating_add(size) > cap {
            return Err(format!("body too large (> {cap} bytes)"));
        }
        if size == 0 {
            // Trailer section: zero or more header lines, then a blank line.
            loop {
                read_line(&mut reader, &mut line, 4 * 1024)?;
                if line.is_empty() {
                    return Ok(out);
                }
            }
        }
        let start = out.len();
        out.resize(start + size, 0);
        reader
            .read_exact(&mut out[start..])
            .map_err(|e| format!("read: {e}"))?;
        let mut crlf = [0u8; 2];
        reader
            .read_exact(&mut crlf)
            .map_err(|e| format!("read: {e}"))?;
        if crlf != *b"\r\n" {
            return Err("malformed chunk terminator".into());
        }
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn retry_after_header_is_parsed() {
        assert_eq!(parse_retry_after("3"), Some(3));
        assert_eq!(parse_retry_after(" 12 "), Some(12));
        assert_eq!(parse_retry_after("0"), Some(0));
        // The HTTP-date form and junk fall back to the default backoff.
        assert_eq!(parse_retry_after("Wed, 21 Oct 2026 07:28:00 GMT"), None);
        assert_eq!(parse_retry_after("soon"), None);
        assert_eq!(parse_retry_after(""), None);
    }

    #[test]
    fn retry_delays_back_off_and_honour_retry_after() {
        // No hint: the waits double from 2 s.
        assert_eq!(
            retry_delays(None),
            vec![Duration::from_secs(2), Duration::from_secs(4)]
        );
        // An unparseable hint behaves like no hint.
        assert_eq!(retry_delays(Some("later")), retry_delays(None));
        // A usable hint replaces the doubling.
        assert_eq!(
            retry_delays(Some("7")),
            vec![Duration::from_secs(7), Duration::from_secs(7)]
        );
        // Above the cap we do not retry at all instead of stalling the pool.
        assert!(retry_delays(Some("3600")).is_empty());
        assert!(retry_delays(Some("31")).is_empty());
        assert!(!retry_delays(Some("30")).is_empty());
        assert_eq!(retry_delays(Some("30")).len(), RETRY_ATTEMPTS);
    }

    #[test]
    fn full_jitter_stays_within_the_base() {
        let base = Duration::from_secs(4);
        assert_eq!(full_jitter(base, 0.0), Duration::ZERO);
        assert_eq!(full_jitter(base, 1.0), base);
        assert_eq!(full_jitter(base, 0.5), Duration::from_secs(2));
        assert_eq!(full_jitter(base, 2.0), base);
    }

    #[test]
    fn random_fraction_is_in_unit_interval() {
        for _ in 0..200 {
            let fraction = random_fraction();
            assert!(
                (0.0..1.0).contains(&fraction),
                "fraction {fraction} out of range"
            );
        }
    }

    #[test]
    fn token_bucket_allows_a_burst_then_paces() {
        let now = std::time::Instant::now();
        let gap = Duration::from_millis(20);
        let mut tokens = HOST_BUCKET_BURST;
        let mut last = now;
        for _ in 0..HOST_BUCKET_BURST as usize {
            let (t, l, wait) = bucket_step(tokens, last, now, gap);
            assert!(wait.is_zero(), "a burst request should not wait");
            tokens = t;
            last = l;
        }
        assert!(tokens < 1.0);
        // The following requests are spaced by one gap each.
        let (t, l, wait) = bucket_step(tokens, last, now, gap);
        assert!(wait.is_zero());
        tokens = t;
        last = l;
        let (_t, _l, wait) = bucket_step(tokens, last, now, gap);
        assert_eq!(wait, gap, "after the burst the next request waits one gap");
    }

    #[test]
    fn token_bucket_refills_over_time_and_caps() {
        let now = std::time::Instant::now();
        let gap = Duration::from_millis(20);
        // One full gap refills exactly one token.
        let (tokens, _last, wait) = bucket_step(0.0, now, now + gap, gap);
        assert!(wait.is_zero());
        assert!(tokens < 1.0);
        // A long idle refills only up to the burst cap.
        let (tokens, _last, _wait) = bucket_step(0.0, now, now + gap * 100, gap);
        assert!(tokens <= HOST_BUCKET_BURST - 1.0 + f64::EPSILON);
        assert!(tokens > HOST_BUCKET_BURST - 2.0);
    }

    #[test]
    fn read_response_captures_retry_after() {
        let mut r = Cursor::new(
            b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 5\r\nContent-Length: 0\r\n\r\n"
                .to_vec(),
        );
        let resp = read_response(&mut r).unwrap();
        assert_eq!(resp.status, 429);
        assert_eq!(resp.retry_after.as_deref(), Some("5"));
    }

    #[test]
    fn find_positions() {
        assert_eq!(find(b"abc\r\n\r\nxyz", b"\r\n\r\n"), Some(3));
        assert_eq!(find(b"abc", b"zzz"), None);
    }

    #[test]
    fn content_length_parsed() {
        assert_eq!(content_length("content-length: 42\r\nx: y"), Some(42));
        assert_eq!(content_length("x: y"), None);
    }

    #[test]
    fn body_limit_env_is_clamped() {
        assert_eq!(parse_max_body(None), DEFAULT_MAX_BODY);
        assert_eq!(parse_max_body(Some("nope")), DEFAULT_MAX_BODY);
        assert_eq!(parse_max_body(Some("0")), 1024 * 1024);
        assert_eq!(parse_max_body(Some(" 8388608 ")), 8 * 1024 * 1024);
        assert_eq!(parse_max_body(Some("999999999999")), MAX_BODY_CEILING);
    }

    #[test]
    fn dechunk_handles_frames() {
        let body = b"4\r\nWiki\r\n5\r\npedia\r\n0\r\n\r\n";
        assert_eq!(dechunk_all(body).unwrap(), b"Wikipedia".to_vec());
        // A truncated stream is an error, not a silent partial body.
        assert!(dechunk_all(b"4\r\nWi").is_err());
    }

    #[test]
    fn read_response_does_not_reuse_chunked_connection() {
        let wire = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\none\r\n0\r\n\r\nHTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\ntwo\r\n0\r\n\r\n";
        let mut stream = Cursor::new(wire.to_vec());

        let response = read_response(&mut stream).unwrap();
        assert_eq!(response.body, "one");
        assert!(!response.reusable);
    }

    #[test]
    fn read_response_content_length_is_reusable() {
        let mut r = Cursor::new(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello".to_vec());
        let resp = read_response(&mut r).unwrap();
        assert_eq!(resp.status, 200);
        assert_eq!(resp.body, "hello");
        assert!(resp.reusable);
    }

    #[test]
    fn read_response_drops_content_length_connection_with_buffered_next_reply() {
        let wire = b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\noneHTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\ntwo";
        let mut stream = Cursor::new(wire.to_vec());

        let response = read_response(&mut stream).unwrap();
        assert_eq!(response.body, "one");
        assert!(!response.reusable);
    }

    #[test]
    fn read_response_chunked_connection_is_not_reusable() {
        let mut r = Cursor::new(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nWiki\r\n5\r\npedia\r\n0\r\n\r\n"
                .to_vec(),
        );
        let resp = read_response(&mut r).unwrap();
        assert_eq!(resp.body, "Wikipedia");
        assert!(!resp.reusable);
    }

    #[test]
    fn read_response_unframed_is_not_reusable() {
        let mut r = Cursor::new(b"HTTP/1.1 200 OK\r\n\r\nraw-body".to_vec());
        let resp = read_response(&mut r).unwrap();
        assert_eq!(resp.body, "raw-body");
        assert!(!resp.reusable);
    }

    /// Yields the header bytes, then reports a timeout instead of EOF — the
    /// shape of a keep-alive reply whose body never arrives.
    struct StalledSocket {
        head: Vec<u8>,
        pos: usize,
    }

    impl Read for StalledSocket {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.pos < self.head.len() {
                let n = (self.head.len() - self.pos).min(buf.len());
                buf[..n].copy_from_slice(&self.head[self.pos..self.pos + n]);
                self.pos += n;
                Ok(n)
            } else {
                Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "simulated read timeout",
                ))
            }
        }
    }

    #[test]
    fn read_response_bodyless_204_is_complete_without_eof() {
        // A 204 with no Content-Length must not wait for the socket to close.
        let mut r = StalledSocket {
            head: b"HTTP/1.1 204 No Content\r\nConnection: keep-alive\r\n\r\n".to_vec(),
            pos: 0,
        };
        let resp = read_response(&mut r).unwrap();
        assert_eq!(resp.status, 204);
        assert!(resp.body.is_empty());
        assert!(resp.reusable);
    }

    #[test]
    fn read_response_bodyless_304_is_complete_without_eof() {
        let mut r = StalledSocket {
            head: b"HTTP/1.1 304 Not Modified\r\nContent-Length: 99\r\n\r\n".to_vec(),
            pos: 0,
        };
        let resp = read_response(&mut r).unwrap();
        assert_eq!(resp.status, 304);
        assert!(resp.body.is_empty());
        assert!(resp.reusable);
    }

    #[test]
    fn push_method_targets_pushgateway_with_put() {
        assert_eq!(push_method("/metrics/job/deps-watch/instance/host"), "PUT");
        assert_eq!(push_method("/api/v1/import/prometheus"), "POST");
    }

    #[test]
    fn split_host_port_keeps_explicit_port() {
        assert_eq!(
            split_host_port("host:8428", 80).unwrap(),
            ("host".to_string(), 8428)
        );
        assert_eq!(
            split_host_port("host", 443).unwrap(),
            ("host".to_string(), 443)
        );
        assert!(split_host_port("host:notaport", 80).is_err());
    }

    #[test]
    fn read_response_error_status_is_reported_not_failed() {
        let mut r = Cursor::new(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec());
        let resp = read_response(&mut r).unwrap();
        assert_eq!(resp.status, 404);
    }

    #[test]
    fn read_response_captures_location() {
        let mut r = Cursor::new(
            b"HTTP/1.1 301 Moved Permanently\r\nLocation: /next\r\nContent-Length: 0\r\n\r\n"
                .to_vec(),
        );
        let resp = read_response(&mut r).unwrap();
        assert_eq!(resp.status, 301);
        assert_eq!(resp.location.as_deref(), Some("/next"));
    }

    #[test]
    fn body_over_limit_is_rejected() {
        let mut r = Cursor::new(b"HTTP/1.1 200 OK\r\nContent-Length: 999999999\r\n\r\n".to_vec());
        assert!(read_response(&mut r).is_err());
    }

    #[test]
    fn redirect_target_resolution() {
        assert_eq!(
            redirect_target("a.example", 443, "/next", "https").unwrap(),
            ("a.example".to_string(), 443, "/next".to_string())
        );
        assert_eq!(
            redirect_target("a.example", 443, "https://b.example/x?y=1", "https").unwrap(),
            ("b.example".to_string(), 443, "/x?y=1".to_string())
        );
        assert!(redirect_target("a.example", 443, "http://b.example/x", "https").is_err());
        assert!(redirect_target("a.example", 443, "next", "https").is_err());
    }

    #[test]
    fn redirect_target_keeps_explicit_port() {
        assert_eq!(
            redirect_target("a.example", 8443, "https://b.example:8444/x", "https").unwrap(),
            ("b.example".to_string(), 8444, "/x".to_string())
        );
        assert_eq!(
            redirect_target("a.example", 8443, "/next", "https").unwrap(),
            ("a.example".to_string(), 8443, "/next".to_string())
        );
        assert_eq!(
            redirect_target("a.example", 80, "http://b.example/x", "http").unwrap(),
            ("b.example".to_string(), 80, "/x".to_string())
        );
        assert!(redirect_target("a.example", 80, "http://b.example:bad/x", "http").is_err());
    }

    #[test]
    fn status_and_headers_parsed() {
        assert_eq!(status_code("HTTP/1.1 200 OK"), Some(200));
        assert_eq!(status_code("HTTP/1.0 404 Not Found"), Some(404));
        assert_eq!(status_code("garbage"), None);
        let head = "HTTP/1.1 301 Moved\r\nLocation: https://x/y\r\nContent-Length: 0";
        assert_eq!(
            header_value(head, "location").as_deref(),
            Some("https://x/y")
        );
        assert_eq!(header_value(head, "missing"), None);
    }

    #[test]
    fn transport_errors_are_classified() {
        assert!(is_transport_error("connect proxy:1: connection refused"));
        assert!(is_transport_error("dns example.com: no address"));
        assert!(is_transport_error("no address for example.com"));
        assert!(is_transport_error("proxy: eof before response"));
        assert!(is_transport_error("read: timed out"));
        assert!(is_transport_error("tls: invalid peer certificate"));
        assert!(is_transport_error("socks5: bad  reply"));
        // The server answered: not a transport failure.
        assert!(!is_transport_error("http error: HTTP/1.1 404 Not Found"));
        assert!(!is_transport_error(
            "http error: HTTP/1.1 503 Service Unavailable"
        ));
        assert!(!is_transport_error("npm: no latest"));
        assert!(!is_transport_error("body too large (10595791 bytes)"));
    }

    #[test]
    fn thread_timeout_overrides_global() {
        // Global default is 20s; a thread override wins for this thread only.
        set_thread_timeout(Some(7));
        assert_eq!(timeout(), Duration::from_secs(7));
        set_thread_timeout(None);
        assert_eq!(timeout(), Duration::from_secs(20));
        let child = std::thread::spawn(timeout);
        assert_eq!(child.join().unwrap(), Duration::from_secs(20));
    }

    #[test]
    fn proxy_urls_parsed() {
        assert!(matches!(
            parse_proxy("socks5://127.0.0.1:1080").unwrap(),
            Proxy::Socks5 { .. }
        ));
        assert!(matches!(
            parse_proxy("socks4a://proxy:1080").unwrap(),
            Proxy::Socks4 { .. }
        ));
        assert!(matches!(
            parse_proxy("http://proxy:3128").unwrap(),
            Proxy::Http { .. }
        ));
        assert!(matches!(
            parse_proxy("https://proxy:3128").unwrap(),
            Proxy::Https { .. }
        ));
        assert!(parse_proxy("ftp://proxy:21").is_err());
        assert!(parse_proxy("nonsense").is_err());
        assert!(parse_proxy("http://proxy").is_err());
    }

    #[test]
    fn proxy_auth_parsed() {
        match parse_proxy("socks5://user:pass@h:1080").unwrap() {
            Proxy::Socks5 { auth, .. } => {
                assert_eq!(auth, Some(("user".to_string(), "pass".to_string())))
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn base64_roundtrip() {
        assert_eq!(base64("user:pass"), "dXNlcjpwYXNz");
        assert_eq!(b64_decode("dXNlcjpwYXNz").unwrap(), b"user:pass");
    }

    #[test]
    fn pem_parses_certificates() {
        let pem = "-----BEGIN CERTIFICATE-----\nMAMCAQE=\n-----END CERTIFICATE-----\n";
        let ders = pem_to_der(pem).unwrap();
        assert_eq!(ders.len(), 1);
        assert_eq!(ders[0], vec![0x30, 0x03, 0x02, 0x01, 0x01]);
        assert!(pem_to_der("not a pem").is_err());
    }

    #[test]
    fn pacing_planner_respects_gap() {
        let now = std::time::Instant::now();
        let gap = Duration::from_millis(50);
        let (next, wait) = plan_slot(None, now, gap);
        assert!(wait.is_zero());
        assert_eq!(next, now + gap);
        let (next2, wait2) = plan_slot(Some(next), now, gap);
        assert_eq!(wait2, Duration::from_millis(50));
        assert_eq!(next2, next + gap);
    }

    #[test]
    fn adaptive_penalty_tracks_rate_limits() {
        // A first rate limit starts at twice the base gap, then doubles.
        assert_eq!(next_extra_ms(0, 20, 429), 40);
        assert_eq!(next_extra_ms(40, 20, 429), 80);
        assert_eq!(next_extra_ms(80, 20, 503), 160);
        // A success halves the penalty, all the way back to zero.
        assert_eq!(next_extra_ms(160, 20, 200), 80);
        assert_eq!(next_extra_ms(3, 20, 200), 1);
        assert_eq!(next_extra_ms(1, 20, 200), 0);
        // Other statuses leave it alone, and rate limits cannot exceed the cap.
        assert_eq!(next_extra_ms(160, 20, 404), 160);
        assert_eq!(
            next_extra_ms(ADAPTIVE_EXTRA_CAP_MS, 20, 429),
            ADAPTIVE_EXTRA_CAP_MS
        );
        // A zero base still yields a small penalty; `note_status` is what skips
        // learning entirely when pacing is disabled.
        assert_eq!(next_extra_ms(0, 0, 429), 2);
    }

    #[test]
    fn dechunk_rejects_an_oversized_size_without_panicking() {
        // `ffffffffffffffff` is usize::MAX; it must be rejected, not overflow a slice.
        assert!(dechunk_all(b"ffffffffffffffff\r\n").is_err());
    }

    #[test]
    fn dechunk_ignores_chunk_extensions() {
        assert_eq!(
            dechunk_all(b"4;name=val\r\nWiki\r\n0\r\n\r\n").unwrap(),
            b"Wiki".to_vec()
        );
    }

    #[test]
    fn dechunk_requires_the_terminator() {
        // Without the final blank line the stream is incomplete, which a
        // streaming decoder reports as an error at EOF.
        assert!(dechunk_all(b"0\r\n").is_err());
        assert_eq!(dechunk_all(b"0\r\n\r\n").unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn dechunk_accepts_a_trailer_section() {
        assert_eq!(
            dechunk_all(b"0\r\nX-Trailer: 1\r\n\r\n").unwrap(),
            Vec::<u8>::new()
        );
    }

    #[test]
    fn dechunk_stops_before_an_oversized_body_is_read() {
        // The first chunk fits an 8-byte cap; the second would overflow it, so
        // the reader errors without ever reading the second chunk's data.
        let wire = b"4\r\nWiki\r\n5\r\npedia\r\n0\r\n\r\n";
        assert!(read_chunked(&mut Cursor::new(wire.to_vec()), 8).is_err());
    }

    fn dechunk_all(bytes: &[u8]) -> Result<Vec<u8>, String> {
        read_chunked(&mut Cursor::new(bytes.to_vec()), DEFAULT_MAX_BODY)
    }

    // Routing tests mutate process-wide statics, so they take this lock.
    static ROUTE_LOCK: Mutex<()> = Mutex::new(());

    fn dead_proxy() -> Proxy {
        Proxy::Http {
            host: "127.0.0.1".to_string(),
            port: 1,
            auth: None,
        }
    }

    fn reset_http_globals() {
        set_proxy(None);
        set_bypass(Bypass::default());
        set_proxy_all(false);
        set_dns(crate::dns::DnsConfig::default());
        RESOLVE.lock().unwrap().clear();
    }

    #[test]
    fn bypass_matches_hosts_and_subdomains() {
        let bypass = Bypass::parse("example.com,.dot.test,*.star.test").unwrap();
        assert!(bypass.matches("example.com", 443));
        assert!(bypass.matches("api.example.com", 443));
        assert!(bypass.matches("EXAMPLE.COM", 443));
        assert!(bypass.matches("example.com.", 443));
        assert!(!bypass.matches("notexample.com", 443));
        assert!(!bypass.matches("example.com.evil", 443));
        assert!(bypass.matches("dot.test", 443));
        assert!(bypass.matches("a.dot.test", 443));
        assert!(bypass.matches("star.test", 443));
        assert!(bypass.matches("a.b.star.test", 443));
    }

    #[test]
    fn bypass_matches_ports_and_cidrs() {
        let bypass = Bypass::parse("registry.local:8443,10.0.0.0/8,fd00::/8,[::1]").unwrap();
        assert!(bypass.matches("registry.local", 8443));
        assert!(bypass.matches("sub.registry.local", 8443));
        assert!(!bypass.matches("registry.local", 443));
        assert!(bypass.matches("10.1.2.3", 80));
        assert!(!bypass.matches("11.1.2.3", 80));
        assert!(bypass.matches("fd00::1", 80));
        assert!(bypass.matches("::1", 80));
        assert!(!bypass.matches("crates.io", 443));
    }

    #[test]
    fn bypass_any_and_garbage() {
        let any = Bypass::parse("*").unwrap();
        assert!(any.matches("crates.io", 443));
        assert!(any.matches("anything", 1));
        assert_eq!(any.signature(), "*");

        // Empty tokens are ignored; malformed ones are rejected.
        let empty = Bypass::parse(" ,\t ").unwrap();
        assert!(!empty.matches("crates.io", 443));
        assert!(Bypass::parse("host:notaport").is_err());
        assert!(Bypass::parse("10.0.0.0/99").is_err());
    }

    #[test]
    fn bypass_signature_is_order_independent() {
        let a = Bypass::parse("a.com,b.com,10.0.0.0/8").unwrap();
        let b = Bypass::parse("10.0.0.0/8, b.com ,a.com").unwrap();
        assert_eq!(a.signature(), b.signature());
        assert_ne!(a.signature(), Bypass::default().signature());
    }

    #[test]
    fn local_hosts_are_detected() {
        for host in [
            "localhost",
            "nexus",
            "goproxy",
            "registry.local",
            "svc.internal",
            "box.lan",
            "host.corp",
            "127.0.0.1",
            "10.0.0.5",
            "192.168.1.10",
            "169.254.1.1",
            "::1",
            "fd00::1",
            "fe80::1",
        ] {
            assert!(is_local_host(host), "{host} should be local");
        }
        for host in ["crates.io", "api.github.com", "8.8.8.8", "proxy.golang.org"] {
            assert!(!is_local_host(host), "{host} should be public");
        }
    }

    #[test]
    fn routing_respects_bypass_lane_and_proxy_all() {
        let _guard = ROUTE_LOCK.lock().unwrap();
        reset_http_globals();
        set_proxy(Some(dead_proxy()));

        // Public hosts take the proxy; the automatic LAN rule keeps local ones direct.
        assert!(proxy_for("crates.io", 443).is_some());
        assert!(proxy_for("127.0.0.1", 9091).is_none());
        assert!(proxy_for("nexus", 8081).is_none());
        assert!(proxy_for("registry.corp", 443).is_none());

        // Explicit rules are honoured.
        set_bypass(Bypass::parse("*.example.com").unwrap());
        assert!(proxy_for("api.example.com", 443).is_none());
        assert!(proxy_for("crates.io", 443).is_some());

        // --proxy-all disables the automatic rule but not explicit rules.
        set_proxy_all(true);
        assert!(proxy_for("nexus", 8081).is_some());
        assert!(proxy_for("api.example.com", 443).is_none());

        // `*` sends everything direct.
        set_bypass(Bypass::parse("*").unwrap());
        assert!(proxy_for("crates.io", 443).is_none());

        reset_http_globals();
    }

    #[test]
    fn proxy_signature_tracks_bypass_and_lane() {
        let _guard = ROUTE_LOCK.lock().unwrap();
        reset_http_globals();
        let base = proxy_signature();
        set_bypass(Bypass::parse("nexus.corp").unwrap());
        let bypassed = proxy_signature();
        assert_ne!(base, bypassed);
        set_proxy_all(true);
        assert_ne!(bypassed, proxy_signature());
        reset_http_globals();
    }

    #[test]
    fn parse_resolve_accepts_hosts_ports_and_ips() {
        assert_eq!(
            parse_resolve("nexus.corp:443:10.0.0.5").unwrap(),
            ("nexus.corp".to_string(), 443, "10.0.0.5".parse().unwrap())
        );
        let (host, port, ip) = parse_resolve("[fd00::1]:8443:10.0.0.5").unwrap();
        assert_eq!(host, "fd00::1");
        assert_eq!(port, 8443);
        assert_eq!(ip, "10.0.0.5".parse::<IpAddr>().unwrap());

        let (_, port, ip) = parse_resolve("nexus.corp:8443:[fd00::5]").unwrap();
        assert_eq!(port, 8443);
        assert_eq!(ip, "fd00::5".parse::<IpAddr>().unwrap());
        let (_, _, ip) = parse_resolve("nexus.corp:443:fd00::5").unwrap();
        assert_eq!(ip, "fd00::5".parse::<IpAddr>().unwrap());

        assert!(parse_resolve("nexus.corp:443").is_err());
        assert!(parse_resolve("nexus.corp:notaport:10.0.0.5").is_err());
        assert!(parse_resolve("nexus.corp:443:not-an-ip").is_err());
        assert!(parse_resolve(":443:10.0.0.5").is_err());
    }

    #[test]
    fn resolve_override_applies_to_names_and_skips_ip_literals() {
        let _guard = ROUTE_LOCK.lock().unwrap();
        reset_http_globals();
        add_resolve("nexus.corp", 443, "10.0.0.5".parse().unwrap());

        let addrs = resolve_target("nexus.corp", 443).unwrap();
        assert_eq!(
            addrs,
            vec![SocketAddr::new("10.0.0.5".parse().unwrap(), 443)]
        );
        // Lookup is case-insensitive and port-specific.
        assert_eq!(
            resolve_override("NEXUS.CORP", 443),
            Some("10.0.0.5".parse::<IpAddr>().unwrap())
        );
        assert_eq!(resolve_override("nexus.corp", 8443), None);

        // An IP literal is used as-is, ignoring any override keyed by it.
        add_resolve("10.0.0.5", 443, "10.9.9.9".parse().unwrap());
        let addrs = resolve_target("10.0.0.5", 443).unwrap();
        assert_eq!(
            addrs,
            vec![SocketAddr::new("10.0.0.5".parse().unwrap(), 443)]
        );
        reset_http_globals();
    }

    #[test]
    fn proxy_signature_tracks_resolve() {
        let _guard = ROUTE_LOCK.lock().unwrap();
        reset_http_globals();
        let base = proxy_signature();
        add_resolve("nexus.corp", 443, "10.0.0.5".parse().unwrap());
        assert_ne!(base, proxy_signature());
        reset_http_globals();
    }

    #[test]
    fn static_resolve_wins_over_custom_dns() {
        let _guard = ROUTE_LOCK.lock().unwrap();
        reset_http_globals();
        let ip: IpAddr = "10.5.5.5".parse().unwrap();
        add_resolve("db.internal", 5432, ip);
        // The custom server is unreachable; the override must short-circuit it.
        set_dns(crate::dns::DnsConfig {
            servers: vec![crate::dns::DnsServer {
                addr: "127.0.0.1:1".parse().unwrap(),
                tls: false,
            }],
            search: Vec::new(),
        });
        let addrs = resolve_target("db.internal", 5432).unwrap();
        assert_eq!(addrs, vec![SocketAddr::new(ip, 5432)]);
        reset_http_globals();
    }

    #[test]
    fn hosts_file_wins_over_custom_dns() {
        // The hosts override is process-wide, so serialise with the hosts
        // module's own tests as well as the other routing tests.
        let _route = ROUTE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _hosts = crate::hosts::TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        reset_http_globals();
        let dir = std::env::current_dir()
            .unwrap()
            .join(".deps-watch-test-tmp");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!(
            "http-hosts-{}-{}.txt",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::write(&path, "10.9.8.7 goproxy.corp\n").expect("write hosts file");
        crate::hosts::set_file(Some(path.clone()));
        // The custom server is unreachable; the hosts entry must win first.
        set_dns(crate::dns::DnsConfig {
            servers: vec![crate::dns::DnsServer {
                addr: "127.0.0.1:1".parse().unwrap(),
                tls: false,
            }],
            search: Vec::new(),
        });
        let addrs = resolve_target("goproxy.corp", 443).unwrap();
        assert_eq!(
            addrs,
            vec![SocketAddr::new("10.9.8.7".parse().unwrap(), 443)]
        );
        let _ = std::fs::remove_file(&path);
        crate::hosts::set_file(None);
        reset_http_globals();
    }

    #[test]
    fn custom_dns_transport_failure_falls_back_to_system() {
        let _guard = ROUTE_LOCK.lock().unwrap();
        reset_http_globals();
        set_thread_timeout(Some(1));
        set_dns(crate::dns::DnsConfig {
            servers: vec![crate::dns::DnsServer {
                addr: "127.0.0.1:1".parse().unwrap(),
                tls: false,
            }],
            search: Vec::new(),
        });
        let addrs = resolve_target("localhost", 80).unwrap();
        assert!(!addrs.is_empty());
        set_thread_timeout(None);
        reset_http_globals();
    }

    #[test]
    fn proxy_signature_tracks_dns() {
        let _guard = ROUTE_LOCK.lock().unwrap();
        reset_http_globals();
        let base = proxy_signature();
        set_dns(crate::dns::DnsConfig {
            servers: vec![crate::dns::DnsServer {
                addr: "10.0.0.53:53".parse().unwrap(),
                tls: false,
            }],
            search: vec!["corp.local".to_string()],
        });
        assert_ne!(base, proxy_signature());
        reset_http_globals();
    }

    fn gate_limit(host: &str) -> Option<usize> {
        HOST_GATES.lock().unwrap().get(host).map(|g| g.limit)
    }

    #[test]
    fn throttle_halves_the_gate_and_successes_grow_it_back() {
        let host = "gate-aimd.invalid";
        drop(acquire_slot(host));
        let start = gate_limit(host).expect("acquire creates the gate");
        assert_eq!(start, HOST_CONCURRENCY_START);

        note_gate(host, 429);
        assert_eq!(gate_limit(host), Some(start / 2));

        for _ in 0..HOST_CONCURRENCY_GROW_AFTER {
            note_gate(host, 200);
        }
        assert_eq!(gate_limit(host), Some(start / 2 + 1));
    }

    #[test]
    fn transport_failure_halves_the_gate_to_one_and_recovers() {
        let host = "gate-failure.invalid";
        drop(acquire_slot(host));
        let start = gate_limit(host).expect("acquire creates the gate");
        assert_eq!(start, HOST_CONCURRENCY_START);

        let err: Result<(), String> = note_failure(host, Err("timeout".into()));
        assert!(err.is_err(), "note_failure must pass the error through");
        assert_eq!(gate_limit(host), Some(start / 2));

        // Repeated failures bottom out at one, never zero.
        let _ = note_failure::<()>(host, Err("timeout".into()));
        let _ = note_failure::<()>(host, Err("timeout".into()));
        assert_eq!(gate_limit(host), Some(1));

        // Recovery still works after a failure.
        for _ in 0..HOST_CONCURRENCY_GROW_AFTER {
            note_gate(host, 200);
        }
        assert_eq!(gate_limit(host), Some(2));
    }

    #[test]
    fn a_full_gate_holds_the_next_caller_until_a_slot_frees() {
        let host = "gate-block.invalid";
        let first = acquire_slot(host);
        while gate_limit(host).unwrap() > 1 {
            note_gate(host, 429);
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::scope(|s| {
            s.spawn(|| {
                let _slot = acquire_slot(host);
                tx.send(()).unwrap();
            });
            assert!(
                rx.recv_timeout(Duration::from_millis(100)).is_err(),
                "a full gate must not hand out another slot"
            );
            drop(first);
            rx.recv_timeout(Duration::from_secs(5))
                .expect("the waiter should get the freed slot");
        });
    }

    #[test]
    fn growth_is_capped() {
        let host = "gate-cap.invalid";
        drop(acquire_slot(host));
        for _ in 0..(HOST_CONCURRENCY_MAX as u32 * HOST_CONCURRENCY_GROW_AFTER) {
            note_gate(host, 200);
        }
        assert_eq!(gate_limit(host), Some(HOST_CONCURRENCY_MAX));
    }
}
