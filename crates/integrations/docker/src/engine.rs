//! Minimal Docker Engine HTTP client over a Unix socket, TCP host or Windows
//! named pipe. No `docker` CLI is involved — this speaks the Engine API
//! directly over HTTP/1.1.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[cfg(unix)]
use std::os::unix::net::UnixStream;

use devvisor_core::error::{Error, Result};

/// The transport used to reach the Engine. All variants expose the same
/// synchronous `Read`/`Write` interface so the HTTP layer stays OS-agnostic.
pub enum Stream {
    #[cfg(unix)]
    Unix(UnixStream),
    Tcp(TcpStream),
    /// `\\.\pipe\docker_engine`, opened through `std::fs::OpenOptions`, which
    /// maps to `CreateFileW` on Windows. Pipes cannot use socket timeouts, so
    /// the request/response path relies on the Engine closing the connection.
    #[cfg(windows)]
    Pipe(std::fs::File),
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            #[cfg(unix)]
            Stream::Unix(stream) => stream.read(buf),
            Stream::Tcp(stream) => stream.read(buf),
            #[cfg(windows)]
            Stream::Pipe(stream) => stream.read(buf),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            #[cfg(unix)]
            Stream::Unix(stream) => stream.write(buf),
            Stream::Tcp(stream) => stream.write(buf),
            #[cfg(windows)]
            Stream::Pipe(stream) => stream.write(buf),
        }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            #[cfg(unix)]
            Stream::Unix(stream) => stream.flush(),
            Stream::Tcp(stream) => stream.flush(),
            #[cfg(windows)]
            Stream::Pipe(stream) => stream.flush(),
        }
    }
}

/// The container runtime behind the Docker-compatible Engine API. Both are
/// reached through the same HTTP client; only endpoint discovery and the
/// names shown to the user differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    Docker,
    Podman,
}

impl Engine {
    /// Integration id, also used as the prefix for item ids and as the source
    /// that routes an action back to the right integration.
    pub fn id(self) -> &'static str {
        match self {
            Engine::Docker => "docker",
            Engine::Podman => "podman",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Engine::Docker => "Docker",
            Engine::Podman => "Podman",
        }
    }

    /// Brand icon key for rows that have no more specific service icon.
    pub fn icon(self) -> &'static str {
        self.id()
    }

    /// Environment variable that points clients at this engine's socket.
    pub fn env_var(self) -> &'static str {
        match self {
            Engine::Docker => "DOCKER_HOST",
            Engine::Podman => "CONTAINER_HOST",
        }
    }
}

/// Resolve the endpoint for either engine. Docker falls back to the platform
/// socket; Podman has no platform socket, so it discovers its own.
pub fn resolve_endpoint_for(engine: Engine, fallback: Option<&Path>) -> Result<String> {
    match engine {
        Engine::Docker => resolve_endpoint(fallback),
        Engine::Podman => resolve_podman_endpoint(),
    }
}

/// Podman serves the Docker-compatible API on its own socket rather than
/// Docker's. `CONTAINER_HOST` wins; otherwise probe the well-known rootless,
/// rootful and Podman-machine locations.
///
/// A missing socket is not fatal: the integration simply reports itself
/// unavailable, the same as Docker does when its Engine is stopped.
pub fn resolve_podman_endpoint() -> Result<String> {
    for key in ["CONTAINER_HOST", "PODMAN_HOST"] {
        if let Ok(host) = std::env::var(key) {
            if !host.trim().is_empty() {
                return Ok(host);
            }
        }
    }

    // Rootless Linux sockets live under per-user runtime directories. XDG
    // covers the common case; scanning /run/user catches a shell where XDG
    // was not exported into the app's environment.
    #[cfg(target_os = "linux")]
    if let Ok(entries) = std::fs::read_dir("/run/user") {
        for entry in entries.flatten() {
            let path = entry.path().join("podman").join("podman.sock");
            if path.exists() {
                return Ok(format!("unix://{}", path.to_string_lossy()));
            }
        }
    }

    for path in podman_socket_candidates(
        std::env::var("HOME").ok().as_deref(),
        std::env::var("USERPROFILE").ok().as_deref(),
        std::env::var("XDG_RUNTIME_DIR").ok().as_deref(),
    ) {
        if path.exists() {
            return Ok(format!("unix://{}", path.to_string_lossy()));
        }
    }

    Err(Error::DockerUnavailable(
        "Podman socket not found (set CONTAINER_HOST to its path)".into(),
    ))
}

/// Pure form of the socket search, so the candidate order is testable on any
/// host OS (including macOS CI, where most of these paths do not exist).
pub fn podman_socket_candidates(
    home: Option<&str>,
    profile: Option<&str>,
    xdg_runtime: Option<&str>,
) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut push = |path: PathBuf| {
        if !paths.contains(&path) {
            paths.push(path);
        }
    };
    if let Some(dir) = xdg_runtime.filter(|value| !value.is_empty()) {
        push(PathBuf::from(dir).join("podman").join("podman.sock"));
    }
    push(PathBuf::from("/run/podman/podman.sock"));
    for base in [home, profile].into_iter().flatten().filter(|value| !value.is_empty()) {
        push(
            PathBuf::from(base)
                .join(".local/share/containers/podman/machine/podman.sock"),
        );
    }
    paths
}

/// Resolve the Engine endpoint: `DOCKER_HOST` first, then the platform socket.
pub fn resolve_endpoint(fallback: Option<&Path>) -> Result<String> {
    if let Ok(host) = std::env::var("DOCKER_HOST") {
        if !host.trim().is_empty() {
            return Ok(host);
        }
    }
    Ok(default_endpoint(fallback))
}

/// Endpoint used when `DOCKER_HOST` is unset. Kept pure so it can be tested on
/// every host OS, including from macOS CI.
pub fn default_endpoint(fallback: Option<&Path>) -> String {
    if let Some(path) = fallback {
        let text = path.to_string_lossy();
        if text.starts_with(r"\\.\pipe") {
            return format!("npipe://{}", text);
        }
        return format!("unix://{}", text);
    }
    #[cfg(windows)]
    {
        "npipe:////./pipe/docker_engine".into()
    }
    #[cfg(not(windows))]
    {
        "unix:///var/run/docker.sock".into()
    }
}

/// Normalize an `npipe://` payload to the Win32 named-pipe path form. Docker's
/// own `DOCKER_HOST` uses `npipe:////./pipe/docker_engine`; accepting both
/// forward- and back-slash spellings keeps hand-written values working too.
pub fn named_pipe_path(endpoint: &str) -> String {
    let path = endpoint.trim().replace('/', "\\");
    if path.starts_with(r"\\.\") {
        path
    } else {
        format!(r"\\.\{}", path.trim_start_matches('\\'))
    }
}

fn connect(endpoint: &str) -> Result<Stream> {
    if let Some(rest) = endpoint.strip_prefix("tcp://") {
        let stream = TcpStream::connect(rest)?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        return Ok(Stream::Tcp(stream));
    }
    if let Some(path) = endpoint.strip_prefix("unix://") {
        return connect_unix(path);
    }
    if let Some(rest) = endpoint.strip_prefix("npipe://") {
        return connect_pipe(named_pipe_path(rest));
    }
    #[cfg(unix)]
    if endpoint.starts_with('/') {
        return connect_unix(endpoint);
    }
    Err(Error::DockerUnavailable(format!("Unsupported DOCKER_HOST '{endpoint}'")))
}

#[cfg(unix)]
fn connect_unix(path: &str) -> Result<Stream> {
    let stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    Ok(Stream::Unix(stream))
}

#[cfg(not(unix))]
fn connect_unix(path: &str) -> Result<Stream> {
    Err(Error::DockerUnavailable(format!(
        "Unix socket '{path}' is not available on this platform"
    )))
}

#[cfg(windows)]
fn connect_pipe(path: String) -> Result<Stream> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .map_err(|err| Error::DockerUnavailable(format!("Cannot open '{path}': {err}")))?;
    Ok(Stream::Pipe(file))
}

#[cfg(not(windows))]
fn connect_pipe(path: String) -> Result<Stream> {
    Err(Error::DockerUnavailable(format!(
        "Named pipe '{path}' is not available on this platform"
    )))
}

/// Percent-encode a value for a URL query string. Engine prune filters are
/// JSON objects and must be encoded as a single `filters=` value.
/// Versioned native libpod base. Podman's Docker-compatible endpoints live at
/// the root; native pod endpoints are namespaced under this path.
pub const LIBPOD_BASE: &str = "/v4.0.0/libpod";

/// Build a native libpod path from an endpoint-relative path (`/pods/json`).
pub fn libpod_path(path: &str) -> String {
    format!("{LIBPOD_BASE}{path}")
}

pub fn query_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// Perform an HTTP/1.1 request and return `(status, body)`.
///
/// Idempotent GETs are retried once on a transient transport failure (busy
/// Engine socket, connection reset, timeout). Without this, a single hiccup
/// during the 2-second poll can drop every container row for a whole cycle.
/// POSTs are never retried: stop/restart/prune are not idempotent.
pub fn request(method: &str, path: &str, endpoint: &str, body: Option<&str>) -> Result<(u16, String)> {
    let attempts = if method.eq_ignore_ascii_case("GET") { 2 } else { 1 };
    let mut last_error = None;
    for attempt in 0..attempts {
        match request_once(method, path, endpoint, body) {
            Ok(response) => return Ok(response),
            Err(error) => {
                if attempt + 1 == attempts {
                    return Err(error);
                }
                last_error = Some(error);
                std::thread::sleep(Duration::from_millis(120));
            }
        }
    }
    Err(last_error.unwrap_or_else(|| Error::DockerUnavailable("request failed".into())))
}

fn request_once(method: &str, path: &str, endpoint: &str, body: Option<&str>) -> Result<(u16, String)> {
    let mut stream = connect(endpoint)?;
    let payload = body.unwrap_or("");
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: docker\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{payload}",
        payload.len()
    );
    stream.write_all(request.as_bytes())?;
    stream.flush()?;

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw)?;
    let text = String::from_utf8_lossy(&raw);
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| Error::DockerUnavailable("Malformed Engine response".into()))?;
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);
    let body = if head.to_ascii_lowercase().contains("transfer-encoding: chunked") {
        decode_chunked(body)
    } else {
        body.to_string()
    };
    Ok((status, body))
}

fn decode_chunked(body: &str) -> String {
    let mut out = String::new();
    let mut rest = body;
    loop {
        let Some((size_line, after_size)) = rest.split_once("\r\n") else { break };
        let size = usize::from_str_radix(size_line.trim().split(';').next().unwrap_or("0"), 16).unwrap_or(0);
        if size == 0 {
            break;
        }
        if after_size.len() < size {
            break;
        }
        out.push_str(&after_size[..size]);
        rest = &after_size[size..];
        if let Some(stripped) = rest.strip_prefix("\r\n") {
            rest = stripped;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_docker_host_named_pipe_spellings() {
        assert_eq!(
            named_pipe_path("//./pipe/docker_engine"),
            r"\\.\pipe\docker_engine"
        );
        assert_eq!(
            named_pipe_path(r"\\.\pipe\docker_engine"),
            r"\\.\pipe\docker_engine"
        );
        assert_eq!(
            named_pipe_path("pipe/docker_engine"),
            r"\\.\pipe\docker_engine"
        );
    }

    #[test]
    fn decodes_chunked_engine_responses() {
        assert_eq!(decode_chunked("5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n"), "hello world");
        assert_eq!(decode_chunked("not chunked"), "");
    }

    #[test]
    fn escapes_json_filter_values_for_query_strings() {
        let encoded = query_escape(r#"{"until":["24h"]}"#);
        assert_eq!(encoded, "%7B%22until%22%3A%5B%2224h%22%5D%7D");
        assert_eq!(query_escape("a b/c"), "a%20b%2Fc");
    }

    #[test]
    fn engine_metadata_drives_ids_icons_and_actions() {
        assert_eq!(Engine::Docker.id(), "docker");
        assert_eq!(Engine::Podman.id(), "podman");
        assert_eq!(Engine::Podman.display_name(), "Podman");
        assert_eq!(Engine::Podman.icon(), "podman");
        assert_eq!(Engine::Docker.env_var(), "DOCKER_HOST");
        assert_eq!(Engine::Podman.env_var(), "CONTAINER_HOST");
    }

    #[test]
    fn podman_socket_candidates_cover_rootless_rootful_and_machine() {
        let paths = podman_socket_candidates(
            Some("/Users/me"),
            Some(r"C:\Users\me"),
            Some("/run/user/501"),
        );
        assert_eq!(paths[0], PathBuf::from("/run/user/501/podman/podman.sock"));
        assert_eq!(paths[1], PathBuf::from("/run/podman/podman.sock"));
        assert!(paths.contains(&PathBuf::from(
            "/Users/me/.local/share/containers/podman/machine/podman.sock"
        )));
        assert!(paths.contains(&PathBuf::from(
            r"C:\Users\me/.local/share/containers/podman/machine/podman.sock"
        )));
        // Duplicate HOME / USERPROFILE values must not create duplicate probes.
        let deduped = podman_socket_candidates(Some("/home/me"), Some("/home/me"), None);
        assert_eq!(deduped.len(), 2);
    }
}
