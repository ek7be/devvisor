//! Loopback-only health probes and their shared result cache.
//!
//! The scanner reads cached results while building each inventory; a background
//! worker in the app owns the (slow) network work. Keeping the cache here means
//! both sides share one type and no OS-specific code leaks into core. Probing is
//! deliberately restricted to plain HTTP on loopback: Devvisor makes no
//! outbound network requests.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use crate::registry::Registry;
use crate::traits::FrameworkAdapter;
use crate::types::{HealthSpec, HealthStatus, Inventory};

/// One cached result. `at` is the time the probe completed, used as the TTL
/// clock so a slow probe cannot cause an immediate re-probe on the next tick.
#[derive(Clone, Copy)]
struct HealthEntry {
    status: HealthStatus,
    at: Instant,
}

/// Thread-safe cache shared between the scanner (read) and the health worker
/// (write). Keyed by server id so a port reused by a different process cannot
/// inherit a stale verdict.
#[derive(Default)]
pub struct HealthCache {
    entries: RwLock<HashMap<String, HealthEntry>>,
}

impl HealthCache {
    pub fn get(&self, id: &str) -> Option<HealthStatus> {
        self.entries.read().ok()?.get(id).map(|entry| entry.status)
    }

    pub fn set(&self, id: impl Into<String>, status: HealthStatus) {
        if let Ok(mut entries) = self.entries.write() {
            entries.insert(id.into(), HealthEntry { status, at: Instant::now() });
        }
    }

    /// True when there is no result yet, or the last one is older than `ttl`.
    pub fn stale(&self, id: &str, ttl: Duration) -> bool {
        match self.entries.read() {
            Ok(entries) => entries.get(id).map(|entry| entry.at.elapsed() >= ttl).unwrap_or(true),
            Err(_) => true,
        }
    }

    /// Forget servers that are no longer in the inventory.
    pub fn retain(&self, live: &HashSet<String>) {
        if let Ok(mut entries) = self.entries.write() {
            entries.retain(|id, _| live.contains(id));
        }
    }

    /// Drop every verdict when probing is disabled. Returns true when there was
    /// something to clear, so the caller can request a UI refresh.
    pub fn clear(&self) -> bool {
        match self.entries.write() {
            Ok(mut entries) => {
                let had_entries = !entries.is_empty();
                entries.clear();
                had_entries
            }
            Err(_) => false,
        }
    }
}

/// Share one cache between the scanner and the background worker.
pub fn new_cache() -> Arc<HealthCache> {
    Arc::new(HealthCache::default())
}

/// One probe derived from a detected server and its framework adapter.
#[derive(Clone, Debug)]
pub struct HealthTarget {
    pub id: String,
    /// Base URL of the dev server, e.g. `http://127.0.0.1:3000`.
    pub url: String,
    pub spec: HealthSpec,
}

/// Build the probe list from an inventory snapshot. Adapter knowledge stays in
/// core; the worker only ever sees plain URLs and status codes.
pub fn targets(inventory: &Inventory, adapters: &Registry<dyn FrameworkAdapter>) -> Vec<HealthTarget> {
    inventory
        .servers
        .iter()
        .filter_map(|server| {
            let adapter = adapters.find(&server.framework)?;
            let url = format!("http://127.0.0.1:{}", server.port);
            let spec = adapter.health(&url)?;
            Some(HealthTarget { id: server.id.clone(), url, spec })
        })
        .collect()
}

/// Split a loopback HTTP URL into `(host, port, path)`. Rejects anything that
/// is not plain HTTP so an adapter cannot turn a probe into an outbound call.
pub fn parse_http_url(url: &str) -> Option<(String, u16, String)> {
    let rest = url.strip_prefix("http://")?;
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, port.parse::<u16>().ok()?),
        None => (authority, 80),
    };
    if host.is_empty() {
        return None;
    }
    let path = if path.is_empty() { "/" } else { path };
    Some((host.to_string(), port, path.to_string()))
}

/// Resolve the probe's host, port and request path from a target. A `HealthSpec`
/// may carry either a path (`/health`) or a full loopback URL.
fn request_parts(target: &HealthTarget) -> Option<(String, u16, String)> {
    if target.spec.path.starts_with("http://") {
        return parse_http_url(&target.spec.path);
    }
    let (host, port, base) = parse_http_url(&target.url)?;
    let path = if target.spec.path.starts_with('/') {
        target.spec.path.clone()
    } else {
        format!("{}/{}", base.trim_end_matches('/'), target.spec.path)
    };
    Some((host, port, path))
}

/// Perform one probe. Any transport error or unexpected status is `Unhealthy`;
/// an `expect_status` of 0 accepts any 2xx response.
pub fn probe(target: &HealthTarget, timeout: Duration) -> HealthStatus {
    let Some((host, port, path)) = request_parts(target) else {
        return HealthStatus::Unhealthy;
    };

    let Ok(mut addresses) = format!("{host}:{port}").to_socket_addrs() else {
        return HealthStatus::Unhealthy;
    };
    let Some(address) = addresses.next() else {
        return HealthStatus::Unhealthy;
    };
    if !address.ip().is_loopback() {
        // Belt and braces: no probe ever leaves this machine.
        return HealthStatus::Unhealthy;
    }

    let Ok(mut stream) = TcpStream::connect_timeout(&address, timeout) else {
        return HealthStatus::Unhealthy;
    };
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(request.as_bytes()).is_err() {
        return HealthStatus::Unhealthy;
    }

    // Read just the status line. Stop at the first CRLF rather than waiting for
    // the whole body — dev servers may stream indefinitely on a status route.
    let mut head = Vec::new();
    let mut chunk = [0u8; 256];
    while head.len() < 1024 {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => {
                head.extend_from_slice(&chunk[..read]);
                if head.windows(2).any(|pair| pair == b"\r\n") {
                    break;
                }
            }
            Err(_) => break,
        }
    }

    let status = String::from_utf8_lossy(&head)
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);

    let healthy = if target.spec.expect_status == 0 {
        (200..300).contains(&status)
    } else {
        status == target.spec.expect_status
    };
    if healthy {
        HealthStatus::Healthy
    } else {
        HealthStatus::Unhealthy
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn parses_loopback_http_urls() {
        assert_eq!(
            parse_http_url("http://127.0.0.1:3000"),
            Some(("127.0.0.1".into(), 3000, "/".into()))
        );
        assert_eq!(
            parse_http_url("http://localhost:5173/_astro/status"),
            Some(("localhost".into(), 5173, "/_astro/status".into()))
        );
        assert_eq!(
            parse_http_url("http://127.0.0.1/health"),
            Some(("127.0.0.1".into(), 80, "/health".into()))
        );
    }

    #[test]
    fn rejects_non_http_urls() {
        assert_eq!(parse_http_url("https://127.0.0.1:3000"), None);
        assert_eq!(parse_http_url("http://"), None);
        assert_eq!(parse_http_url("http://127.0.0.1:not-a-port"), None);
    }

    #[test]
    fn cache_tracks_ttl_and_live_servers() {
        let cache = new_cache();
        assert!(cache.stale("server:1:3000", Duration::from_secs(5)));
        cache.set("server:1:3000", HealthStatus::Healthy);
        assert_eq!(cache.get("server:1:3000"), Some(HealthStatus::Healthy));
        assert!(!cache.stale("server:1:3000", Duration::from_secs(5)));
        assert!(cache.stale("server:1:3000", Duration::ZERO));

        let live: HashSet<String> = ["server:2:4000".to_string()].into_iter().collect();
        cache.retain(&live);
        assert_eq!(cache.get("server:1:3000"), None);
    }

    #[test]
    fn disabling_probes_clears_cached_verdicts() {
        let cache = new_cache();
        assert!(!cache.clear());
        cache.set("server:1:3000", HealthStatus::Healthy);
        assert!(cache.clear());
        assert_eq!(cache.get("server:1:3000"), None);
        assert!(!cache.clear());
    }

    fn target(path: &str, expect_status: u16, port: u16) -> HealthTarget {
        HealthTarget {
            id: format!("server:1:{port}"),
            url: format!("http://127.0.0.1:{port}"),
            spec: HealthSpec { path: path.into(), expect_status },
        }
    }

    fn serve_once(status_line: &str, body: &str) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let response = format!(
            "{status_line}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 512];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(response.as_bytes());
        });
        port
    }

    #[test]
    fn probe_reports_healthy_on_matching_status() {
        let port = serve_once("HTTP/1.1 200 OK", "ok");
        let target = target("/healthz", 200, port);
        assert_eq!(probe(&target, Duration::from_secs(2)), HealthStatus::Healthy);
    }

    #[test]
    fn probe_reports_unhealthy_on_mismatch_and_connection_failure() {
        let port = serve_once("HTTP/1.1 503 Unavailable", "down");
        let mismatch = target("/healthz", 200, port);
        assert_eq!(probe(&mismatch, Duration::from_secs(2)), HealthStatus::Unhealthy);

        // Nothing is listening on this port (the previous listener was moved
        // into its thread and stopped after one request).
        let unreachable = target("/healthz", 200, port);
        assert_eq!(probe(&unreachable, Duration::from_millis(200)), HealthStatus::Unhealthy);
    }

    #[test]
    fn probe_accepts_any_2xx_when_expect_status_is_zero() {
        let port = serve_once("HTTP/1.1 204 No Content", "");
        let target = target("/healthz", 0, port);
        assert_eq!(probe(&target, Duration::from_secs(2)), HealthStatus::Healthy);
    }

    #[test]
    fn probe_refuses_non_loopback_targets() {
        let target = HealthTarget {
            id: "server:1:3000".into(),
            url: "http://127.0.0.1:3000".into(),
            spec: HealthSpec { path: "http://example.com/".into(), expect_status: 200 },
        };
        assert_eq!(probe(&target, Duration::from_millis(200)), HealthStatus::Unhealthy);
    }
}
