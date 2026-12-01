//! Append-only history for manual cleanup runs.
//!
//! Mirrors `auto_history.rs`: one JSON object per line in app-data, corrupt or
//! partial lines are ignored, and the file is bounded to the last 100 runs.

use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use devvisor_core::types::ManualCleanupReport;

const MAX_ENTRIES: usize = 100;

pub fn file(dir: &Path) -> PathBuf {
    dir.join("manual_cleanup_history.jsonl")
}

pub fn load(dir: &Path) -> Vec<ManualCleanupReport> {
    let Ok(file) = fs::File::open(file(dir)) else {
        return Vec::new();
    };
    let mut reports: Vec<ManualCleanupReport> = BufReader::new(file)
        .lines()
        .filter_map(|line| serde_json::from_str::<ManualCleanupReport>(&line.ok()?).ok())
        .collect();
    if reports.len() > MAX_ENTRIES {
        reports.drain(..reports.len() - MAX_ENTRIES);
    }
    reports
}

pub fn append(dir: &Path, report: &ManualCleanupReport) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = file(dir);
    {
        let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
        serde_json::to_writer(&mut file, report)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        writeln!(file)?;
    }
    rotate(&path)
}

fn rotate(path: &Path) -> std::io::Result<()> {
    let Ok(file) = fs::File::open(path) else {
        return Ok(());
    };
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

#[cfg(test)]
mod tests {
    use super::*;

    fn report(id: &str) -> ManualCleanupReport {
        ManualCleanupReport {
            id: id.into(),
            started_at_unix: 1,
            finished_at_unix: 2,
            triggered_by: "manual".into(),
            dry_run: false,
            target_count: 1,
            freed_bytes: 100,
            failures: Vec::new(),
            entries: Vec::new(),
        }
    }

    #[test]
    fn round_trips_and_ignores_corrupt_lines() {
        let directory = std::env::temp_dir().join(format!(
            "devvisor-manual-history-test-{}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&directory);
        let path = file(&directory);
        let _ = fs::remove_file(&path);
        fs::write(&path, format!("not json\n{}\n", serde_json::to_string(&report("a")).unwrap()))
            .unwrap();
        let loaded = load(&directory);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, "a");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn keeps_only_the_most_recent_entries() {
        let directory = std::env::temp_dir().join(format!(
            "devvisor-manual-history-bound-{}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&directory);
        let path = file(&directory);
        let _ = fs::remove_file(&path);
        for index in 0..MAX_ENTRIES + 5 {
            append(&directory, &report(&index.to_string())).unwrap();
        }
        let loaded = load(&directory);
        assert_eq!(loaded.len(), MAX_ENTRIES);
        assert_eq!(loaded[0].id, "5");
        let _ = fs::remove_file(&path);
    }
}
