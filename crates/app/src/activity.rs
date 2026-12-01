//! Bounded, local-only activity log.
//!
//! One JSON object per line in the app-data folder, mirroring `auto_history`:
//! corrupt or partial lines are ignored on load, and the file is compacted
//! through a sibling temp file once it grows past the cap. Nothing here makes
//! a network request or leaves the app-data directory.

use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter};

use devvisor_core::types::ActivityEvent;
use devvisor_core::util::now_unix;

use crate::state::ManagedState;
use crate::EVENT_ACTIVITY_UPDATED;

const MAX_ENTRIES: usize = 500;
static NEXT_ID: AtomicU64 = AtomicU64::new(0);

pub fn file(dir: &Path) -> PathBuf {
    dir.join("activity.jsonl")
}

/// Monotonic, collision-free id without a lock: a unix-nanosecond stamp plus a
/// counter covers two events recorded in the same tick.
pub fn new_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    format!("{nanos}-{}", NEXT_ID.fetch_add(1, Ordering::Relaxed))
}

pub fn event(
    kind: &str,
    item_id: Option<&str>,
    title: impl Into<String>,
    detail: impl Into<String>,
) -> ActivityEvent {
    ActivityEvent {
        id: new_id(),
        at_unix: now_unix(),
        kind: kind.to_string(),
        item_id: item_id.map(str::to_string),
        title: title.into(),
        detail: detail.into(),
    }
}

pub fn load(dir: &Path) -> Vec<ActivityEvent> {
    let Ok(file) = fs::File::open(file(dir)) else {
        return Vec::new();
    };
    let mut entries: Vec<ActivityEvent> = BufReader::new(file)
        .lines()
        .filter_map(|line| serde_json::from_str::<ActivityEvent>(&line.ok()?).ok())
        .collect();
    if entries.len() > MAX_ENTRIES {
        entries.drain(..entries.len() - MAX_ENTRIES);
    }
    entries
}

pub fn append(dir: &Path, entry: &ActivityEvent) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = file(dir);
    {
        let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
        serde_json::to_writer(&mut file, entry)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        writeln!(file)?;
    }
    rotate(&path)
}

pub fn clear(dir: &Path) -> std::io::Result<()> {
    match fs::remove_file(file(dir)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn rotate(path: &Path) -> std::io::Result<()> {
    let Ok(file) = fs::File::open(path) else { return Ok(()) };
    let mut lines: Vec<String> = BufReader::new(file).lines().flatten().collect();
    if lines.len() <= MAX_ENTRIES {
        return Ok(());
    }
    lines.drain(..lines.len() - MAX_ENTRIES);
    let temporary = path.with_extension("jsonl.tmp");
    let mut out = fs::File::create(&temporary)?;
    for line in lines {
        writeln!(out, "{line}")?;
    }
    drop(out);
    fs::rename(temporary, path)
}

/// The one write path: keep the in-memory mirror (instant UI reads), append to
/// the JSONL file and announce the change. Each step is non-fatal so an
/// activity entry can never interrupt the poller or an action.
pub fn record(state: &ManagedState, app: Option<&AppHandle>, entry: ActivityEvent) {
    if let Ok(mut guard) = state.activity_log.write() {
        guard.push(entry.clone());
        let length = guard.len();
        if length > MAX_ENTRIES {
            guard.drain(..length - MAX_ENTRIES);
        }
    }
    let dir = state.activity_dir.read().map(|guard| guard.clone()).unwrap_or_default();
    if let Some(dir) = dir {
        if let Err(error) = append(&dir, &entry) {
            eprintln!("Could not persist activity history: {error}");
        }
    }
    if let Some(app) = app {
        let _ = app.emit(EVENT_ACTIVITY_UPDATED, &entry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str) -> ActivityEvent {
        event(devvisor_core::types::ActivityKind::HEALTH, None, id, "detail")
    }

    #[test]
    fn round_trips_and_ignores_corrupt_lines() {
        let dir = std::env::temp_dir().join(format!("devvisor-activity-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let first = entry("first");
        append(&dir, &first).unwrap();
        let mut raw = fs::read(file(&dir)).unwrap();
        raw.extend_from_slice(b"not json\n");
        raw.extend_from_slice(serde_json::to_string(&entry("second")).unwrap().as_bytes());
        raw.extend_from_slice(b"\n");
        fs::write(file(&dir), raw).unwrap();

        let loaded = load(&dir);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].id, first.id);
        assert_eq!(loaded[1].title, "second");
        clear(&dir).unwrap();
        assert!(load(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn keeps_only_the_most_recent_entries() {
        let dir = std::env::temp_dir().join(format!("devvisor-activity-rotate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for index in 0..(MAX_ENTRIES + 5) {
            append(&dir, &entry(&format!("{index}"))).unwrap();
        }
        let loaded = load(&dir);
        assert_eq!(loaded.len(), MAX_ENTRIES);
        assert_eq!(loaded[0].title, "5");
        assert_eq!(loaded[MAX_ENTRIES - 1].title, format!("{}", MAX_ENTRIES + 4));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ids_are_unique() {
        let first = new_id();
        let second = new_id();
        assert_ne!(first, second);
    }
}
