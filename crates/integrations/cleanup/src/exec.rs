//! Executes a validated cleanup target. All programs are allowlisted by the
//! target data built in this crate; no user string ever reaches a shell.

use std::path::Path;
#[cfg(target_os = "macos")]
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use devvisor_core::types::{CleanupAction, CleanupTarget};

use crate::discovery::dir_size;

pub fn execute_target(target: &CleanupTarget, dry_run: bool) -> Result<u64, String> {
    match &target.action {
        CleanupAction::Native { program, args } => {
            let before = dir_size(&target.path);
            if dry_run {
                return Ok(before.max(target.size_bytes));
            }
            let arguments: Vec<&str> = args.iter().map(String::as_str).collect();
            run(program, &arguments, 300)?;
            let after = dir_size(&target.path);
            Ok(before.saturating_sub(after))
        }
        CleanupAction::Trash { path } => {
            if dry_run {
                return Ok(target.size_bytes);
            }
            move_to_trash(path)?;
            Ok(target.size_bytes)
        }
        CleanupAction::Delete { path } => {
            if dry_run {
                return Ok(target.size_bytes);
            }
            delete_path(path)
        }
        CleanupAction::WorktreeRemove { root } => {
            if dry_run {
                return Ok(target.size_bytes);
            }
            let root = root.to_string_lossy();
            run("git", &["-C", &root, "worktree", "remove", &root], 120)?;
            Ok(target.size_bytes)
        }
        CleanupAction::GitGc { root } => {
            if dry_run {
                return Ok(target.size_bytes);
            }
            let root = root.to_string_lossy();
            run("git", &["-C", &root, "maintenance", "run"], 300)?;
            Ok(target.size_bytes)
        }
    }
}

/// Permanent removal for auto-cleanup targets. Refuses symlinks and reports
/// the bytes actually removed. Callers must have revalidated the target first;
/// the audit manifest is written by the worker, not here.
fn delete_path(path: &Path) -> Result<u64, String> {
    let meta = std::fs::symlink_metadata(path)
        .map_err(|error| format!("Cannot inspect {}: {error}", path.display()))?;
    if meta.file_type().is_symlink() {
        return Err("Refusing to permanently delete a symlink".into());
    }
    let size = dir_size(path);
    let result = if meta.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    result.map_err(|error| format!("Cannot delete {}: {error}", path.display()))?;
    Ok(size)
}

fn run(program: &str, args: &[&str], timeout_secs: u64) -> Result<(), String> {
    let mut child = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Cannot start {program}: {error}"))?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                let output = child.wait_with_output().map_err(|error| error.to_string())?;
                if output.status.success() {
                    return Ok(());
                }
                let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
                return Err(if message.is_empty() { format!("{program} failed") } else { message });
            }
            Ok(None) => {
                if started.elapsed() > Duration::from_secs(timeout_secs) {
                    let _ = child.kill();
                    return Err(format!("{program} timed out"));
                }
                thread::sleep(Duration::from_millis(100));
            }
            Err(error) => return Err(error.to_string()),
        }
    }
}

#[cfg(target_os = "macos")]
fn move_to_trash(path: &Path) -> Result<(), String> {
    let home = std::env::var("HOME").unwrap_or_default();
    let trash = PathBuf::from(home).join(".Trash");
    std::fs::create_dir_all(&trash).map_err(|error| error.to_string())?;
    let name = path.file_name().ok_or_else(|| "No file name to trash".to_string())?;
    let mut destination = trash.join(name);
    if destination.exists() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs())
            .unwrap_or(0);
        destination = trash.join(format!("{}-{}", name.to_string_lossy(), stamp));
    }
    match std::fs::rename(path, &destination) {
        Ok(()) => Ok(()),
        Err(_) => {
            // Cross-volume rename: ask Finder, still recoverable from Trash.
            let escaped = path.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
            let script = format!("tell application \"Finder\" to delete POSIX file \"{escaped}\"");
            run("osascript", &["-e", &script], 60)
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn move_to_trash(path: &Path) -> Result<(), String> {
    trash::delete(path).map_err(|error| format!("Could not move to Trash: {error}"))
}

#[cfg(target_os = "macos")]
fn trash_root() -> Option<PathBuf> {
    std::env::var("HOME").ok().map(|home| PathBuf::from(home).join(".Trash"))
}

/// Find a previously trashed item by its original file name. The macOS path
/// appends a unix-seconds suffix on collision, so both spellings are checked.
#[cfg(target_os = "macos")]
fn find_trashed(original: &Path) -> Option<PathBuf> {
    use std::time::SystemTime;
    let trash = trash_root()?;
    let name = original.file_name()?.to_string_lossy().into_owned();
    let direct = trash.join(&name);
    if std::fs::symlink_metadata(&direct).is_ok() {
        return Some(direct);
    }
    let prefix = format!("{name}-");
    let mut best: Option<(PathBuf, SystemTime)> = None;
    for entry in std::fs::read_dir(&trash).ok()?.flatten() {
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let Some(suffix) = file_name.strip_prefix(&prefix) else { continue };
        if suffix.is_empty() || !suffix.chars().all(|character| character.is_ascii_digit()) {
            continue;
        }
        let candidate = entry.path();
        if !candidate.starts_with(&trash) {
            continue;
        }
        let modified = entry
            .metadata()
            .ok()
            .and_then(|metadata| metadata.modified().ok())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        if best.as_ref().map(|(_, time)| modified > *time).unwrap_or(true) {
            best = Some((candidate, modified));
        }
    }
    best.map(|(path, _)| path)
}

#[cfg(not(target_os = "macos"))]
fn same_path(left: &Path, right: &Path) -> bool {
    let normal = |path: &Path| path.to_string_lossy().replace('\\', "/");
    normal(left) == normal(right)
}

/// Undo one recorded `Trash` action. The item must still be in the OS trash
/// and its original location must be free; both sides are revalidated before
/// anything is moved. Non-restorable actions never reach this function.
#[cfg(target_os = "macos")]
pub fn restore_from_trash(original: &Path) -> Result<(), String> {
    let trashed = find_trashed(original).ok_or_else(|| "No matching item found in Trash".to_string())?;
    let trash = trash_root().ok_or_else(|| "Trash directory is unavailable".to_string())?;
    if !trashed.starts_with(&trash) {
        return Err("Trashed item is outside the Trash directory".into());
    }
    crate::safety::validate_restore(original, &trashed)?;
    std::fs::rename(&trashed, original)
        .map_err(|error| format!("Could not restore {}: {error}", original.display()))
}

/// Undo one recorded `Trash` action on Linux/Windows. The trash library lists
/// only real trash items and performs the move back itself; we match by the
/// recorded original path and revalidate the destination first.
#[cfg(not(target_os = "macos"))]
pub fn restore_from_trash(original: &Path) -> Result<(), String> {
    let mut matches: Vec<_> = trash::os_limited::list()
        .map_err(|error| format!("Could not list Trash: {error}"))?
        .into_iter()
        .filter(|item| same_path(&item.original_path(), original))
        .collect();
    matches.sort_by_key(|item| item.time_deleted);
    let item = matches.pop().ok_or_else(|| "No matching item found in Trash".to_string())?;
    crate::safety::validate_restore_destination(original)?;
    trash::os_limited::restore_all([item])
        .map_err(|error| format!("Could not restore {}: {error}", original.display()))
}
