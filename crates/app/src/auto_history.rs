//! Append-only audit history for the low-storage sweeper.
//!
//! One JSON object per line in the app-data folder. Corrupt or partial lines
//! are ignored, so an interrupted write cannot lose earlier runs. The file is
//! bounded; old entries are dropped after a rewrite via a temporary file.

use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use devvisor_core::types::AutoCleanupReport;

const MAX_ENTRIES: usize = 200;

pub fn file(dir: &Path) -> PathBuf {
    dir.join("auto_cleanup_history.jsonl")
}

pub fn load(dir: &Path) -> Vec<AutoCleanupReport> {
    let Ok(file) = fs::File::open(file(dir)) else {
        return Vec::new();
    };
    let mut reports: Vec<AutoCleanupReport> = BufReader::new(file)
        .lines()
        .filter_map(|line| serde_json::from_str::<AutoCleanupReport>(&line.ok()?).ok())
        .collect();
    if reports.len() > MAX_ENTRIES {
        reports.drain(..reports.len() - MAX_ENTRIES);
    }
    reports
}

pub fn append(dir: &Path, report: &AutoCleanupReport) -> std::io::Result<()> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn report(id: &str) -> AutoCleanupReport {
        AutoCleanupReport {
            id: id.into(),
            started_at_unix: 1,
            finished_at_unix: 2,
            triggered_by: "threshold".into(),
            dry_run: false,
            threshold_gb: 1.0,
            free_before_bytes: 100,
            free_after_bytes: 200,
            estimated_bytes: 100,
            freed_bytes: 100,
            target_count: 1,
            failures: Vec::new(),
            deleted: Vec::new(),
        }
    }

    #[test]
    fn round_trips_and_ignores_corrupt_lines() {
        let dir = std::env::temp_dir().join(format!("devvisor-history-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        append(&dir, &report("first")).unwrap();
        fs::write(file(&dir), b"not json\n").unwrap_or_default();
        // Re-append after the deliberate corruption so the file has both.
        let mut raw = fs::read(file(&dir)).unwrap();
        raw.extend_from_slice(serde_json::to_string(&report("second")).unwrap().as_bytes());
        raw.extend_from_slice(b"\n");
        fs::write(file(&dir), raw).unwrap();

        let loaded = load(&dir);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, "second");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn keeps_only_the_most_recent_entries() {
        let dir = std::env::temp_dir().join(format!("devvisor-history-rotate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for index in 0..(MAX_ENTRIES + 5) {
            append(&dir, &report(&format!("{index}"))).unwrap();
        }
        let loaded = load(&dir);
        assert_eq!(loaded.len(), MAX_ENTRIES);
        assert_eq!(loaded[0].id, "5");
        assert_eq!(loaded[MAX_ENTRIES - 1].id, format!("{}", MAX_ENTRIES + 4));
        let _ = fs::remove_dir_all(&dir);
    }
}
