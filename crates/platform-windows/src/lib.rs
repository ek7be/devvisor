//! Windows implementation of the `Platform` trait.
//!
//! Every OS-specific command lives here (PowerShell cmdlets and `taskkill`);
//! all conversion and normalization lives in pure functions below so the
//! behaviour can be unit-tested on any host. The rest of the app only sees
//! normalized `Socket` / `ProcessInfo` values.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use devvisor_core::actions::is_allowed_runtime;
use devvisor_core::error::{Error, Result};
use devvisor_core::traits::Platform;
use devvisor_core::types::{Connection, ProcessInfo, Socket, StopPolicy, SystemMetrics};

/// Windows allocates PIDs differently from Unix. The runtime allowlist in the
/// core is the real safety guard; this floor only keeps the reserved low range
/// out of scans and signal operations.
pub const MIN_PID: u32 = 4;
/// PID 4 is the `System` process on Windows and must never be signalled.
pub const SYSTEM_PID: u32 = 4;

pub struct WindowsPlatform;

impl Platform for WindowsPlatform {
    fn id(&self) -> &'static str {
        "windows"
    }

    fn min_pid(&self) -> u32 {
        MIN_PID
    }

    fn listen_sockets(&self) -> Result<Vec<Socket>> {
        let script = r#"
Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue |
    Select-Object LocalAddress, LocalPort, OwningProcess |
    ConvertTo-Json -Compress -Depth 3
"#;
        let Some(text) = powershell_json(script) else {
            return Ok(Vec::new());
        };
        Ok(sockets_from_records(&parse_tcp_records(&text), self.min_pid()))
    }

    fn outbound_connections(&self) -> Result<Vec<Connection>> {
        let script = r#"
Get-NetTCPConnection -State Established -ErrorAction SilentlyContinue |
    Select-Object LocalPort, RemoteAddress, RemotePort, OwningProcess |
    ConvertTo-Json -Compress -Depth 3
"#;
        let Some(text) = powershell_json(script) else {
            return Ok(Vec::new());
        };
        Ok(connections_from_records(&parse_tcp_records(&text), self.min_pid()))
    }

    fn process(&self, pid: u32) -> Result<ProcessInfo> {
        // One cached snapshot serves every socket in a poll. Spawning a
        // PowerShell per pid would make a two-second poll take several seconds.
        if let Some(info) = cached_snapshot().into_iter().find(|info| info.pid == pid) {
            return Ok(info);
        }
        // Fall back to a direct query when the batch call failed, so one bad
        // row cannot make every dev server disappear.
        let script = format!(
            r#"
$p = Get-CimInstance Win32_Process -Filter "ProcessId={pid}" -ErrorAction SilentlyContinue
if ($null -ne $p) {{
    $owner = Invoke-CimMethod -InputObject $p -MethodName GetOwner -ErrorAction SilentlyContinue
    [pscustomobject]@{{
        ProcessId       = $p.ProcessId
        ParentProcessId = $p.ParentProcessId
        CommandLine     = $p.CommandLine
        CreationDate    = $p.CreationDate
        WorkingSetSize  = $p.WorkingSetSize
        Owner           = "$($owner.Domain)\$($owner.User)"
    }} | ConvertTo-Json -Compress -Depth 3
}}
"#,
            pid = pid
        );
        let text = powershell_json(&script).ok_or(Error::ProcessNotFound(pid))?;
        parse_process_json(&text, pid).ok_or(Error::ProcessNotFound(pid))
    }

    fn descendants(&self, pid: u32) -> Vec<u32> {
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        for info in &cached_snapshot() {
            children.entry(info.ppid).or_default().push(info.pid);
        }
        collect_descendants(pid, &children)
    }

    fn terminate_tree(&self, pid: u32, policy: &StopPolicy) -> Result<()> {
        let mut order = self.terminal_order(pid, policy);
        if order.is_empty() {
            order.push(pid);
        }
        // Never signal the reserved low range or the System process.
        order.retain(|target| is_signalable(*target));

        // Graceful phase. `/T` asks Windows to include the process tree; each
        // target is signalled explicitly, deepest first (see `terminal_order`).
        for target in &order {
            let _ = run_command("taskkill", ["/PID", &target.to_string(), "/T"]);
        }

        if policy.kill_after_grace && policy.grace_secs > 0 {
            std::thread::sleep(Duration::from_secs(policy.grace_secs));
            for target in &order {
                if is_alive(*target) {
                    let _ = run_command("taskkill", ["/PID", &target.to_string(), "/T", "/F"]);
                }
            }
        }

        Ok(())
    }

    fn docker_endpoint(&self) -> Option<PathBuf> {
        // Docker Desktop exposes the engine on this named pipe. `Path::exists`
        // does not apply to the device namespace, so ask PowerShell whether the
        // pipe is present; any failure falls through to the client default.
        let script = r#"
$pipe = '\\.\pipe\docker_engine'
if (Test-Path -LiteralPath $pipe) { 'yes' }
elseif (Get-ChildItem -LiteralPath '\\.\pipe\' -ErrorAction SilentlyContinue |
        Where-Object Name -eq 'docker_engine') { 'yes' }
"#;
        let available = powershell_json(script)
            .map(|text| text.to_ascii_lowercase().contains("yes"))
            .unwrap_or(false);
        if available {
            Some(PathBuf::from(r"\\.\pipe\docker_engine"))
        } else {
            None
        }
    }

    fn system_metrics(&self) -> Result<SystemMetrics> {
        let memory = powershell_json(
            r#"Get-CimInstance Win32_OperatingSystem |
    Select-Object TotalVisibleMemorySize, FreePhysicalMemory |
    ConvertTo-Json -Compress -Depth 3"#,
        )
        .and_then(|text| parse_memory_values(&text));
        let disk = powershell_json(
            r#"Get-CimInstance Win32_LogicalDisk -Filter "DeviceID='C:'" |
    Select-Object Size, FreeSpace |
    ConvertTo-Json -Compress -Depth 3"#,
        )
        .and_then(|text| parse_disk_values(&text));
        Ok(build_metrics(memory, disk))
    }
}

// ---------------------------------------------------------------------------
// Thin OS wrappers. Nothing below this line touches the OS.
// ---------------------------------------------------------------------------

/// Run a PowerShell snippet, trying the built-in `powershell.exe` first and
/// `pwsh` (PowerShell 7) as a fallback. Returns raw stdout on success.
fn powershell_json(script: &str) -> Option<String> {
    ["powershell.exe", "pwsh"]
        .into_iter()
        .filter_map(|program| run_command(program, ["-NoProfile", "-NonInteractive", "-Command", script]))
        .find(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn run_command<I, S>(program: &str, args: I) -> Option<Output>
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    let mut command = Command::new(program);
    command.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Avoid flashing a console window when polling from the GUI app.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.output().ok()
}

fn is_alive(pid: u32) -> bool {
    let script = format!(
        "if (Get-Process -Id {pid} -ErrorAction SilentlyContinue) {{ 'alive' }}",
        pid = pid
    );
    powershell_json(&script)
        .map(|text| text.to_ascii_lowercase().contains("alive"))
        .unwrap_or(false)
}

/// One PowerShell process for the whole process table, including owners.
/// `ConvertTo-Json` emits a single object when there is exactly one row, so
/// `parse_processes_json` normalizes both shapes.
fn process_snapshot() -> Vec<ProcessInfo> {
    let script = r#"
Get-CimInstance Win32_Process | ForEach-Object {
    $p = $_
    $owner = Invoke-CimMethod -InputObject $p -MethodName GetOwner -ErrorAction SilentlyContinue
    [pscustomobject]@{
        ProcessId       = $p.ProcessId
        ParentProcessId = $p.ParentProcessId
        CommandLine     = $p.CommandLine
        CreationDate    = $p.CreationDate
        WorkingSetSize  = $p.WorkingSetSize
        Owner           = "$($owner.Domain)\$($owner.User)"
    }
} | ConvertTo-Json -Compress -Depth 3
"#;
    powershell_json(script)
        .map(|text| {
            parse_processes_json(&text, 0)
                .into_iter()
                .filter(|info| info.pid >= MIN_PID)
                .collect()
        })
        .unwrap_or_default()
}

/// Keep the snapshot for half a second: one scan asks for process metadata and
/// the parent map many times, and re-querying CIM for each would be wasteful.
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

impl WindowsPlatform {
    /// Deepest-first: workers before the port holder, so a parent cannot respawn
    /// a child that was just killed. Optionally include an allowed parent.
    fn terminal_order(&self, pid: u32, policy: &StopPolicy) -> Vec<u32> {
        let descendants = self.descendants(pid);
        let mut order: Vec<u32> = descendants.iter().rev().copied().collect();
        order.push(pid);

        if policy.stop_parent {
            if let Ok(info) = self.process(pid) {
                if info.ppid >= MIN_PID && is_signalable(info.ppid) {
                    if let Some(first) = info.cmdline.first() {
                        // `is_allowed_runtime` normalizes Windows paths and the
                        // optional `.exe` suffix before consulting the allowlist.
                        if is_allowed_runtime(first) {
                            order.insert(0, info.ppid);
                        }
                    }
                }
            }
        }
        order
    }
}

fn is_signalable(pid: u32) -> bool {
    pid >= MIN_PID && pid != SYSTEM_PID
}

// ---------------------------------------------------------------------------
// Pure JSON helpers and conversions.
// ---------------------------------------------------------------------------

/// `ConvertTo-Json` emits a single object for one element and an array for
/// many; this normalizes both (and empty/null output) into one shape.
pub fn parse_json_values(text: &str) -> Vec<Value> {
    match serde_json::from_str::<Value>(text.trim()) {
        Ok(Value::Array(items)) => items,
        Ok(Value::Null) | Err(_) => Vec::new(),
        Ok(value) => vec![value],
    }
}

fn json_str(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

fn json_u64(value: &Value, key: &str) -> u64 {
    match value.get(key) {
        Some(Value::Number(number)) => number.as_u64().unwrap_or(0),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

/// One `Get-NetTCPConnection` row. Kept as a plain record so conversion is
/// independent of JSON parsing and can be tested directly.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TcpRecord {
    pub local_address: String,
    pub local_port: u16,
    pub owning_process: u32,
    pub remote_address: String,
    pub remote_port: u16,
}

pub fn parse_tcp_records(text: &str) -> Vec<TcpRecord> {
    parse_json_values(text)
        .into_iter()
        .map(|value| TcpRecord {
            local_address: json_str(&value, "LocalAddress"),
            local_port: json_u64(&value, "LocalPort") as u16,
            owning_process: json_u64(&value, "OwningProcess") as u32,
            remote_address: json_str(&value, "RemoteAddress"),
            remote_port: json_u64(&value, "RemotePort") as u16,
        })
        .collect()
}

/// Normalize wildcard/loopback spellings so IPv4 and IPv6 records for one
/// listener share a `pair_id`. Returns `(address, is_ipv6)`.
fn classify_listen_address(raw: &str) -> (String, bool) {
    let bare = raw.trim().trim_matches(['[', ']']);
    let ipv6 = bare.contains(':');
    let normalized = match bare {
        "0.0.0.0" | "::" | "*" | "" => "*".to_string(),
        "127.0.0.1" | "::1" | "localhost" => "localhost".to_string(),
        other => other.to_string(),
    };
    (normalized, ipv6)
}

pub fn sockets_from_records(records: &[TcpRecord], min_pid: u32) -> Vec<Socket> {
    records
        .iter()
        .filter(|record| record.owning_process >= min_pid && record.local_port != 0)
        .map(|record| {
            let (addr, ipv6) = classify_listen_address(&record.local_address);
            let pair_id = format!("{}:{}", addr, record.local_port);
            Socket {
                port: record.local_port,
                addr,
                pid: record.owning_process,
                ipv6,
                pair_id,
            }
        })
        .collect()
}

fn is_loopback(raw: &str) -> bool {
    let bare = raw.trim().trim_matches(['[', ']']);
    matches!(bare, "127.0.0.1" | "::1" | "localhost") || bare.starts_with("127.")
}

pub fn connections_from_records(records: &[TcpRecord], min_pid: u32) -> Vec<Connection> {
    records
        .iter()
        .filter(|record| {
            record.owning_process >= min_pid
                && record.local_port != 0
                && record.remote_port != 0
                && is_loopback(&record.remote_address)
        })
        .map(|record| Connection {
            pid: record.owning_process,
            local_port: record.local_port,
            remote_port: record.remote_port,
            remote_addr: "localhost".to_string(),
        })
        .collect()
}

/// `DOMAIN\USER` (and the bare `USER` form) both reduce to the user name.
pub fn parse_owner(owner: &str) -> String {
    let trimmed = owner.trim();
    trimmed.rsplit('\\').next().unwrap_or(trimmed).trim().to_string()
}

/// Convert one `Get-CimInstance Win32_Process` JSON row into `ProcessInfo`.
/// `fallback_pid` is used when the row does not carry a usable `ProcessId`.
pub fn parse_process_json(text: &str, fallback_pid: u32) -> Option<ProcessInfo> {
    parse_processes_json(text, fallback_pid).into_iter().next()
}

/// Convert every row of a batched `Win32_Process` query.
pub fn parse_processes_json(text: &str, fallback_pid: u32) -> Vec<ProcessInfo> {
    parse_json_values(text)
        .iter()
        .filter_map(|value| process_from_value(value, fallback_pid))
        .collect()
}

fn process_from_value(value: &Value, fallback_pid: u32) -> Option<ProcessInfo> {
    let reported_pid = json_u64(value, "ProcessId") as u32;
    let pid = if reported_pid == 0 { fallback_pid } else { reported_pid };
    let ppid = json_u64(value, "ParentProcessId") as u32;
    let command_line = json_str(value, "CommandLine");
    let creation = json_str(value, "CreationDate");
    let working_set = json_u64(value, "WorkingSetSize");
    let owner = json_str(value, "Owner");

    Some(ProcessInfo {
        pid,
        ppid,
        // Windows has no POSIX process group; the process itself is a stable
        // stand-in (the field is informational only in the core).
        pgid: pid,
        cmdline: split_command(&command_line),
        // Win32_Process does not expose a working directory.
        cwd: PathBuf::new(),
        started: parse_cim_datetime(&creation).unwrap_or_else(SystemTime::now),
        // CPU percentage needs two samples; Win32_Process has no instant value.
        cpu_pct: 0.0,
        mem_bytes: working_set,
        user: parse_owner(&owner),
    })
}

/// Split a command line while keeping quoted arguments together.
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

/// Parse a WMI `CreationDate`. `ConvertTo-Json` renders CIM datetimes as ISO
/// 8601 (e.g. `2026-11-20T10:30:00.1234567Z`); raw DMTF form is
/// `yyyyMMddHHmmss.ffffff***+***`. Both are accepted; the UTC offset is
/// ignored because the values are only compared to each other.
pub fn parse_cim_datetime(value: &str) -> Option<SystemTime> {
    let text = value.trim();
    if text.is_empty() {
        return None;
    }

    // DMTF: yyyyMMddHHmmss.ffffff***+*** -- starts with 14 digits.
    let digits: String = text.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.len() >= 14 {
        let year = digits[0..4].parse().ok()?;
        let month = digits[4..6].parse().ok()?;
        let day = digits[6..8].parse().ok()?;
        let hour = digits[8..10].parse().ok()?;
        let minute = digits[10..12].parse().ok()?;
        let second = digits[12..14].parse().ok()?;
        let nanos = text
            .get(15..)
            .map(|frac| {
                let digits: String = frac.chars().take_while(|c| c.is_ascii_digit()).take(9).collect();
                parse_fraction_nanos(&digits)
            })
            .unwrap_or(0);
        return system_time_from_parts(year, month, day, hour, minute, second, nanos);
    }

    // ISO 8601: 2026-11-20T10:30:00.1234567+00:00 (or Z / no offset).
    let date = text.get(0..10)?;
    let mut date_parts = date.split('-');
    let year: i64 = date_parts.next()?.parse().ok()?;
    let month: u32 = date_parts.next()?.parse().ok()?;
    let day: u32 = date_parts.next()?.parse().ok()?;
    let time = text.get(11..)?; // skip the 'T'
    let mut time_and_frac = time.split('.');
    let core = time_and_frac.next()?;
    let hhmmss = core
        .split(|c| c == '+' || c == '-' || c == 'Z')
        .next()?;
    let mut time_parts = hhmmss.split(':');
    let hour: u32 = time_parts.next()?.parse().ok()?;
    let minute: u32 = time_parts.next()?.parse().ok()?;
    let second: u32 = time_parts.next()?.parse().ok()?;
    let nanos = time_and_frac
        .next()
        .map(|frac| {
            let digits: String = frac.chars().take_while(|c| c.is_ascii_digit()).take(9).collect();
            parse_fraction_nanos(&digits)
        })
        .unwrap_or(0);
    system_time_from_parts(year, month, day, hour, minute, second, nanos)
}

fn parse_fraction_nanos(fraction: &str) -> u32 {
    let mut nanos = 0u32;
    for (index, ch) in fraction.chars().take(9).enumerate() {
        if let Some(digit) = ch.to_digit(10) {
            nanos += digit * 10u32.pow(8 - index as u32);
        }
    }
    nanos
}

fn system_time_from_parts(
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
    nanos: u32,
) -> Option<SystemTime> {
    if !(1..=12).contains(&month) || day == 0 || day > 31 || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let seconds = days_from_civil(year, month, day) * 86_400
        + hour as i64 * 3_600
        + minute as i64 * 60
        + second as i64;
    if seconds >= 0 {
        UNIX_EPOCH.checked_add(Duration::new(seconds as u64, nanos))
    } else {
        // Borrow a second so the fractional part stays positive when
        // subtracting from the epoch (pre-1970 dates).
        let whole = (-seconds) as u64;
        let (whole, nanos) = if nanos > 0 {
            (whole - 1, 1_000_000_000 - nanos)
        } else {
            (whole, nanos)
        };
        UNIX_EPOCH.checked_sub(Duration::new(whole, nanos))
    }
}

/// Days since 1970-01-01 for a proleptic Gregorian date (Howard Hinnant's
/// days-from-civil algorithm).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = year - if month <= 2 { 1 } else { 0 };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_prime = month as i64 + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * month_prime + 2) / 5 + day as i64 - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Breadth-first descendant collection, mirroring the macOS implementation.
pub fn collect_descendants(root: u32, children: &HashMap<u32, Vec<u32>>) -> Vec<u32> {
    let mut result = Vec::new();
    let mut queue: VecDeque<u32> = VecDeque::new();
    queue.push_back(root);
    // Seed with the root so a corrupt parent chain cannot re-add it to its
    // own descendant list (and therefore be signalled twice).
    let mut visited = HashSet::from([root]);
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

fn parse_memory_values(text: &str) -> Option<(u64, u64)> {
    let values = parse_json_values(text);
    let value = values.first()?;
    let total = json_u64(value, "TotalVisibleMemorySize");
    let free = json_u64(value, "FreePhysicalMemory");
    if total == 0 && free == 0 {
        None
    } else {
        Some((total, free))
    }
}

fn parse_disk_values(text: &str) -> Option<(u64, u64)> {
    let values = parse_json_values(text);
    let value = values.first()?;
    let total = json_u64(value, "Size");
    let free = json_u64(value, "FreeSpace");
    if total == 0 && free == 0 {
        None
    } else {
        Some((total, free))
    }
}

/// Fill every byte field from parsed measurements. `memory` is `(total_kib,
/// free_kib)`, `disk` is `(total_bytes, free_bytes)`.
pub fn build_metrics(memory: Option<(u64, u64)>, disk: Option<(u64, u64)>) -> SystemMetrics {
    let mut metrics = SystemMetrics::default();
    if let Some((total_kib, free_kib)) = memory {
        let total = total_kib.saturating_mul(1024);
        let free = free_kib.saturating_mul(1024).min(total);
        metrics.memory_total_bytes = total;
        metrics.memory_free_bytes = free;
        metrics.memory_used_bytes = total.saturating_sub(free);
    }
    if let Some((total, free)) = disk {
        let free = free.min(total);
        metrics.disk_total_bytes = total;
        metrics.disk_free_bytes = free;
        metrics.disk_used_bytes = total.saturating_sub(free);
    }
    metrics.available = metrics.memory_total_bytes > 0 || metrics.disk_total_bytes > 0;
    if !metrics.available {
        metrics.message = Some("System metrics unavailable".into());
    }
    metrics
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_listen_addresses_and_collapses_pairs() {
        let fixture = r#"[
            {"LocalAddress":"0.0.0.0","LocalPort":3000,"OwningProcess":4242},
            {"LocalAddress":"::","LocalPort":3000,"OwningProcess":4242},
            {"LocalAddress":"127.0.0.1","LocalPort":3001,"OwningProcess":4242},
            {"LocalAddress":"::1","LocalPort":3001,"OwningProcess":4242},
            {"LocalAddress":"192.168.1.10","LocalPort":8080,"OwningProcess":4242},
            {"LocalAddress":"0.0.0.0","LocalPort":9999,"OwningProcess":4},
            {"LocalAddress":"0.0.0.0","LocalPort":9998,"OwningProcess":2}
        ]"#;
        let sockets = sockets_from_records(&parse_tcp_records(fixture), MIN_PID);
        // PID 2 is below the floor and skipped; PID 4 is at the floor and kept.
        assert_eq!(sockets.len(), 6);
        assert_eq!(sockets[5].pid, 4);
        assert!(sockets.iter().all(|socket| socket.pid >= MIN_PID));

        assert_eq!(sockets[0].addr, "*");
        assert!(!sockets[0].ipv6);
        assert_eq!(sockets[0].pair_id, "*:3000");
        assert_eq!(sockets[1].addr, "*");
        assert!(sockets[1].ipv6);
        assert_eq!(sockets[1].pair_id, sockets[0].pair_id); // IPv4/IPv6 collapse

        assert_eq!(sockets[2].addr, "localhost");
        assert!(!sockets[2].ipv6);
        assert_eq!(sockets[3].addr, "localhost");
        assert!(sockets[3].ipv6);
        assert_eq!(sockets[3].pair_id, sockets[2].pair_id);

        assert_eq!(sockets[4].addr, "192.168.1.10");
        assert_eq!(sockets[4].pair_id, "192.168.1.10:8080");
    }

    #[test]
    fn keeps_only_loopback_outbound_connections() {
        let fixture = r#"[
            {"LocalPort":52144,"RemoteAddress":"127.0.0.1","RemotePort":5432,"OwningProcess":4242},
            {"LocalPort":52145,"RemoteAddress":"::1","RemotePort":6379,"OwningProcess":4242},
            {"LocalPort":52146,"RemoteAddress":"1.2.3.4","RemotePort":443,"OwningProcess":4242},
            {"LocalPort":80,"RemoteAddress":"localhost","RemotePort":8080,"OwningProcess":3}
        ]"#;
        let connections = connections_from_records(&parse_tcp_records(fixture), MIN_PID);
        assert_eq!(connections.len(), 2);
        assert_eq!(connections[0].pid, 4242);
        assert_eq!(connections[0].local_port, 52144);
        assert_eq!(connections[0].remote_port, 5432);
        assert_eq!(connections[0].remote_addr, "localhost");
        assert_eq!(connections[1].remote_port, 6379);
        assert_eq!(connections[1].remote_addr, "localhost");
    }

    #[test]
    fn splits_quoted_commands() {
        let cmd = r#""C:\Program Files\nodejs\node.exe" --port "3000" script.js"#;
        assert_eq!(
            split_command(cmd),
            vec![
                r"C:\Program Files\nodejs\node.exe",
                "--port",
                "3000",
                "script.js"
            ]
        );
    }

    #[test]
    fn parses_owner_from_domain_user_forms() {
        assert_eq!(parse_owner(r"DESKTOP-ABC\eric"), "eric");
        assert_eq!(parse_owner(r"DOMAIN\USER"), "USER");
        assert_eq!(parse_owner("eric"), "eric");
        assert_eq!(parse_owner("  "), "");
    }

    #[test]
    fn parses_epoch_anchored_datetimes() {
        let epoch = UNIX_EPOCH;
        assert_eq!(
            parse_cim_datetime("19700101000000.000000+000"),
            Some(epoch)
        );
        assert_eq!(
            parse_cim_datetime("1970-01-01T00:00:30Z"),
            Some(epoch + Duration::from_secs(30))
        );
        assert_eq!(
            parse_cim_datetime("1970-01-01T00:00:45.5000000+00:00"),
            Some(epoch + Duration::from_millis(45_500))
        );
        // Known epoch for 2020-01-01T00:00:00Z.
        assert_eq!(
            parse_cim_datetime("20200101000000.000000+000"),
            Some(epoch + Duration::from_secs(1_577_836_800))
        );
        assert_eq!(parse_cim_datetime("not a date"), None);
        assert_eq!(parse_cim_datetime(""), None);
    }

    #[test]
    fn parses_process_fixture() {
        let fixture = r#"[{
            "ProcessId": 4242,
            "ParentProcessId": 1000,
            "CommandLine": "\"C:\\Program Files\\nodejs\\node.exe\" server.js --port \"3000\"",
            "CreationDate": "2020-01-01T00:00:00Z",
            "WorkingSetSize": 52428800,
            "Owner": "DESKTOP-ABC\\eric"
        }]"#;
        let info = parse_process_json(fixture, 0).expect("process fixture should parse");
        assert_eq!(info.pid, 4242);
        assert_eq!(info.ppid, 1000);
        assert_eq!(info.pgid, 4242);
        assert_eq!(info.user, "eric");
        assert_eq!(info.mem_bytes, 52_428_800);
        assert!(info.cwd.as_os_str().is_empty());
        assert_eq!(info.started, UNIX_EPOCH + Duration::from_secs(1_577_836_800));
        assert_eq!(
            info.cmdline,
            vec![
                r"C:\Program Files\nodejs\node.exe",
                "server.js",
                "--port",
                "3000"
            ]
        );
    }

    #[test]
    fn parse_json_values_accepts_single_object_and_empty_output() {
        assert_eq!(parse_json_values("").len(), 0);
        assert_eq!(parse_json_values("null").len(), 0);
        assert_eq!(parse_json_values(r#"{"a":1}"#).len(), 1);
        assert_eq!(parse_json_values("[1,2,3]").len(), 3);
    }

    #[test]
    fn collects_descendants_breadth_first_without_cycles() {
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        children.insert(100, vec![101, 102]);
        children.insert(101, vec![103]);
        children.insert(103, vec![100]); // cycle back to the root
        assert_eq!(collect_descendants(100, &children), vec![101, 102, 103]);
        assert!(collect_descendants(999, &children).is_empty());
    }

    #[test]
    fn parses_memory_and_disk_rows() {
        let memory = parse_memory_values(
            r#"[{"TotalVisibleMemorySize":16777216,"FreePhysicalMemory":8388608}]"#,
        )
        .expect("memory row should parse");
        assert_eq!(memory, (16_777_216, 8_388_608));
        let disk = parse_disk_values(r#"[{"Size":500000000000,"FreeSpace":125000000000}]"#)
            .expect("disk row should parse");
        assert_eq!(disk, (500_000_000_000, 125_000_000_000));
        assert_eq!(parse_memory_values(""), None);
        assert_eq!(parse_disk_values("[]"), None);
    }

    #[test]
    fn builds_metrics_from_parsed_numbers() {
        let metrics = build_metrics(Some((16_777_216, 8_388_608)), Some((1000, 250)));
        assert!(metrics.available);
        assert_eq!(metrics.memory_total_bytes, 16_777_216 * 1024);
        assert_eq!(metrics.memory_free_bytes, 8_388_608 * 1024);
        assert_eq!(metrics.memory_used_bytes, 8_388_608 * 1024);
        assert_eq!(metrics.disk_total_bytes, 1000);
        assert_eq!(metrics.disk_free_bytes, 250);
        assert_eq!(metrics.disk_used_bytes, 750);

        let empty = build_metrics(None, None);
        assert!(!empty.available);
        assert_eq!(empty.message.as_deref(), Some("System metrics unavailable"));
    }

    #[test]
    fn platform_identity_and_pid_floor() {
        let platform = WindowsPlatform;
        assert_eq!(platform.id(), "windows");
        assert_eq!(platform.min_pid(), MIN_PID);
        assert!(!is_signalable(0));
        assert!(!is_signalable(SYSTEM_PID));
        assert!(is_signalable(1000));
    }
}
