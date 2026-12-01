//! Linux implementation of the `Platform` trait.
//!
//! Everything OS-specific lives here: `/proc` text files and `kill`. The rest
//! of the app only sees normalized `Socket` / `ProcessInfo` values. All parsing
//! is done by pure functions so the fixtures below run on any host, including
//! macOS where `/proc` does not exist.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, SystemTime};

use devvisor_core::actions::is_allowed_runtime;
use devvisor_core::error::{Error, Result};
use devvisor_core::traits::Platform;
use devvisor_core::types::{Connection, ProcessInfo, Socket, StopPolicy, SystemMetrics};

/// Kernel clock ticks per second. `/proc/<pid>/stat` records `starttime` in
/// ticks; Linux exposes `CLK_TCK` as 100 on every supported architecture, so
/// we assume 100 here rather than shelling out to `getconf CLK_TCK`.
const CLK_TCK: u64 = 100;

pub struct LinuxPlatform;

impl Platform for LinuxPlatform {
    fn id(&self) -> &'static str {
        "linux"
    }

    fn listen_sockets(&self) -> Result<Vec<Socket>> {
        let inodes = inode_pid_map(self.min_pid());
        let mut sockets = Vec::new();
        if let Ok(text) = fs::read_to_string("/proc/net/tcp") {
            sockets.extend(parse_listen_sockets(&text, false, &inodes, self.min_pid()));
        }
        if let Ok(text) = fs::read_to_string("/proc/net/tcp6") {
            sockets.extend(parse_listen_sockets(&text, true, &inodes, self.min_pid()));
        }
        Ok(sockets)
    }

    fn outbound_connections(&self) -> Result<Vec<Connection>> {
        let inodes = inode_pid_map(self.min_pid());
        let mut connections = Vec::new();
        if let Ok(text) = fs::read_to_string("/proc/net/tcp") {
            connections.extend(parse_outbound_connections(&text, false, &inodes, self.min_pid()));
        }
        if let Ok(text) = fs::read_to_string("/proc/net/tcp6") {
            connections.extend(parse_outbound_connections(&text, true, &inodes, self.min_pid()));
        }
        Ok(connections)
    }

    fn process(&self, pid: u32) -> Result<ProcessInfo> {
        let stat = fs::read_to_string(format!("/proc/{pid}/stat"))
            .map_err(|_| Error::ProcessNotFound(pid))?;
        let (ppid, pgid, start_ticks) = parse_stat(&stat).ok_or(Error::ProcessNotFound(pid))?;

        let cmdline = fs::read_to_string(format!("/proc/{pid}/cmdline"))
            .map(|text| parse_cmdline(&text))
            .unwrap_or_default();
        let cwd = fs::read_link(format!("/proc/{pid}/cwd")).unwrap_or_default();

        let status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        let uid = parse_uid(&status);
        let mem_bytes = parse_vmrss_bytes(&status);
        let user = uid
            .and_then(resolve_user)
            .unwrap_or_else(|| uid.map(|u| u.to_string()).unwrap_or_default());

        // Wall-clock boot time plus the process start offset expressed in ticks.
        let btime = fs::read_to_string("/proc/stat")
            .ok()
            .and_then(|text| parse_btime(&text))
            .unwrap_or(0);
        let started = SystemTime::UNIX_EPOCH
            + Duration::from_secs(btime.saturating_add(start_ticks / CLK_TCK));

        Ok(ProcessInfo {
            pid,
            ppid,
            pgid,
            cmdline,
            cwd,
            started,
            cpu_pct: 0.0,
            mem_bytes,
            user,
        })
    }

    fn descendants(&self, pid: u32) -> Vec<u32> {
        collect_descendants(pid, &children_map())
    }

    fn terminate_tree(&self, pid: u32, policy: &StopPolicy) -> Result<()> {
        let mut order = terminal_order(self, pid, policy);
        if order.is_empty() {
            order.push(pid);
        }

        for target in &order {
            if *target < self.min_pid() {
                continue;
            }
            let _ = Command::new("kill").arg("-TERM").arg(target.to_string()).status();
        }

        if policy.kill_after_grace {
            std::thread::sleep(Duration::from_secs(policy.grace_secs));
            for target in &order {
                if *target < self.min_pid() {
                    continue;
                }
                if is_alive(*target) {
                    let _ = Command::new("kill").arg("-KILL").arg(target.to_string()).status();
                }
            }
        }

        Ok(())
    }

    fn docker_endpoint(&self) -> Option<PathBuf> {
        let mut candidates = vec![
            PathBuf::from("/var/run/docker.sock"),
            PathBuf::from("/run/docker.sock"),
        ];
        if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
            if !dir.is_empty() {
                candidates.push(PathBuf::from(dir).join("docker.sock"));
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            candidates.push(PathBuf::from(home).join(".docker/run/docker.sock"));
        }
        candidates.into_iter().find(|path| path.exists())
    }

    fn system_metrics(&self) -> Result<SystemMetrics> {
        let mut metrics = SystemMetrics::default();

        let meminfo = fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let (total_kb, available_kb) = parse_meminfo(&meminfo);
        if total_kb > 0 {
            metrics.memory_total_bytes = total_kb * 1024;
            metrics.memory_free_bytes = available_kb * 1024;
            metrics.memory_used_bytes = total_kb.saturating_sub(available_kb) * 1024;
        }

        let df_text = Command::new("df")
            .args(["-k", "/"])
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
            .unwrap_or_default();
        if let Some((total, used, free)) = parse_df(&df_text) {
            metrics.disk_total_bytes = total;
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

// ---------------------------------------------------------------------------
// /proc/net/tcp{,6} parsers
// ---------------------------------------------------------------------------

/// Map socket inodes to owning pids by walking `/proc/<pid>/fd/*` symlinks.
fn inode_pid_map(min_pid: u32) -> HashMap<u64, u32> {
    let mut map = HashMap::new();
    let Ok(procs) = fs::read_dir("/proc") else {
        return map;
    };
    for entry in procs.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        if pid < min_pid {
            continue;
        }
        let Ok(fds) = fs::read_dir(format!("/proc/{pid}/fd")) else {
            continue;
        };
        for fd in fds.flatten() {
            let Ok(target) = fs::read_link(fd.path()) else {
                continue;
            };
            let target = target.to_string_lossy();
            if let Some(inode) = target
                .strip_prefix("socket:[")
                .and_then(|rest| rest.strip_suffix(']'))
                .and_then(|value| value.parse::<u64>().ok())
            {
                map.insert(inode, pid);
            }
        }
    }
    map
}

/// Split an `/proc/net/tcp` address field (`HEX_IP:HEX_PORT`) into its parts.
fn split_hex_addr(field: &str) -> Option<(&str, u16)> {
    let (ip, port) = field.rsplit_once(':')?;
    let port = u16::from_str_radix(port, 16).ok()?;
    Some((ip, port))
}

/// Decode a little-endian hex IPv4 address from `/proc/net/tcp`.
fn decode_ipv4(hex: &str) -> String {
    let Some(bytes) = parse_hex_bytes(hex) else {
        return hex.to_string();
    };
    if bytes.len() != 4 {
        return hex.to_string();
    }
    format!("{}.{}.{}.{}", bytes[3], bytes[2], bytes[1], bytes[0])
}

/// Decode a hex IPv6 address from `/proc/net/tcp6`. The kernel prints four
/// 32-bit words, each byte-swapped, so reverse every group of four bytes before
/// formatting with standard zero compression.
fn decode_ipv6(hex: &str) -> String {
    let Some(raw) = parse_hex_bytes(hex) else {
        return hex.to_string();
    };
    if raw.len() != 16 {
        return hex.to_string();
    }
    let mut bytes = [0u8; 16];
    for group in 0..4 {
        for i in 0..4 {
            bytes[group * 4 + i] = raw[group * 4 + (3 - i)];
        }
    }
    let mut words = [0u16; 8];
    for i in 0..8 {
        words[i] = u16::from_be_bytes([bytes[i * 2], bytes[i * 2 + 1]]);
    }

    let mut best_start = None;
    let mut best_len = 0;
    let mut i = 0;
    while i < 8 {
        if words[i] == 0 {
            let start = i;
            while i < 8 && words[i] == 0 {
                i += 1;
            }
            if i - start > best_len {
                best_len = i - start;
                best_start = Some(start);
            }
        } else {
            i += 1;
        }
    }
    let compress = if best_len >= 2 { best_start } else { None };

    let mut out = String::new();
    let mut i = 0;
    while i < 8 {
        if compress == Some(i) {
            out.push_str("::");
            i += best_len;
            if i == 8 {
                break;
            }
        } else {
            if !out.is_empty() && !out.ends_with(':') {
                out.push(':');
            }
            out.push_str(&format!("{:x}", words[i]));
            i += 1;
        }
    }
    out
}

fn parse_hex_bytes(hex: &str) -> Option<Vec<u8>> {
    if hex.len() % 2 != 0 {
        return None;
    }
    hex.as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

/// Collapse wildcard and loopback spellings the same way macOS `parse_lsof`
/// does, so IPv4 and IPv6 records for one listener share a `pair_id`.
fn normalize_text_addr(addr: &str) -> &str {
    match addr {
        "*" | "::" | "0.0.0.0" | "" => "*",
        "::1" | "127.0.0.1" | "localhost" => "localhost",
        other => other,
    }
}

/// Normalize a raw `/proc/net/tcp{,6}` hex address into a comparable host.
pub fn normalize_hex_addr(hex: &str, ipv6: bool) -> String {
    let decoded = if ipv6 { decode_ipv6(hex) } else { decode_ipv4(hex) };
    normalize_text_addr(&decoded).to_string()
}

/// Parse LISTEN (`0A`) rows of `/proc/net/tcp` or `/proc/net/tcp6`.
pub fn parse_listen_sockets(
    text: &str,
    ipv6: bool,
    inode_pids: &HashMap<u64, u32>,
    min_pid: u32,
) -> Vec<Socket> {
    let mut sockets = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 10 || !fields[3].eq_ignore_ascii_case("0A") {
            continue;
        }
        let Some((ip, port)) = split_hex_addr(fields[1]) else {
            continue;
        };
        let Ok(inode) = fields[9].parse::<u64>() else {
            continue;
        };
        let Some(&pid) = inode_pids.get(&inode) else {
            continue;
        };
        if pid < min_pid {
            continue;
        }
        let addr = normalize_hex_addr(ip, ipv6);
        let pair_id = format!("{addr}:{port}");
        sockets.push(Socket { port, addr, pid, ipv6, pair_id });
    }
    sockets
}

/// Parse ESTABLISHED (`01`) rows, keeping only loopback remotes (the ones a
/// host dev server uses to talk to local containers).
pub fn parse_outbound_connections(
    text: &str,
    ipv6: bool,
    inode_pids: &HashMap<u64, u32>,
    min_pid: u32,
) -> Vec<Connection> {
    let mut connections = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 10 || !fields[3].eq_ignore_ascii_case("01") {
            continue;
        }
        let Some((_, local_port)) = split_hex_addr(fields[1]) else {
            continue;
        };
        let Some((remote_ip, remote_port)) = split_hex_addr(fields[2]) else {
            continue;
        };
        if normalize_hex_addr(remote_ip, ipv6) != "localhost" {
            continue;
        }
        let Ok(inode) = fields[9].parse::<u64>() else {
            continue;
        };
        let Some(&pid) = inode_pids.get(&inode) else {
            continue;
        };
        if pid < min_pid {
            continue;
        }
        connections.push(Connection {
            pid,
            local_port,
            remote_port,
            remote_addr: "localhost".into(),
        });
    }
    connections
}

// ---------------------------------------------------------------------------
// /proc/<pid> parsers
// ---------------------------------------------------------------------------

/// Parse `(ppid, pgid, starttime_ticks)` from `/proc/<pid>/stat`. The `comm`
/// field is parenthesized and may itself contain spaces and parentheses, so we
/// parse only the tokens after the final `)`. There, ppid/pgid are fields 4/5
/// and `starttime` is field 22 (indices 1, 2 and 19 after `state`).
pub fn parse_stat(text: &str) -> Option<(u32, u32, u64)> {
    let close = text.rfind(')')?;
    let fields: Vec<&str> = text[close + 1..].split_whitespace().collect();
    if fields.len() < 20 {
        return None;
    }
    Some((
        fields[1].parse().ok()?,
        fields[2].parse().ok()?,
        fields[19].parse().ok()?,
    ))
}

/// `/proc/<pid>/cmdline` is a NUL-separated argv list, with a possible
/// trailing NUL. argv[0] may be an absolute path.
pub fn parse_cmdline(text: &str) -> Vec<String> {
    text.split('\0')
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

/// Real user id is the first number of the `Uid:` line in `/proc/<pid>/status`.
pub fn parse_uid(text: &str) -> Option<u32> {
    text.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if name.trim() != "Uid" {
            return None;
        }
        value.split_whitespace().next()?.parse().ok()
    })
}

/// `VmRSS` is reported in kB; convert to bytes (0 when absent).
pub fn parse_vmrss_bytes(text: &str) -> u64 {
    text.lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            if name.trim() != "VmRSS" {
                return None;
            }
            value.split_whitespace().next()?.parse::<u64>().ok()
        })
        .map(|kb| kb * 1024)
        .unwrap_or(0)
}

/// Resolve a uid to an account name through `/etc/passwd` (`name:x:uid:...`).
pub fn parse_passwd(text: &str, uid: u32) -> Option<String> {
    text.lines().find_map(|line| {
        let mut fields = line.split(':');
        let name = fields.next()?;
        let _password = fields.next()?;
        let candidate: u32 = fields.next()?.parse().ok()?;
        (candidate == uid).then(|| name.to_string())
    })
}

fn resolve_user(uid: u32) -> Option<String> {
    parse_passwd(&fs::read_to_string("/etc/passwd").ok()?, uid)
}

/// Boot time in seconds since the epoch from the `btime` line of `/proc/stat`.
pub fn parse_btime(text: &str) -> Option<u64> {
    text.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        if parts.next()? != "btime" {
            return None;
        }
        parts.next()?.parse().ok()
    })
}

/// Build a `parent -> children` map from every `/proc/<pid>/stat`.
fn children_map() -> HashMap<u32, Vec<u32>> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    let Ok(procs) = fs::read_dir("/proc") else {
        return children;
    };
    for entry in procs.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
            continue;
        };
        if let Some((ppid, _, _)) = parse_stat(&stat) {
            children.entry(ppid).or_default().push(pid);
        }
    }
    children
}

/// Breadth-first walk, identical to the macOS implementation.
pub fn collect_descendants(root: u32, children: &HashMap<u32, Vec<u32>>) -> Vec<u32> {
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

/// Deepest-first: workers before the port holder, so a parent cannot respawn a
/// child that was just killed. Optionally prepend an allowed parent.
fn terminal_order(platform: &LinuxPlatform, pid: u32, policy: &StopPolicy) -> Vec<u32> {
    let descendants = platform.descendants(pid);
    let mut order: Vec<u32> = descendants.iter().rev().copied().collect();
    order.push(pid);

    if policy.stop_parent {
        if let Ok(info) = platform.process(pid) {
            if info.ppid >= platform.min_pid() && is_allowed_runtime(info.executable()) {
                order.insert(0, info.ppid);
            }
        }
    }
    order
}

fn is_alive(pid: u32) -> bool {
    Command::new("kill")
        .arg("-0")
        .arg(pid.to_string())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// System metrics parsers
// ---------------------------------------------------------------------------

/// Parse `(MemTotal, MemAvailable)` in kB from `/proc/meminfo`.
pub fn parse_meminfo(text: &str) -> (u64, u64) {
    fn value(text: &str, key: &str) -> u64 {
        text.lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                if name.trim() != key {
                    return None;
                }
                value.split_whitespace().next()?.parse::<u64>().ok()
            })
            .unwrap_or(0)
    }
    (value(text, "MemTotal"), value(text, "MemAvailable"))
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

#[cfg(test)]
mod tests {
    use super::*;

    const TCP: &str = concat!(
        "  sl  local_address rem_address   st tx_queue:rx_queue tr:tm->when retrnsmt   uid  timeout inode\n",
        "   0: 0100007F:0BB8 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 11111 1 0000000000000000 100 0 0 10 0\n",
        "   1: 00000000:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 22222 1 0000000000000000 100 0 0 10 0\n",
        "   2: 0100007F:1F91 0100007F:1234 01 00000000:00000000 00:00000000 00000000  1000        0 33333 1 0000000000000000 100 0 0 10 0\n",
        "   3: 0100007F:1F92 0101A8C0:1235 01 00000000:00000000 00:00000000 00000000  1000        0 66666 1 0000000000000000 100 0 0 10 0\n",
        "   4: 00000000:1F93 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 77777 1 0000000000000000 100 0 0 10 0\n",
    );

    const TCP6: &str = concat!(
        "  sl  local_address                                      rem_address                                      st tx_queue:rx_queue tr:tm->when retrnsmt   uid  timeout inode\n",
        "   0: 00000000000000000000000000000000:1F90 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 44444 1 0000000000000000 100 0 0 10 0\n",
        "   1: 00000000000000000000000001000000:1F91 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 55555 1 0000000000000000 100 0 0 10 0\n",
    );

    fn inode_map() -> HashMap<u64, u32> {
        [
            (11111, 4242),
            (22222, 4242),
            (33333, 5000),
            (44444, 4242),
            (55555, 4242),
            (66666, 5000),
            (77777, 999),
        ]
        .into_iter()
        .collect()
    }

    #[test]
    fn normalizes_wildcard_and_loopback_hex_addresses() {
        assert_eq!(normalize_hex_addr("00000000", false), "*");
        assert_eq!(normalize_hex_addr("0100007F", false), "localhost");
        assert_eq!(normalize_hex_addr("00000000000000000000000000000000", true), "*");
        assert_eq!(normalize_hex_addr("00000000000000000000000001000000", true), "localhost");
    }

    #[test]
    fn parses_ipv4_listeners_and_skips_low_pids() {
        let sockets = parse_listen_sockets(TCP, false, &inode_map(), 1000);
        assert_eq!(sockets.len(), 2); // low-pid row 4 is skipped
        assert_eq!(sockets[0].port, 3000);
        assert_eq!(sockets[0].addr, "localhost");
        assert_eq!(sockets[0].pair_id, "localhost:3000");
        assert!(!sockets[0].ipv6);
        assert_eq!(sockets[1].port, 8080);
        assert_eq!(sockets[1].addr, "*");
        assert_eq!(sockets[1].pair_id, "*:8080");
    }

    #[test]
    fn parses_ipv6_listeners_and_collapses_pairs() {
        let v6 = parse_listen_sockets(TCP6, true, &inode_map(), 1000);
        assert_eq!(v6.len(), 2);
        assert!(v6[0].ipv6);
        assert_eq!(v6[0].addr, "*");
        assert_eq!(v6[1].addr, "localhost");
        let v4 = parse_listen_sockets(TCP, false, &inode_map(), 1000);
        assert_eq!(v4[1].pair_id, v6[0].pair_id);
    }

    #[test]
    fn outbound_keeps_only_loopback_remotes() {
        let connections = parse_outbound_connections(TCP, false, &inode_map(), 1000);
        assert_eq!(connections.len(), 1); // 192.168.1.1 remote is dropped
        assert_eq!(connections[0].pid, 5000);
        assert_eq!(connections[0].local_port, 8081);
        assert_eq!(connections[0].remote_port, 0x1234);
        assert_eq!(connections[0].remote_addr, "localhost");
    }

    #[test]
    fn parses_stat_with_spaced_and_parenthesized_comm() {
        let stat = "4242 (node) S 1000 1000 1000 0 -1 4194560 12345 0 0 0 100 50 0 0 20 0 2 0 123456 999999 67890";
        assert_eq!(parse_stat(stat), Some((1000, 1000, 123456)));
        let nested = "4243 (my app (worker)) S 4242 4242 4242 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 98765 0 0";
        assert_eq!(parse_stat(nested), Some((4242, 4242, 98765)));
        assert_eq!(parse_stat("not a stat line"), None);
    }

    #[test]
    fn parses_nul_separated_cmdline() {
        let argv = parse_cmdline("node\0/app/server.js\0--port\03000\0");
        assert_eq!(argv, vec!["node", "/app/server.js", "--port", "3000"]);
    }

    #[test]
    fn parses_uid_and_vmrss_from_status() {
        let status = concat!(
            "Name:\tnode\n",
            "State:\tS (sleeping)\n",
            "Uid:\t1000\t1000\t1000\t1000\n",
            "Gid:\t1000\t1000\t1000\t1000\n",
            "VmRSS:\t  24680 kB\n",
            "VmSize:\t  123456 kB\n",
        );
        assert_eq!(parse_uid(status), Some(1000));
        assert_eq!(parse_vmrss_bytes(status), 24680 * 1024);
    }

    #[test]
    fn resolves_uid_through_passwd() {
        let passwd = concat!(
            "root:x:0:0:root:/root:/bin/bash\n",
            "daemon:x:1:1:daemon:/usr/sbin:/usr/sbin/nologin\n",
            "eric:x:1000:1000:Eric:/home/eric:/bin/zsh\n",
            "nobody:x:65534:65534:nobody:/nonexistent:/usr/sbin/nologin\n",
        );
        assert_eq!(parse_passwd(passwd, 1000).as_deref(), Some("eric"));
        assert_eq!(parse_passwd(passwd, 0).as_deref(), Some("root"));
        assert_eq!(parse_passwd(passwd, 9999), None);
    }

    #[test]
    fn computes_started_from_btime_and_ticks() {
        let stat = "cpu  100 200 300 400\nbtime 1600000000\nprocesses 12345\n";
        let btime = parse_btime(stat).expect("btime should parse");
        assert_eq!(btime, 1600000000);
        let started = SystemTime::UNIX_EPOCH + Duration::from_secs(btime + 123456 / CLK_TCK);
        assert_eq!(
            started.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs(),
            1_600_001_234
        );
    }

    #[test]
    fn collects_descendants_breadth_first() {
        let children: HashMap<u32, Vec<u32>> = [
            (1000, vec![2000, 3000]),
            (2000, vec![4000]),
            (4000, vec![5000]),
        ]
        .into_iter()
        .collect();
        assert_eq!(collect_descendants(1000, &children), vec![2000, 3000, 4000, 5000]);
        assert!(collect_descendants(9999, &children).is_empty());
    }

    #[test]
    fn parses_meminfo_kilobytes() {
        let meminfo = concat!(
            "MemTotal:       16384256 kB\n",
            "MemFree:         1234567 kB\n",
            "MemAvailable:    9876543 kB\n",
            "Buffers:          234567 kB\n",
            "Cached:          3456789 kB\n",
            "SwapTotal:             0 kB\n",
        );
        assert_eq!(parse_meminfo(meminfo), (16384256, 9876543));
    }

    #[test]
    fn parses_df_row_into_bytes() {
        let text = "Filesystem     1K-blocks      Used Available Use% Mounted on\n\
                    /dev/sda1      239362496 201554072  11498876  95% /\n";
        let parsed = parse_df(text).expect("df row should parse");
        assert_eq!(parsed.0, 239362496 * 1024);
        assert_eq!(parsed.1, 201554072 * 1024);
        assert_eq!(parsed.2, 11498876 * 1024);
    }
}
