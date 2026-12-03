//! Minimal HTTPS client: rustls + HTTP/1.1 over `TcpStream`.
//!
//! Keeps one persistent TLS connection per host (keep-alive), the same idea as a
//! reusable cURL handle: a scan of N dependencies pays one TLS handshake per
//! registry, not one per request. A stale pooled connection is dropped and the
//! request retried once on a fresh one.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

const UA: &str = "deps-watch/0.1";

static TIMEOUT_SECS: AtomicU64 = AtomicU64::new(20);

/// Set the per-request timeout (connect + read + write) in seconds.
pub fn set_timeout_secs(secs: u64) {
    TIMEOUT_SECS.store(secs.max(1), Ordering::Relaxed);
}

fn timeout() -> Duration {
    Duration::from_secs(TIMEOUT_SECS.load(Ordering::Relaxed))
}

struct Connection {
    conn: rustls::ClientConnection,
    sock: TcpStream,
}

impl Connection {
    fn connect(host: &str) -> Result<Self, String> {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let config = rustls::ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let server_name = rustls::pki_types::ServerName::try_from(host.to_string())
            .map_err(|e| format!("bad host {host}: {e:?}"))?;
        let conn = rustls::ClientConnection::new(Arc::new(config), server_name)
            .map_err(|e| format!("tls: {e}"))?;
        let addr = (host, 443)
            .to_socket_addrs()
            .map_err(|e| format!("dns {host}: {e}"))?
            .next()
            .ok_or_else(|| format!("no address for {host}"))?;
        let sock = TcpStream::connect_timeout(&addr, timeout())
            .map_err(|e| format!("connect {host}: {e}"))?;
        let _ = sock.set_read_timeout(Some(timeout()));
        let _ = sock.set_write_timeout(Some(timeout()));
        Ok(Self { conn, sock })
    }

    fn request(&mut self, request: &str) -> Result<String, String> {
        let mut stream = rustls::Stream::new(&mut self.conn, &mut self.sock);
        stream
            .write_all(request.as_bytes())
            .map_err(|e| format!("write: {e}"))?;
        read_response(&mut stream)
    }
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

    fn take(&self, host: &str) -> Option<Connection> {
        self.inner
            .lock()
            .unwrap()
            .get_mut(host)
            .and_then(|v| v.pop())
    }

    fn put(&self, host: &str, conn: Connection) {
        self.inner
            .lock()
            .unwrap()
            .entry(host.to_string())
            .or_default()
            .push(conn);
    }

    fn request(&self, host: &str, request: &str) -> Result<String, String> {
        if let Some(mut conn) = self.take(host) {
            if let Ok(body) = conn.request(request) {
                self.put(host, conn);
                return Ok(body);
            }
            // Stale pooled connection — dropped, retried on a fresh one below.
        }
        let mut conn = Connection::connect(host)?;
        let body = conn.request(request)?;
        self.put(host, conn);
        Ok(body)
    }
}

static POOL: OnceLock<Pool> = OnceLock::new();

fn pool() -> &'static Pool {
    POOL.get_or_init(Pool::new)
}

/// Perform one HTTPS GET and return the response body as text.
pub fn https_get(host: &str, path: &str) -> Result<String, String> {
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: {UA}\r\nAccept: */*\r\nConnection: keep-alive\r\n\r\n"
    );
    pool().request(host, &req)
}

/// Perform one HTTPS POST and return the response body as text.
pub fn https_post(host: &str, path: &str, content_type: &str, body: &str) -> Result<String, String> {
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: {UA}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nAccept: */*\r\nConnection: keep-alive\r\n\r\n{body}",
        body.len()
    );
    pool().request(host, &req)
}

fn read_response(stream: &mut impl Read) -> Result<String, String> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    let header_end = loop {
        let n = stream.read(&mut chunk).map_err(|e| format!("read: {e}"))?;
        if n == 0 {
            return Err("eof before headers".into());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find(&buf, b"\r\n\r\n") {
            break pos;
        }
        if buf.len() > 64 * 1024 {
            return Err("headers too large".into());
        }
    };

    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let status_ok = head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200");
    let headers = head.to_lowercase();
    let mut body = buf[header_end + 4..].to_vec();

    if headers.contains("transfer-encoding: chunked") {
        loop {
            if let Some(done) = try_dechunk(&body)? {
                return finish(status_ok, &head, done);
            }
            let n = stream.read(&mut chunk).map_err(|e| format!("read: {e}"))?;
            if n == 0 {
                return Err("eof in chunked body".into());
            }
            body.extend_from_slice(&chunk[..n]);
        }
    }

    if let Some(len) = content_length(&headers) {
        while body.len() < len {
            let n = stream.read(&mut chunk).map_err(|e| format!("read: {e}"))?;
            if n == 0 {
                return Err("eof in body".into());
            }
            body.extend_from_slice(&chunk[..n]);
        }
        body.truncate(len);
    } else {
        // No framing: the server must close the connection to end the body.
        loop {
            let n = stream.read(&mut chunk).map_err(|e| format!("read: {e}"))?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..n]);
        }
    }

    finish(status_ok, &head, body)
}

fn finish(ok: bool, head: &str, body: Vec<u8>) -> Result<String, String> {
    if ok {
        Ok(String::from_utf8_lossy(&body).to_string())
    } else {
        Err(format!("http error: {}", head.lines().next().unwrap_or("")))
    }
}

fn content_length(headers: &str) -> Option<usize> {
    headers
        .lines()
        .find_map(|l| l.strip_prefix("content-length:"))
        .and_then(|v| v.trim().parse().ok())
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Parse an HTTP chunked body. `None` means "not complete yet, read more".
fn try_dechunk(body: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let mut out = Vec::new();
    let mut i = 0;
    loop {
        let Some(line_end) = find(&body[i..], b"\r\n") else {
            return Ok(None);
        };
        let size_str = String::from_utf8_lossy(&body[i..i + line_end]).to_string();
        let size = match usize::from_str_radix(size_str.trim(), 16) {
            Ok(s) => s,
            Err(_) => return Ok(None),
        };
        i += line_end + 2;
        if size == 0 {
            return Ok(Some(out));
        }
        if body.len() < i + size + 2 {
            return Ok(None);
        }
        out.extend_from_slice(&body[i..i + size]);
        i += size + 2;
    }
}
