//! Minimal HTTPS client: rustls + HTTP/1.1 over `TcpStream`.
//!
//! Deliberately avoids reqwest/hyper/tokio so the tool stays small and buildable
//! offline from the local crate cache.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;

fn send(host: &str, request: &str) -> Result<String, String> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let config = rustls::ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let server_name = rustls::pki_types::ServerName::try_from(host.to_string())
        .map_err(|e| format!("bad host {host}: {e:?}"))?;
    let mut conn = rustls::ClientConnection::new(Arc::new(config), server_name)
        .map_err(|e| format!("tls: {e}"))?;
    let mut sock = TcpStream::connect((host, 443)).map_err(|e| format!("connect {host}: {e}"))?;
    let _ = sock.set_read_timeout(Some(std::time::Duration::from_secs(20)));
    let mut tls = rustls::Stream::new(&mut conn, &mut sock);
    tls.write_all(request.as_bytes())
        .map_err(|e| format!("write: {e}"))?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match tls.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) => {
                if buf.is_empty() {
                    return Err(format!("read: {e}"));
                }
                // Peer closed without a TLS close_notify — treat as EOF.
                break;
            }
        }
    }
    let text = String::from_utf8_lossy(&buf).to_string();
    let (head, body) = text.split_once("\r\n\r\n").ok_or("no header/body split")?;
    let status_ok = head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200");
    if !status_ok {
        return Err(format!(
            "http error: {}",
            head.lines().next().unwrap_or("")
        ));
    }
    if head.to_lowercase().contains("transfer-encoding: chunked") {
        return dechunk(body);
    }
    Ok(body.to_string())
}

/// Perform one HTTPS GET and return the response body as text.
pub fn https_get(host: &str, path: &str) -> Result<String, String> {
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: deps-watch/0.1\r\nAccept: */*\r\nConnection: close\r\n\r\n"
    );
    send(host, &req)
}

/// Perform one HTTPS POST and return the response body as text.
pub fn https_post(host: &str, path: &str, content_type: &str, body: &str) -> Result<String, String> {
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: deps-watch/0.1\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nAccept: */*\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    send(host, &req)
}

fn dechunk(body: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = body;
    loop {
        let (size_line, after) = rest.split_once("\r\n").ok_or("chunk size")?;
        let size = usize::from_str_radix(size_line.trim(), 16)
            .map_err(|e| format!("chunk size: {e}"))?;
        if size == 0 {
            break;
        }
        let chunk = after.get(..size).ok_or("short chunk")?;
        out.push_str(chunk);
        rest = after
            .get(size..)
            .and_then(|s| s.strip_prefix("\r\n"))
            .unwrap_or("");
        if rest.is_empty() {
            break;
        }
    }
    Ok(out)
}
