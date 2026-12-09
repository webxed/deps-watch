//! Minimal DNS client: UDP with a TCP fallback, A/AAAA lookups, CNAME
//! following, a search list for short names and a small TTL cache. No new
//! dependencies — the wire format is handled by hand.
//!
//! Used only for the **direct** path. When an egress proxy is in play the
//! target name is resolved by the proxy (SOCKS5 domain / CONNECT), and the
//! proxy endpoint itself uses the system resolver.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const QTYPE_A: u16 = 1;
const QTYPE_AAAA: u16 = 28;
const QCLASS_IN: u16 = 1;
const RCODE_NXDOMAIN: u8 = 3;

/// A single configured DNS server and how to reach it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DnsServer {
    /// `IP:port` to send the query to.
    pub addr: SocketAddr,
    /// Query this server over DNS-over-TLS (port 853) instead of UDP/53.
    pub tls: bool,
}

/// Custom resolver configuration (`--dns-server` / `--dns-search`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DnsConfig {
    /// DNS servers tried in order; empty disables the resolver. Each server
    /// carries its own transport, so a plain and a TLS server may be mixed.
    pub servers: Vec<DnsServer>,
    /// Search domains appended to short names, in order.
    pub search: Vec<String>,
}

impl DnsConfig {
    /// A custom resolver is only in effect when at least one server is set.
    pub fn is_active(&self) -> bool {
        !self.servers.is_empty()
    }

    /// Canonical form used to key the incremental state.
    pub fn signature(&self) -> String {
        let servers: Vec<String> = self
            .servers
            .iter()
            .map(|s| {
                if s.tls {
                    format!("tls://{}", s.addr)
                } else {
                    s.addr.to_string()
                }
            })
            .collect();
        format!("{}|search:{}", servers.join(","), self.search.join(","))
    }
}

/// Why a custom lookup failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DnsError {
    /// The server answered NXDOMAIN: the name does not exist there. This is
    /// terminal — we do not fall back to the system resolver.
    NotFound,
    /// No server could be reached or none produced a usable answer. The caller
    /// may fall back to the system resolver.
    Transport(String),
}

impl std::fmt::Display for DnsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DnsError::NotFound => write!(f, "name not found"),
            DnsError::Transport(e) => write!(f, "{e}"),
        }
    }
}

#[derive(Debug)]
enum QueryError {
    NotFound,
    Nodata,
    Transport(String),
}

#[derive(Debug)]
struct Response {
    rcode: u8,
    truncated: bool,
    addrs: Vec<(IpAddr, u32)>,
    /// Smallest TTL seen along the followed CNAME chain, if any.
    cname_ttl: Option<u32>,
}

impl Response {
    /// The smallest TTL among the followed answers and the CNAME links,
    /// defaulting to 60 when nothing carries one and never below 1.
    fn min_ttl(&self) -> u32 {
        self.addrs
            .iter()
            .map(|(_, ttl)| *ttl)
            .chain(self.cname_ttl)
            .min()
            .unwrap_or(60)
            .max(1)
    }
}

struct CacheEntry {
    addrs: Vec<IpAddr>,
    expires: Instant,
}

static CACHE: LazyLock<Mutex<HashMap<String, CacheEntry>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
const CACHE_CAP: usize = 1024;

static QUERY_ID: LazyLock<AtomicU16> = LazyLock::new(|| {
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u16)
        .unwrap_or(0);
    AtomicU16::new(seed | 1)
});

fn next_id() -> u16 {
    QUERY_ID.fetch_add(1, Ordering::Relaxed)
}

/// Parse `IP[:port]` (`[IPv6][:port]`) into a server address, port 53 default.
pub fn parse_dns_server(spec: &str) -> Result<SocketAddr, String> {
    parse_dns_entry_with(spec, false).map(|(addr, _)| addr)
}

/// Parse a DNS server spec and report whether it requested DNS-over-TLS
/// (a `tls://` prefix).
pub fn parse_dns_entry(spec: &str) -> Result<(SocketAddr, bool), String> {
    parse_dns_entry_with(spec, false)
}

/// Parse a DNS server spec. `tls_default` applies when the spec itself carries
/// no `tls://` prefix; a TLS server defaults to port 853, a plain one to 53.
pub fn parse_dns_entry_with(spec: &str, tls_default: bool) -> Result<(SocketAddr, bool), String> {
    let spec = spec.trim();
    if spec.is_empty() {
        return Err("empty DNS server".to_string());
    }
    let (spec, tls) = match spec.strip_prefix("tls://") {
        Some(rest) => (rest, true),
        None => (spec, tls_default),
    };
    if spec.is_empty() {
        return Err("empty DNS server".to_string());
    }
    let default_port = if tls { 853 } else { 53 };
    let (host, port) = if let Some(inner) = spec.strip_prefix('[') {
        let (host, after) = inner
            .split_once(']')
            .ok_or_else(|| format!("unterminated IPv6 address in {spec:?}"))?;
        let port = match after.strip_prefix(':') {
            Some(p) if !p.is_empty() => p
                .parse::<u16>()
                .map_err(|_| format!("bad port in {spec:?}"))?,
            Some(_) => return Err(format!("bad port in {spec:?}")),
            None if after.is_empty() => default_port,
            None => return Err(format!("bad DNS server {spec:?}")),
        };
        (host, port)
    } else if let Ok(ip) = spec.parse::<IpAddr>() {
        return Ok((SocketAddr::new(ip, default_port), tls));
    } else {
        let (host, port) = spec
            .rsplit_once(':')
            .ok_or_else(|| format!("bad DNS server {spec:?} (use [ipv6]:port for IPv6)"))?;
        let port = port
            .parse::<u16>()
            .map_err(|_| format!("bad port in {spec:?}"))?;
        (host, port)
    };
    let ip: IpAddr = host
        .parse()
        .map_err(|_| format!("bad DNS server IP in {spec:?}"))?;
    Ok((SocketAddr::new(ip, port), tls))
}

/// Split a comma/whitespace separated search list, normalising each domain.
pub fn parse_dns_search(spec: &str) -> Vec<String> {
    spec.split(|c: char| c == ',' || c.is_whitespace())
        .map(|s| s.trim().trim_matches('.').to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Resolve `host` against the custom servers, applying the search list to
/// short names.
pub fn resolve(
    host: &str,
    servers: &[DnsServer],
    search: &[String],
) -> Result<Vec<IpAddr>, DnsError> {
    if servers.is_empty() {
        return Err(DnsError::Transport("no DNS server configured".to_string()));
    }
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return Err(DnsError::NotFound);
    }
    let mut saw_nodata = false;
    for name in candidates_for(&host, search) {
        match resolve_name(&name, servers) {
            Ok(addrs) if !addrs.is_empty() => return Ok(addrs),
            Ok(_) => saw_nodata = true,
            Err(DnsError::NotFound) => {}
            Err(e @ DnsError::Transport(_)) => return Err(e),
        }
    }
    if saw_nodata {
        Ok(Vec::new())
    } else {
        Err(DnsError::NotFound)
    }
}

/// A dotted name is used as-is; a short name is tried with each search domain
/// first, then bare (like `resolv.conf`).
fn candidates_for(host: &str, search: &[String]) -> Vec<String> {
    if host.contains('.') {
        return vec![host.to_string()];
    }
    let mut names: Vec<String> = search
        .iter()
        .map(|domain| format!("{host}.{domain}"))
        .collect();
    names.push(host.to_string());
    names
}

fn resolve_name(name: &str, servers: &[DnsServer]) -> Result<Vec<IpAddr>, DnsError> {
    if let Some(addrs) = cache_get(name) {
        return Ok(addrs);
    }
    match query_servers(name, servers)? {
        Some((addrs, ttl)) => {
            cache_put(name, &addrs, ttl);
            Ok(addrs)
        }
        None => Ok(Vec::new()),
    }
}

fn query_servers(
    name: &str,
    servers: &[DnsServer],
) -> Result<Option<(Vec<IpAddr>, u32)>, DnsError> {
    let mut last = String::from("no DNS server answered");
    for server in servers {
        match query_server(server.addr, name, server.tls) {
            Ok((addrs, ttl)) => return Ok(Some((addrs, ttl))),
            Err(QueryError::Nodata) => return Ok(None),
            Err(QueryError::NotFound) => return Err(DnsError::NotFound),
            Err(QueryError::Transport(e)) => last = e,
        }
    }
    Err(DnsError::Transport(last))
}

/// Query A then AAAA. Returns the addresses and the smallest TTL.
fn query_server(
    server: SocketAddr,
    name: &str,
    tls: bool,
) -> Result<(Vec<IpAddr>, u32), QueryError> {
    let mut addrs = Vec::new();
    let mut min_ttl = u32::MAX;
    let mut transport: Option<String> = None;
    let mut answered = false;
    for qtype in [QTYPE_A, QTYPE_AAAA] {
        match query_one(server, name, qtype, tls) {
            Ok((mut found, ttl)) => {
                answered = true;
                addrs.append(&mut found);
                min_ttl = min_ttl.min(ttl);
            }
            Err(QueryError::NotFound) => return Err(QueryError::NotFound),
            Err(QueryError::Nodata) => answered = true,
            Err(QueryError::Transport(e)) => transport = Some(e),
        }
    }
    dedup(&mut addrs);
    if !addrs.is_empty() {
        let ttl = if min_ttl == u32::MAX {
            60
        } else {
            min_ttl.max(1)
        };
        return Ok((addrs, ttl));
    }
    if let Some(e) = transport {
        return Err(QueryError::Transport(e));
    }
    if answered {
        return Err(QueryError::Nodata);
    }
    Err(QueryError::Transport(format!("no answer from {server}")))
}

fn query_one(
    server: SocketAddr,
    name: &str,
    qtype: u16,
    tls: bool,
) -> Result<(Vec<IpAddr>, u32), QueryError> {
    let id = next_id();
    let query = encode_query(id, name, qtype).map_err(QueryError::Transport)?;
    let parsed = if tls {
        // DNS-over-TLS carries the full message; no truncation fallback.
        let response = tls_exchange(server, &query).map_err(QueryError::Transport)?;
        parse_response(&response, id, name)?
    } else {
        let response = udp_exchange(server, &query).map_err(QueryError::Transport)?;
        let parsed = parse_response(&response, id, name)?;
        if parsed.truncated {
            let response = tcp_exchange(server, &query).map_err(QueryError::Transport)?;
            parse_response(&response, id, name)?
        } else {
            parsed
        }
    };
    match parsed.rcode {
        0 => {
            let ttl = parsed.min_ttl();
            let addrs: Vec<IpAddr> = parsed.addrs.into_iter().map(|(ip, _)| ip).collect();
            Ok((addrs, ttl))
        }
        RCODE_NXDOMAIN => Err(QueryError::NotFound),
        other => Err(QueryError::Transport(format!(
            "rcode {other} from {server}"
        ))),
    }
}

fn encode_query(id: u16, name: &str, qtype: u16) -> Result<Vec<u8>, String> {
    let name = name.trim().trim_end_matches('.');
    let mut buf = Vec::with_capacity(20 + name.len());
    buf.extend_from_slice(&id.to_be_bytes());
    buf.extend_from_slice(&0x0100u16.to_be_bytes()); // recursion desired
    buf.extend_from_slice(&1u16.to_be_bytes()); // QDCOUNT
    buf.extend_from_slice(&0u16.to_be_bytes()); // ANCOUNT
    buf.extend_from_slice(&0u16.to_be_bytes()); // NSCOUNT
    buf.extend_from_slice(&0u16.to_be_bytes()); // ARCOUNT
    if !name.is_empty() {
        for label in name.split('.') {
            let bytes = label.as_bytes();
            if bytes.is_empty() {
                return Err(format!("empty label in {name:?}"));
            }
            if bytes.len() > 63 {
                return Err(format!("label too long in {name:?}"));
            }
            buf.push(bytes.len() as u8);
            buf.extend_from_slice(bytes);
        }
    }
    buf.push(0);
    buf.extend_from_slice(&qtype.to_be_bytes());
    buf.extend_from_slice(&QCLASS_IN.to_be_bytes());
    Ok(buf)
}

fn udp_exchange(server: SocketAddr, query: &[u8]) -> Result<Vec<u8>, String> {
    let bind = if server.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let sock = UdpSocket::bind(bind).map_err(|e| format!("udp bind {bind}: {e}"))?;
    sock.connect(server)
        .map_err(|e| format!("udp connect {server}: {e}"))?;
    sock.set_read_timeout(Some(crate::http::timeout()))
        .map_err(|e| format!("udp timeout: {e}"))?;
    sock.set_write_timeout(Some(crate::http::timeout()))
        .map_err(|e| format!("udp timeout: {e}"))?;
    let mut buf = vec![0u8; 4096];
    let mut last = String::from("no response");
    for _ in 0..2 {
        if let Err(e) = sock.send(query) {
            last = format!("udp send {server}: {e}");
            continue;
        }
        match sock.recv(&mut buf) {
            Ok(n) => return Ok(buf[..n].to_vec()),
            Err(e) => last = format!("udp recv {server}: {e}"),
        }
    }
    Err(last)
}

fn tcp_exchange(server: SocketAddr, query: &[u8]) -> Result<Vec<u8>, String> {
    let mut sock = TcpStream::connect_timeout(&server, crate::http::timeout())
        .map_err(|e| format!("tcp connect {server}: {e}"))?;
    sock.set_read_timeout(Some(crate::http::timeout()))
        .map_err(|e| format!("tcp timeout: {e}"))?;
    sock.set_write_timeout(Some(crate::http::timeout()))
        .map_err(|e| format!("tcp timeout: {e}"))?;
    let len = u16::try_from(query.len()).map_err(|_| "DNS query too long".to_string())?;
    sock.write_all(&len.to_be_bytes())
        .map_err(|e| format!("tcp write {server}: {e}"))?;
    sock.write_all(query)
        .map_err(|e| format!("tcp write {server}: {e}"))?;
    let mut len_buf = [0u8; 2];
    sock.read_exact(&mut len_buf)
        .map_err(|e| format!("tcp read {server}: {e}"))?;
    let n = u16::from_be_bytes(len_buf) as usize;
    let mut buf = vec![0u8; n];
    sock.read_exact(&mut buf)
        .map_err(|e| format!("tcp read {server}: {e}"))?;
    Ok(buf)
}

/// DNS-over-TLS (RFC 7858): same length-prefixed framing as TCP, wrapped in a
/// rustls session. The server is identified by IP, so the certificate must
/// carry an IP SAN (Cloudflare/Google public resolvers do).
fn tls_exchange(server: SocketAddr, query: &[u8]) -> Result<Vec<u8>, String> {
    let config = crate::http::tls_client_config();
    let server_name = rustls::pki_types::ServerName::try_from(server.ip().to_string())
        .map_err(|e| format!("bad DNS server name {server}: {e:?}"))?;
    let mut conn = rustls::ClientConnection::new(config, server_name)
        .map_err(|e| format!("tls {server}: {e}"))?;
    let mut sock = TcpStream::connect_timeout(&server, crate::http::timeout())
        .map_err(|e| format!("tcp connect {server}: {e}"))?;
    sock.set_read_timeout(Some(crate::http::timeout()))
        .map_err(|e| format!("tls timeout: {e}"))?;
    sock.set_write_timeout(Some(crate::http::timeout()))
        .map_err(|e| format!("tls timeout: {e}"))?;
    let mut tls = rustls::Stream::new(&mut conn, &mut sock);
    let len = u16::try_from(query.len()).map_err(|_| "DNS query too long".to_string())?;
    tls.write_all(&len.to_be_bytes())
        .map_err(|e| format!("tls write {server}: {e}"))?;
    tls.write_all(query)
        .map_err(|e| format!("tls write {server}: {e}"))?;
    let mut len_buf = [0u8; 2];
    tls.read_exact(&mut len_buf)
        .map_err(|e| format!("tls read {server}: {e}"))?;
    let n = u16::from_be_bytes(len_buf) as usize;
    let mut buf = vec![0u8; n];
    tls.read_exact(&mut buf)
        .map_err(|e| format!("tls read {server}: {e}"))?;
    Ok(buf)
}

fn parse_response(buf: &[u8], id: u16, qname: &str) -> Result<Response, QueryError> {
    if buf.len() < 12 {
        return Err(QueryError::Transport("short DNS response".to_string()));
    }
    let rid = u16::from_be_bytes([buf[0], buf[1]]);
    if rid != id {
        return Err(QueryError::Transport(format!(
            "DNS id mismatch: got {rid}, want {id}"
        )));
    }
    let flags = u16::from_be_bytes([buf[2], buf[3]]);
    if flags & 0x8000 == 0 {
        return Err(QueryError::Transport("not a DNS response".to_string()));
    }
    let rcode = (flags & 0x000F) as u8;
    let truncated = flags & 0x0200 != 0;
    let qd = u16::from_be_bytes([buf[4], buf[5]]) as usize;
    let an = u16::from_be_bytes([buf[6], buf[7]]) as usize;
    let ns = u16::from_be_bytes([buf[8], buf[9]]) as usize;
    let ar = u16::from_be_bytes([buf[10], buf[11]]) as usize;

    let mut pos = 12;
    let wanted = qname.trim_end_matches('.').to_ascii_lowercase();
    for i in 0..qd {
        let got = read_name(buf, &mut pos)?.to_ascii_lowercase();
        if pos + 4 > buf.len() {
            return Err(QueryError::Transport("truncated question".to_string()));
        }
        // The server must echo the question we asked; a mismatch is a spoofed
        // or misrouted answer even when the id lines up.
        if i == 0 && got != wanted {
            return Err(QueryError::Transport(format!(
                "question mismatch: got {got:?}, want {qname:?}"
            )));
        }
        pos += 4;
    }

    let mut cnames: HashMap<String, (String, u32)> = HashMap::new();
    let mut by_name: HashMap<String, Vec<(IpAddr, u32)>> = HashMap::new();
    for _ in 0..an + ns + ar {
        let owner = read_name(buf, &mut pos)?.to_ascii_lowercase();
        if pos + 10 > buf.len() {
            return Err(QueryError::Transport(
                "truncated resource record".to_string(),
            ));
        }
        let rtype = u16::from_be_bytes([buf[pos], buf[pos + 1]]);
        let class = u16::from_be_bytes([buf[pos + 2], buf[pos + 3]]);
        let ttl = u32::from_be_bytes([buf[pos + 4], buf[pos + 5], buf[pos + 6], buf[pos + 7]]);
        let rdlen = u16::from_be_bytes([buf[pos + 8], buf[pos + 9]]) as usize;
        pos += 10;
        if pos + rdlen > buf.len() {
            return Err(QueryError::Transport("truncated rdata".to_string()));
        }
        let rdata = pos;
        if class == QCLASS_IN {
            match rtype {
                QTYPE_A if rdlen == 4 => {
                    let ip = IpAddr::V4(Ipv4Addr::new(
                        buf[rdata],
                        buf[rdata + 1],
                        buf[rdata + 2],
                        buf[rdata + 3],
                    ));
                    by_name.entry(owner).or_default().push((ip, ttl));
                }
                QTYPE_AAAA if rdlen == 16 => {
                    let mut octets = [0u8; 16];
                    octets.copy_from_slice(&buf[rdata..rdata + 16]);
                    by_name
                        .entry(owner)
                        .or_default()
                        .push((IpAddr::V6(Ipv6Addr::from(octets)), ttl));
                }
                5 => {
                    let mut p = rdata;
                    let target = read_name(buf, &mut p)?.to_ascii_lowercase();
                    cnames.insert(owner, (target, ttl));
                }
                _ => {}
            }
        }
        pos = rdata + rdlen;
    }

    // Follow the CNAME chain from the queried name.
    let mut addrs = Vec::new();
    let mut cname_ttl: Option<u32> = None;
    let mut name = qname.trim_end_matches('.').to_ascii_lowercase();
    let mut seen = HashSet::new();
    for _ in 0..16 {
        if !seen.insert(name.clone()) {
            break;
        }
        if let Some(list) = by_name.get(&name) {
            addrs.extend(list.iter().copied());
        }
        match cnames.get(&name) {
            Some((next, ttl)) => {
                cname_ttl = Some(cname_ttl.map_or(*ttl, |m| m.min(*ttl)));
                name = next.clone();
            }
            None => break,
        }
    }

    Ok(Response {
        rcode,
        truncated,
        addrs,
        cname_ttl,
    })
}

/// Read a (possibly compressed) domain name; `pos` advances past the bytes
/// consumed at the original position.
fn read_name(buf: &[u8], pos: &mut usize) -> Result<String, QueryError> {
    let mut labels: Vec<String> = Vec::new();
    let mut p = *pos;
    let mut jumped = false;
    let mut jumps = 0;
    loop {
        let Some(&len) = buf.get(p) else {
            return Err(QueryError::Transport("truncated name".to_string()));
        };
        if len & 0xC0 == 0xC0 {
            let Some(&low) = buf.get(p + 1) else {
                return Err(QueryError::Transport("truncated pointer".to_string()));
            };
            let target = (((len as usize) & 0x3F) << 8) | low as usize;
            if !jumped {
                *pos = p + 2;
                jumped = true;
            }
            p = target;
            jumps += 1;
            if jumps > 64 {
                return Err(QueryError::Transport("name compression loop".to_string()));
            }
        } else if len == 0 {
            if !jumped {
                *pos = p + 1;
            }
            break;
        } else if len & 0xC0 == 0 {
            let l = len as usize;
            let start = p + 1;
            let end = start + l;
            if end > buf.len() {
                return Err(QueryError::Transport("truncated label".to_string()));
            }
            labels.push(String::from_utf8_lossy(&buf[start..end]).into_owned());
            p = end;
            if labels.len() > 127 {
                return Err(QueryError::Transport("name too long".to_string()));
            }
        } else {
            return Err(QueryError::Transport("bad label length".to_string()));
        }
    }
    Ok(labels.join("."))
}

fn dedup(addrs: &mut Vec<IpAddr>) {
    let mut seen = HashSet::new();
    addrs.retain(|ip| seen.insert(*ip));
}

fn cache_get(name: &str) -> Option<Vec<IpAddr>> {
    let now = Instant::now();
    let mut cache = CACHE.lock().unwrap();
    match cache.get(name) {
        Some(entry) if entry.expires > now => Some(entry.addrs.clone()),
        Some(_) => {
            cache.remove(name);
            None
        }
        None => None,
    }
}

fn cache_put(name: &str, addrs: &[IpAddr], ttl: u32) {
    if ttl == 0 {
        return;
    }
    let mut cache = CACHE.lock().unwrap();
    if cache.len() >= CACHE_CAP {
        let now = Instant::now();
        cache.retain(|_, entry| entry.expires > now);
        if cache.len() >= CACHE_CAP {
            cache.clear();
        }
    }
    cache.insert(
        name.to_string(),
        CacheEntry {
            addrs: addrs.to_vec(),
            expires: Instant::now() + Duration::from_secs(u64::from(ttl)),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    fn build_question(query: &[u8]) -> (String, u16, Vec<u8>) {
        let mut pos = 12;
        let name = read_name(query, &mut pos).unwrap();
        let qtype = u16::from_be_bytes([query[pos], query[pos + 1]]);
        let question = query[12..pos + 4].to_vec();
        (name, qtype, question)
    }

    fn build_response(id: u16, rcode: u8, qtype: u16, question: &[u8]) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(&id.to_be_bytes());
        let flags = 0x8180u16 | (rcode as u16 & 0x000F); // QR+RD+RA
        buf.extend_from_slice(&flags.to_be_bytes());
        buf.extend_from_slice(&1u16.to_be_bytes()); // QDCOUNT
        let answer = u16::from(qtype == QTYPE_A && rcode == 0);
        buf.extend_from_slice(&answer.to_be_bytes()); // ANCOUNT
        buf.extend_from_slice(&0u16.to_be_bytes());
        buf.extend_from_slice(&0u16.to_be_bytes());
        buf.extend_from_slice(question);
        if answer == 1 {
            buf.extend_from_slice(&[0xC0, 0x0C]); // pointer to the question name
            buf.extend_from_slice(&QTYPE_A.to_be_bytes());
            buf.extend_from_slice(&QCLASS_IN.to_be_bytes());
            buf.extend_from_slice(&60u32.to_be_bytes());
            buf.extend_from_slice(&4u16.to_be_bytes());
            buf.extend_from_slice(&[10, 0, 0, 7]);
        }
        buf
    }

    fn spawn_server(rcode: u8) -> (SocketAddr, thread::JoinHandle<()>) {
        let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
        sock.set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();
        let addr = sock.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let mut buf = [0u8; 512];
            for _ in 0..8 {
                let Ok((n, peer)) = sock.recv_from(&mut buf) else {
                    break;
                };
                let query = buf[..n].to_vec();
                let id = u16::from_be_bytes([query[0], query[1]]);
                let (_, qtype, question) = build_question(&query);
                let response = build_response(id, rcode, qtype, &question);
                let _ = sock.send_to(&response, peer);
            }
        });
        (addr, handle)
    }

    #[test]
    fn parse_dns_server_accepts_forms() {
        assert_eq!(
            parse_dns_server("10.0.0.1").unwrap(),
            "10.0.0.1:53".parse().unwrap()
        );
        assert_eq!(
            parse_dns_server("10.0.0.1:5353").unwrap(),
            "10.0.0.1:5353".parse().unwrap()
        );
        assert_eq!(
            parse_dns_server("[fd00::1]").unwrap(),
            "[fd00::1]:53".parse().unwrap()
        );
        assert_eq!(
            parse_dns_server("[fd00::1]:5353").unwrap(),
            "[fd00::1]:5353".parse().unwrap()
        );
        assert!(parse_dns_server("").is_err());
        assert!(parse_dns_server("10.0.0.1:notaport").is_err());
        assert!(parse_dns_server("not-an-ip").is_err());
    }

    #[test]
    fn search_list_applies_to_short_names_only() {
        let search = vec!["corp.local".to_string(), "lan".to_string()];
        assert_eq!(
            candidates_for("goproxy", &search),
            vec![
                "goproxy.corp.local".to_string(),
                "goproxy.lan".to_string(),
                "goproxy".to_string()
            ]
        );
        assert_eq!(
            candidates_for("crates.io", &search),
            vec!["crates.io".to_string()]
        );
        assert_eq!(
            parse_dns_search(" .Corp.Local , lan "),
            vec!["corp.local".to_string(), "lan".to_string()]
        );
    }

    #[test]
    fn encodes_a_basic_query() {
        let query = encode_query(0x1234, "goproxy.corp", QTYPE_A).unwrap();
        assert_eq!(&query[0..2], &[0x12, 0x34]);
        assert_eq!(query[2], 0x01); // RD set
        assert_eq!(&query[12..], b"\x07goproxy\x04corp\x00\x00\x01\x00\x01");
        assert!(encode_query(1, "a..b", QTYPE_A).is_err());
    }

    #[test]
    fn parses_a_response() {
        let question = b"\x07goproxy\x04corp\x00\x00\x01\x00\x01";
        let response = build_response(0x1234, 0, QTYPE_A, question);
        let parsed = parse_response(&response, 0x1234, "goproxy.corp").unwrap();
        assert_eq!(parsed.rcode, 0);
        assert!(!parsed.truncated);
        assert_eq!(parsed.addrs, vec![("10.0.0.7".parse().unwrap(), 60)]);
    }

    #[test]
    fn follows_a_compressed_cname_chain() {
        // Query `alias.corp`, answer: alias -> target (CNAME), target -> 10.1.2.3
        let question = b"\x05alias\x04corp\x00\x00\x01\x00\x01";
        let mut buf = Vec::new();
        buf.extend_from_slice(&0x1234u16.to_be_bytes());
        buf.extend_from_slice(&0x8180u16.to_be_bytes());
        buf.extend_from_slice(&1u16.to_be_bytes()); // QD
        buf.extend_from_slice(&2u16.to_be_bytes()); // AN
        buf.extend_from_slice(&[0, 0, 0, 0]); // NS, AR
        buf.extend_from_slice(question);
        // CNAME alias.corp -> target.corp
        buf.extend_from_slice(&[0xC0, 0x0C]);
        buf.extend_from_slice(&5u16.to_be_bytes());
        buf.extend_from_slice(&QCLASS_IN.to_be_bytes());
        buf.extend_from_slice(&5u32.to_be_bytes());
        buf.extend_from_slice(&13u16.to_be_bytes());
        buf.extend_from_slice(b"\x06target\x04corp\x00");
        // A target.corp -> 10.1.2.3: the owner name is a compression pointer to
        // the CNAME RDATA above.
        let cname_rdata = 12 + question.len() + 12;
        buf.extend_from_slice(&[0xC0, cname_rdata as u8]);
        buf.extend_from_slice(&QTYPE_A.to_be_bytes());
        buf.extend_from_slice(&QCLASS_IN.to_be_bytes());
        buf.extend_from_slice(&60u32.to_be_bytes());
        buf.extend_from_slice(&4u16.to_be_bytes());
        buf.extend_from_slice(&[10, 1, 2, 3]);

        let parsed = parse_response(&buf, 0x1234, "alias.corp").unwrap();
        assert_eq!(parsed.addrs, vec![("10.1.2.3".parse().unwrap(), 60)]);
        // The CNAME's short TTL must cap the result, not the A record's 60.
        assert_eq!(parsed.cname_ttl, Some(5));
        assert_eq!(parsed.min_ttl(), 5);
    }

    #[test]
    fn mismatched_question_name_is_rejected() {
        let question = b"\x07goproxy\x04corp\x00\x00\x01\x00\x01";
        let response = build_response(0x1234, 0, QTYPE_A, question);
        // Same id, but the echoed question is a different name.
        let err = parse_response(&response, 0x1234, "other.corp").unwrap_err();
        assert!(matches!(err, QueryError::Transport(_)), "{err:?}");
    }

    #[test]
    fn truncated_flag_is_reported() {
        let question = b"\x07goproxy\x04corp\x00\x00\x01\x00\x01";
        let mut response = build_response(0x1234, 0, QTYPE_A, question);
        response[2] |= 0x02; // TC bit
        let parsed = parse_response(&response, 0x1234, "goproxy.corp").unwrap();
        assert!(parsed.truncated);
    }

    #[test]
    fn signature_keeps_per_server_transport() {
        let plain = DnsServer {
            addr: "10.0.0.53:53".parse().unwrap(),
            tls: false,
        };
        let secure = DnsServer {
            addr: "1.1.1.1:853".parse().unwrap(),
            tls: true,
        };
        let mixed = DnsConfig {
            servers: vec![plain, secure.clone()],
            search: vec!["corp".to_string()],
        };
        let sig = mixed.signature();
        assert!(sig.contains("10.0.0.53:53"), "{sig}");
        assert!(sig.contains("tls://1.1.1.1:853"), "{sig}");
        // A TLS server does not leak its transport onto a plain one.
        let plain_only = DnsConfig {
            servers: vec![DnsServer {
                addr: "1.1.1.1:853".parse().unwrap(),
                tls: false,
            }],
            search: Vec::new(),
        };
        assert_ne!(
            plain_only.signature(),
            DnsConfig {
                servers: vec![secure],
                search: Vec::new(),
            }
            .signature()
        );
    }

    #[test]
    fn resolves_through_a_local_server_with_search() {
        let (server, handle) = spawn_server(0);
        let addrs = resolve(
            "goproxy",
            &[DnsServer {
                addr: server,
                tls: false,
            }],
            &["corp".to_string()],
        )
        .unwrap();
        assert_eq!(addrs, vec!["10.0.0.7".parse::<IpAddr>().unwrap()]);
        drop(handle);
    }

    #[test]
    fn nxdomain_is_terminal() {
        let (server, handle) = spawn_server(RCODE_NXDOMAIN);
        let err = resolve(
            "missing",
            &[DnsServer {
                addr: server,
                tls: false,
            }],
            &["corp".to_string()],
        )
        .unwrap_err();
        assert_eq!(err, DnsError::NotFound);
        drop(handle);
    }

    #[test]
    fn unreachable_server_is_a_transport_error() {
        crate::http::set_thread_timeout(Some(1));
        let err = resolve(
            "example.invalid",
            &[DnsServer {
                addr: "127.0.0.1:1".parse::<SocketAddr>().unwrap(),
                tls: false,
            }],
            &[],
        )
        .unwrap_err();
        crate::http::set_thread_timeout(None);
        assert!(matches!(err, DnsError::Transport(_)), "{err:?}");
    }

    #[test]
    fn cache_honours_ttl() {
        let ip: IpAddr = "10.9.9.9".parse().unwrap();
        cache_put("cache.test", &[ip], 60);
        assert_eq!(cache_get("cache.test"), Some(vec![ip]));
        cache_put("no-cache.test", &["10.9.9.8".parse().unwrap()], 0);
        assert_eq!(cache_get("no-cache.test"), None);
    }

    #[test]
    fn parses_tls_server_specs() {
        assert_eq!(
            parse_dns_entry("tls://1.1.1.1").unwrap(),
            ("1.1.1.1:853".parse().unwrap(), true)
        );
        assert_eq!(
            parse_dns_entry("tls://9.9.9.9:853").unwrap(),
            ("9.9.9.9:853".parse().unwrap(), true)
        );
        assert_eq!(
            parse_dns_entry("10.0.0.1").unwrap(),
            ("10.0.0.1:53".parse().unwrap(), false)
        );
        // A global `--dns-tls` default makes plain servers TLS on port 853.
        assert_eq!(
            parse_dns_entry_with("10.0.0.1", true).unwrap(),
            ("10.0.0.1:853".parse().unwrap(), true)
        );
        assert_eq!(
            parse_dns_entry("tls://[2606:4700:4700::1111]").unwrap(),
            ("[2606:4700:4700::1111]:853".parse().unwrap(), true)
        );
    }

    fn spawn_tcp_server(rcode: u8) -> (SocketAddr, thread::JoinHandle<()>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let Ok((mut sock, _)) = listener.accept() else {
                return;
            };
            let mut len_buf = [0u8; 2];
            if sock.read_exact(&mut len_buf).is_err() {
                return;
            }
            let n = u16::from_be_bytes(len_buf) as usize;
            let mut query = vec![0u8; n];
            if sock.read_exact(&mut query).is_err() {
                return;
            }
            let (_, qtype, question) = build_question(&query);
            let id = u16::from_be_bytes([query[0], query[1]]);
            let response = build_response(id, rcode, qtype, &question);
            let _ = sock.write_all(&(response.len() as u16).to_be_bytes());
            let _ = sock.write_all(&response);
        });
        (addr, handle)
    }

    #[test]
    fn tcp_exchange_uses_length_prefixed_frames() {
        let (server, handle) = spawn_tcp_server(0);
        let query = encode_query(0x2a2a, "goproxy.corp", QTYPE_A).unwrap();
        let response = tcp_exchange(server, &query).unwrap();
        let parsed = parse_response(&response, 0x2a2a, "goproxy.corp").unwrap();
        assert_eq!(parsed.addrs, vec![("10.0.0.7".parse().unwrap(), 60)]);
        drop(handle);
    }
}
