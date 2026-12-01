//! macOS implementation of the `Platform` trait.
//!
//! Every OS-specific command lives here: `lsof`, `ps`, `kill`. The rest of the
//! app only sees normalized `Socket` / `ProcessInfo` values.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use devvisor_core::error::{Error, Result};
use devvisor_core::traits::Platform;
use devvisor_core::types::{Connection, ProcessInfo, Socket, StopPolicy, SystemMetrics};
use devvisor_core::actions::is_allowed_runtime;

pub struct MacosPlatform;

impl Platform for MacosPlatform {
    fn id(&self) -> &'static str {
        "macos"
    }

    fn listen_sockets(&self) -> Result<Vec<Socket>> {
        let output = Command::new("lsof")
            .args(["-nP", "-iTCP", "-sTCP:LISTEN", "-Fn"])
            .output()?;
        if !output.status.success() {
            return Ok(Vec::new());
        }
        let text = String::from_utf8_lossy(&output.stdout);
        Ok(parse_lsof(&text))
    }

    fn outbound_connections(&self) -> Result<Vec<Connection>> {
        let output = Command::new("lsof")
            .args(["-nP", "-iTCP", "-sTCP:ESTABLISHED", "-Fn"])
            .output()?;
        if !output.status.success() {
            return Ok(Vec::new());
        }
        let text = String::from_utf8_lossy(&output.stdout);
        Ok(parse_established(&text))
    }

    fn process(&self, pid: u32) -> Result<ProcessInfo> {
        let mut info = cached_snapshot()
            .into_iter()
            .find(|info| info.pid == pid)
            .ok_or(Error::ProcessNotFound(pid))?;
        // cwd is only needed for the process we are inspecting, so fetch it
        // here rather than spawning one `lsof` per process in the batch.
        info.cwd = cwd_for_pid(pid).unwrap_or_default();
        Ok(info)
    }

    fn descendants(&self, pid: u32) -> Vec<u32> {
        let snapshot = cached_snapshot();
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        for info in &snapshot {
            children.entry(info.ppid).or_default().push(info.pid);
        }
        collect_descendants(pid, &children)
    }

    fn terminate_tree(&self, pid: u32, policy: &StopPolicy) -> Result<()> {
        let mut order = terminal_order(pid, policy);
        if order.is_empty() {
            order.push(pid);
        }

        for target in &order {
            let _ = Command::new("/bin/kill").arg("-TERM").arg(target.to_string()).status();
        }

        if policy.kill_after_grace && policy.grace_secs > 0 {
            std::thread::sleep(Duration::from_secs(policy.grace_secs));
            for target in &order {
                if is_alive(*target) {
                    let _ = Command::new("/bin/kill").arg("-KILL").arg(target.to_string()).status();
                }
            }
        }

        Ok(())
    }

    fn docker_endpoint(&self) -> Option<PathBuf> {
        let candidates = [
            "/var/run/docker.sock",
            "/run/docker.sock",
        ];
        for candidate in candidates {
            let path = PathBuf::from(candidate);
            if path.exists() {
                return Some(path);
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            let desktop = PathBuf::from(home).join(".docker/run/docker.sock");
            if desktop.exists() {
                return Some(desktop);
            }
        }
        None
    }

    fn system_metrics(&self) -> Result<SystemMetrics> {
        let mut metrics = SystemMetrics::default();

        // Total physical memory.
        let total = Command::new("sysctl")
            .args(["-n", "hw.memsize"])
            .output()
            .ok()
            .filter(|output| output.status.success())
            .and_then(|output| {
                String::from_utf8_lossy(&output.stdout).trim().parse::<u64>().ok()
            })
            .unwrap_or(0);

        // Page counters: free + inactive approximates memory available to apps.
        let vm = Command::new("vm_stat")
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
            .unwrap_or_default();
        let (page_size, free_pages, inactive_pages) = parse_vm_stat(&vm);
        if total > 0 && page_size > 0 {
            let free = free_pages.saturating_mul(page_size);
            let inactive = inactive_pages.saturating_mul(page_size);
            let available = (free + inactive).min(total);
            metrics.memory_total_bytes = total;
            metrics.memory_free_bytes = available;
            metrics.memory_used_bytes = total.saturating_sub(available);
        }

        // Prefer the writable data volume; older macOS has no such mount.
        let mut df_text = String::new();
        for mount in ["/System/Volumes/Data", "/"] {
            if let Ok(output) = Command::new("df").args(["-k", mount]).output() {
                if output.status.success() {
                    df_text = String::from_utf8_lossy(&output.stdout).into_owned();
                    break;
                }
            }
        }
        if let Some((size, used, free)) = parse_df(&df_text) {
            metrics.disk_total_bytes = size;
            metrics.disk_used_bytes = used;
            metrics.disk_free_bytes = free;
        }

        metrics.available = metrics.memory_total_bytes > 0 || metrics.disk_total_bytes > 0;
        if !metrics.available {
            metrics.message = Some("System metrics unavailable".into());
        }
        Ok(metrics)
    }
}

/// Extract `(page size, free pages, inactive pages)` from `vm_stat` output.
/// Counters end with a period, e.g. `Pages free:  15575.`.
pub fn parse_vm_stat(text: &str) -> (u64, u64, u64) {
    fn pages(text: &str, label: &str) -> u64 {
        text.lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                if name.trim() != label {
                    return None;
                }
                value.trim().trim_end_matches('.').parse::<u64>().ok()
            })
            .unwrap_or(0)
    }

    let page_size = text
        .lines()
        .find_map(|line| {
            let (_, rest) = line.split_once("page size of ")?;
            let (value, _) = rest.split_once(" bytes")?;
            value.trim().parse::<u64>().ok()
        })
        .unwrap_or(0);

    (page_size, pages(text, "Pages free"), pages(text, "Pages inactive"))
}

/// Parse the first data row of `df -k` into `(total, used, free)` bytes.
pub fn parse_df(text: &str) -> Option<(u64, u64, u64)> {
    for line in text.lines().skip(1) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 4 {
            continue;
        }
        let (Ok(size), Ok(used), Ok(free)) = (
            fields[1].parse::<u64>(),
            fields[2].parse::<u64>(),
            fields[3].parse::<u64>(),
        ) else {
            continue;
        };
        return Some((size * 1024, used * 1024, free * 1024));
    }
    None
}

/// `lsof -Fn` emits records made of `p<pid>`, `f<fd>`, `n<name>` lines.
pub fn parse_lsof(text: &str) -> Vec<Socket> {
    let mut sockets = Vec::new();
    let mut current_pid: Option<u32> = None;

    for line in text.lines() {
        if let Some(pid) = line.strip_prefix('p') {
            current_pid = pid.parse().ok();
            continue;
        }
        if let Some(name) = line.strip_prefix('n') {
            let Some(pid) = current_pid else { continue };
            if pid < 1000 {
                continue;
            }
            let addr = name.split("->").next().unwrap_or(name);
            let Some((host, port)) = addr.rsplit_once(':') else { continue };
            let Ok(port) = port.parse::<u16>() else { continue };

            let ipv6 = host.starts_with('[');
            let bare = host.trim_matches(['[', ']']);
            // Collapse wildcard/loopback spellings so IPv4 and IPv6 records
            // for one listener share a pair id.
            let normalized = match bare {
                "*" | "::" | "" => "*",
                "::1" | "127.0.0.1" | "localhost" => "localhost",
                other => other,
            };
            let pair_id = format!("{normalized}:{port}");
            sockets.push(Socket {
                port,
                addr: normalized.to_string(),
                pid,
                ipv6,
                pair_id,
            });
        }
    }
    sockets
}

/// Parse `lsof -Fn` output for established TCP connections. `lsof` prints
/// `n<local>-><remote>`; the remote port is what we match against published
/// container ports, so only loopback remotes are kept.
pub fn parse_established(text: &str) -> Vec<Connection> {
    let mut connections = Vec::new();
    let mut current_pid: Option<u32> = None;

    for line in text.lines() {
        if let Some(pid) = line.strip_prefix('p') {
            current_pid = pid.parse().ok();
            continue;
        }
        if let Some(name) = line.strip_prefix('n') {
            let Some(pid) = current_pid else { continue };
            if pid < 1000 {
                continue;
            }
            let (local, remote) = match name.split_once("->") {
                Some(pair) => pair,
                None => continue, // unconnected socket
            };
            let Some((_, local_port)) = local.rsplit_once(':') else { continue };
            let Some((remote_host, remote_port)) = remote.rsplit_once(':') else { continue };
            let (Ok(local_port), Ok(remote_port)) =
                (local_port.parse::<u16>(), remote_port.parse::<u16>())
            else {
                continue;
            };
            let bare = remote_host.trim_matches(['[', ']']);
            let remote_addr = match bare {
                "127.0.0.1" | "::1" | "localhost" => "localhost".to_string(),
                other => other.to_string(),
            };
            connections.push(Connection {
                pid,
                local_port,
                remote_port,
                remote_addr,
            });
        }
    }
    connections
}

/// Cache the batched `ps` snapshot briefly: a single scan asks for processes
/// and the parent map many times, and re-parsing `ps` for each is wasteful.
fn cached_snapshot() -> Vec<ProcessInfo> {
    static CACHE: OnceLock<Mutex<Option<(Instant, Vec<ProcessInfo>)>>> = OnceLock::new();
    let mutex = CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = mutex.lock().unwrap();
    if let Some((instant, snapshot)) = guard.as_ref() {
        if instant.elapsed() < Duration::from_millis(500) {
            return snapshot.clone();
        }
    }
    let fresh = process_snapshot();
    *guard = Some((Instant::now(), fresh.clone()));
    fresh
}

/// One batched `ps` call is the source for process metadata and the parent map
/// used by `descendants`. cwd is filled lazily by `process()`.
pub fn process_snapshot() -> Vec<ProcessInfo> {
    let output = Command::new("ps")
        .args(["-Ao", "user,pid,ppid,pgid,%cpu,rss,etime,command"])
        .output();
    let Ok(output) = output else { return Vec::new() };
    if !output.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines().skip(1).filter_map(parse_ps_line).collect()
}

/// Parse one line of `ps -Ao user,pid,ppid,pgid,%cpu,rss,etime,command`.
pub fn parse_ps_line(line: &str) -> Option<ProcessInfo> {
    // `ps` column-pads with runs of spaces, so `splitn` would spend its budget
    // on empty fields. Split on all whitespace and rejoin the command from
    // column 8 onward.
    let fields: Vec<&str> = line.split_whitespace().collect();
    if fields.len() < 8 {
        return None;
    }
    let command = fields[7..].join(" ");
    let (Ok(pid), Ok(ppid), Ok(pgid)) = (
        fields[1].parse::<u32>(),
        fields[2].parse::<u32>(),
        fields[3].parse::<u32>(),
    ) else {
        return None;
    };
    let uptime = parse_etime(fields[6]);
    let started = SystemTime::now()
        .checked_sub(uptime)
        .unwrap_or_else(SystemTime::now);

    Some(ProcessInfo {
        pid,
        ppid,
        pgid,
        cmdline: split_command(&command),
        cwd: PathBuf::new(),
        started,
        cpu_pct: fields[4].parse().unwrap_or(0.0),
        mem_bytes: fields[5].parse::<u64>().unwrap_or(0) * 1024,
        user: fields[0].to_string(),
    })
}

fn cwd_for_pid(pid: u32) -> Option<PathBuf> {
    let output = Command::new("lsof")
        .args(["-a", "-p", &pid.to_string(), "-d", "cwd", "-Fn"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .find_map(|line| line.strip_prefix('n'))
        .map(PathBuf::from)
}

/// Split a `ps` command string while keeping quoted arguments together.
pub fn split_command(command: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut has_token = false;

    for ch in command.chars() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            None => match ch {
                '\'' | '"' => {
                    quote = Some(ch);
                    has_token = true;
                }
                c if c.is_whitespace() => {
                    if has_token {
                        result.push(std::mem::take(&mut current));
                        has_token = false;
                    }
                }
                c => {
                    current.push(c);
                    has_token = true;
                }
            },
        }
    }
    if has_token {
        result.push(current);
    }
    result
}

/// Parse `ps` elapsed time: `ss`, `mm:ss`, `hh:mm:ss` or `dd-hh:mm:ss`.
pub fn parse_etime(value: &str) -> Duration {
    let value = value.trim();
    let (days, rest) = match value.split_once('-') {
        Some((d, r)) => (d.parse::<u64>().unwrap_or(0), r),
        None => (0, value),
    };
    let parts: Vec<u64> = rest.split(':').map(|p| p.parse().unwrap_or(0)).collect();
    let seconds = match parts.as_slice() {
        [s] => *s,
        [m, s] => m * 60 + s,
        [h, m, s] => h * 3600 + m * 60 + s,
        _ => 0,
    };
    Duration::from_secs(days * 86400 + seconds)
}

fn collect_descendants(root: u32, children: &HashMap<u32, Vec<u32>>) -> Vec<u32> {
    let mut result = Vec::new();
    let mut queue: VecDeque<u32> = VecDeque::new();
    queue.push_back(root);
    let mut visited = HashSet::new();
    while let Some(parent) = queue.pop_front() {
        if let Some(kids) = children.get(&parent) {
            for kid in kids {
                if visited.insert(*kid) {
                    result.push(*kid);
                    queue.push_back(*kid);
                }
            }
        }
    }
    result
}

/// Deepest-first: workers before the port holder, so a parent cannot respawn
/// a child that was just killed. Optionally include an allowed parent.
fn terminal_order(pid: u32, policy: &StopPolicy) -> Vec<u32> {
    let descendants = collect_descendants_rooted(pid);
    let mut order: Vec<u32> = descendants.iter().rev().copied().collect();
    order.push(pid);

    if policy.stop_parent {
        if let Some(info) = cached_snapshot().into_iter().find(|info| info.pid == pid) {
            if info.ppid >= 1000 {
                let parent_exe = info
                    .cmdline
                    .first()
                    .map(|s| s.rsplit('/').next().unwrap_or(s))
                    .unwrap_or("");
                if is_allowed_runtime(parent_exe) {
                    order.insert(0, info.ppid);
                }
            }
        }
    }
    order
}

fn collect_descendants_rooted(pid: u32) -> Vec<u32> {
    MacosPlatform.descendants(pid)
}

fn is_alive(pid: u32) -> bool {
    Command::new("/bin/kill")
        .arg("-0")
        .arg(pid.to_string())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lsof_records_and_collapses_pairs() {
        let text = "p4242\nf12\nn*:3000\np4242\nf13\nn[::]:3000\n";
        let sockets = parse_lsof(text);
        assert_eq!(sockets.len(), 2);
        assert_eq!(sockets[0].port, 3000);
        assert!(sockets[1].ipv6);
        assert_eq!(sockets[0].pair_id, sockets[1].pair_id);
    }

    #[test]
    fn parses_established_connections() {
        let text = "p4242\nf12\nn127.0.0.1:52144->127.0.0.1:5432\np4242\nf13\nn[::1]:52145->[::1]:6379\np99\nf1\nn127.0.0.1:80->1.2.3.4:443\n";
        let connections = parse_established(text);
        assert_eq!(connections.len(), 2);
        assert_eq!(connections[0].pid, 4242);
        assert_eq!(connections[0].remote_port, 5432);
        assert_eq!(connections[0].remote_addr, "localhost");
        assert_eq!(connections[1].remote_port, 6379);
        assert_eq!(connections[1].remote_addr, "localhost");
    }

    #[test]
    fn parses_etime_variants() {
        assert_eq!(parse_etime("42").as_secs(), 42);
        assert_eq!(parse_etime("03:20").as_secs(), 200);
        assert_eq!(parse_etime("01:02:03").as_secs(), 3723);
        assert_eq!(parse_etime("1-00:00:05").as_secs(), 86405);
    }

    #[test]
    fn parses_column_padded_ps_line() {
        let line = "eric             19335 34025 19335   0.3  33296       00:30 node -e require('http').listen(3999)";
        let info = parse_ps_line(line).expect("padded ps line should parse");
        assert_eq!(info.pid, 19335);
        assert_eq!(info.ppid, 34025);
        assert_eq!(info.pgid, 19335);
        assert_eq!(info.user, "eric");
        assert_eq!(info.cmdline.first().map(String::as_str), Some("node"));
        assert!(info.cmdline.join(" ").contains("3999"));
    }

    #[test]
    fn splits_quoted_commands() {
        let cmd = r#"node /app/node_modules/.bin/next dev --port "3000""#;
        assert_eq!(
            split_command(cmd),
            vec!["node", "/app/node_modules/.bin/next", "dev", "--port", "3000"]
        );
    }

    #[test]
    fn parses_vm_stat_counters() {
        let text = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\n\
                    Pages free:                               15575.\n\
                    Pages active:                            201569.\n\
                    Pages inactive:                          197365.\n";
        assert_eq!(parse_vm_stat(text), (16384, 15575, 197365));
    }

    #[test]
    fn parses_df_row_into_bytes() {
        let text = "Filesystem   1024-blocks      Used Available Capacity iused     ifree %iused  Mounted on\n\
                    /dev/disk3s5   239362496 201554072  11498876    95% 2809278 114988760    2%   /System/Volumes/Data\n";
        let parsed = parse_df(text).expect("df row should parse");
        assert_eq!(parsed.0, 239362496 * 1024);
        assert_eq!(parsed.1, 201554072 * 1024);
        assert_eq!(parsed.2, 11498876 * 1024);
    }
}
