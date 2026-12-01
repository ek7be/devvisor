//! Small pure helpers shared by the app, integrations and adapters.
//!
//! Nothing in here touches the OS beyond reading the clock and following a
//! `gitdir:` pointer, so it can live in core and be unit-tested everywhere.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::types::ProcessInfo;

/// Whole seconds since the Unix epoch; `0` if the clock is unavailable.
pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

/// Human-readable byte count, e.g. `512 B` or `1.5 GB`.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1_024.0 && unit < UNITS.len() - 1 {
        value /= 1_024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Turn an identifier such as `my-next-app` into a readable `My Next App`.
pub fn titleize(value: &str) -> String {
    value
        .split(|ch: char| matches!(ch, '_' | '-' | '.' | ':' | ' '))
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Container states that mean the container is alive (or coming up). Stopped
/// containers stay in the inventory with a red status dot, but only these
/// states count as active services in the tray and in the stack action list.
pub fn container_is_active(state: &str) -> bool {
    matches!(state, "running" | "restarting" | "paused")
}

/// Lexical containment check using `/` separators on every platform, so a
/// hand-edited path with the other separator still matches its configured root.
pub fn path_is_within(path: &Path, root: &Path) -> bool {
    fn normalize(path: &Path) -> String {
        path.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_string()
    }
    if root.as_os_str().is_empty() {
        return false;
    }
    let path = normalize(path);
    let root = normalize(root);
    path == root || path.starts_with(&format!("{root}/"))
}

/// Well-known ports a dev server may connect to. Used only to label outbound
/// dependency rows; an unknown port gets a plain `Port N` label.
pub fn port_label(port: u16) -> Option<&'static str> {
    Some(match port {
        80 => "HTTP",
        443 => "HTTPS",
        3306 => "MySQL",
        5432 => "Postgres",
        6379 => "Redis",
        27017 => "MongoDB",
        27018 => "MongoDB shard",
        1433 => "SQL Server",
        1521 => "Oracle",
        5433 => "Postgres (alt)",
        9200 => "Elasticsearch",
        9300 => "Elasticsearch node",
        5672 => "RabbitMQ",
        15672 => "RabbitMQ UI",
        9092 => "Kafka",
        2181 => "ZooKeeper",
        11211 => "Memcached",
        8080 => "HTTP (alt)",
        _ => return None,
    })
}

/// Display label for a dependency port, with a stable fallback.
pub fn describe_port(port: u16) -> String {
    port_label(port).map(str::to_string).unwrap_or_else(|| format!("Port {port}"))
}

/// Case-insensitive substring match against a process' full command line.
pub fn command_matches(process: &ProcessInfo, needle: &str) -> bool {
    process
        .command_text()
        .to_ascii_lowercase()
        .contains(&needle.to_ascii_lowercase())
}

/// Resolve a `.git` path (directory or worktree `gitdir:` file) to a branch
/// name. Recursion is bounded so a corrupt pointer chain cannot loop forever.
pub fn read_git_branch(git_path: &Path) -> Option<String> {
    fn inner(git_path: &Path, depth: usize) -> Option<String> {
        if depth > 4 {
            return None;
        }
        if git_path.is_dir() {
            let head = std::fs::read_to_string(git_path.join("HEAD")).ok()?;
            return head
                .strip_prefix("ref: refs/heads/")
                .map(|branch| branch.trim().to_string());
        }
        if git_path.is_file() {
            let text = std::fs::read_to_string(git_path).ok()?;
            return text
                .lines()
                .find_map(|line| line.strip_prefix("gitdir: "))
                .and_then(|gitdir| {
                    let gitdir = gitdir.trim();
                    let base = if Path::new(gitdir).is_absolute() {
                        PathBuf::from(gitdir)
                    } else {
                        git_path.parent()?.join(gitdir)
                    };
                    inner(&base, depth + 1)
                });
        }
        None
    }

    inner(git_path, 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    #[test]
    fn formats_bytes() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2 * 1024), "2.0 KB");
        assert_eq!(format_bytes(3 * 1024 * 1024), "3.0 MB");
    }

    #[test]
    fn titleizes_identifiers() {
        assert_eq!(titleize("my-next-app"), "My Next App");
        assert_eq!(titleize("dev_stack.2:web"), "Dev Stack 2 Web");
    }

    #[test]
    fn only_live_container_states_count_as_active() {
        for state in ["running", "restarting", "paused"] {
            assert!(container_is_active(state), "{state} should be active");
        }
        for state in ["exited", "dead", "created", "removing", "unknown"] {
            assert!(!container_is_active(state), "{state} should not be active");
        }
    }

    #[test]
    fn labels_well_known_dependency_ports() {
        assert_eq!(port_label(5432), Some("Postgres"));
        assert_eq!(port_label(6379), Some("Redis"));
        assert_eq!(port_label(3306), Some("MySQL"));
        assert_eq!(port_label(27017), Some("MongoDB"));
        assert_eq!(port_label(49_999), None);
        assert_eq!(describe_port(5432), "Postgres");
        assert_eq!(describe_port(49_999), "Port 49999");
    }

    #[test]
    fn now_unix_is_a_recent_timestamp() {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        assert!(now_unix().abs_diff(now) <= 1);
    }
}
