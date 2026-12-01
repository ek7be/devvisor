//! Read-only discovery of projects and their reclaimable artifacts. Nothing
//! here deletes anything; it produces the report the UI renders.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;

use devvisor_core::types::{CleanupConfig, DiscoveredProject, ProjectArtifact, ProjectScan};
use devvisor_core::util::{now_unix, read_git_branch};

use crate::stacks;

const MAX_DEPTH: usize = 4;
const MAX_ENTRIES: usize = 200_000;

pub type ProgressFn<'a> = dyn Fn(usize, usize, &str) + 'a;

pub fn scan_projects(config: &CleanupConfig) -> ProjectScan {
    scan_projects_with_progress(config, &|_, _, _| {})
}

/// Two phases: find project roots cheaply, then measure them one by one so a
/// caller can report determinate progress from a background thread.
pub fn scan_projects_with_progress(config: &CleanupConfig, progress: &ProgressFn) -> ProjectScan {
    let mut scan = ProjectScan {
        scanned_at_unix: now_unix(),
        ..ProjectScan::default()
    };
    let mut seen = HashSet::new();
    let mut found: Vec<PathBuf> = Vec::new();
    for root in &config.roots {
        if !root.is_dir() {
            continue;
        }
        collect_roots(root, 0, config, &mut seen, &mut found);
    }

    let total = found.len();
    for (index, path) in found.iter().enumerate() {
        progress(index + 1, total, &path.to_string_lossy());
        scan.projects.push(build_project(path, config));
    }
    scan.projects
        .sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
    scan
}

fn collect_roots(
    dir: &Path,
    depth: usize,
    config: &CleanupConfig,
    seen: &mut HashSet<PathBuf>,
    found: &mut Vec<PathBuf>,
) {
    if depth > MAX_DEPTH || config.is_excluded(dir) {
        return;
    }
    // The stack registry owns project detection. New technologies need no
    // change here: add a `StackRule` with its root-level markers.
    let is_project = stacks::find_stack(dir).is_some();
    if is_project {
        let canonical = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        if seen.insert(canonical) {
            found.push(dir.to_path_buf());
        }
        return; // never descend into a project or its artifacts
    }
    let Ok(entries) = fs::read_dir(dir) else { return };
    let artifact_names = stacks::top_level_artifact_names();
    for entry in entries.flatten().take(MAX_ENTRIES) {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || artifact_names.contains(&name.as_str()) {
            continue;
        }
        if path.is_dir() {
            collect_roots(&path, depth + 1, config, seen, found);
        }
    }
}

fn build_project(root: &Path, config: &CleanupConfig) -> DiscoveredProject {
    let name = read_name(root).unwrap_or_else(|| {
        root.file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_else(|| "unknown project".into())
    });
    let stack = stacks::find_stack(root).map(|rule| rule.id).unwrap_or("unknown").to_string();
    let git_path = root.join(".git");
    let worktree = git_path.is_file();
    let branch = read_git_branch(&git_path);
    let last_activity = newest_source_mtime(root);
    let idle_days = last_activity
        .map(|stamp| now_unix().saturating_sub(stamp) / 86_400)
        .unwrap_or(u64::MAX);

    // Rules from several stacks can name the same path (e.g. `build` in the
    // Node, Dart and Android rules). Key by canonical path so each directory
    // is measured and counted once, regardless of how many stacks claim it.
    let mut found: HashMap<PathBuf, ProjectArtifact> = HashMap::new();
    for rule in stacks::artifact_rules() {
        if !stacks::safe_relative(rule.path) {
            continue;
        }
        let path = root.join(rule.path);
        if !path.exists() || config.is_excluded(&path) {
            continue;
        }
        let key = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if found.contains_key(&key) {
            continue;
        }
        let size = dir_size(&path);
        if size == 0 {
            continue;
        }
        found.insert(
            key,
            ProjectArtifact {
                path,
                kind: rule.kind.into(),
                size_bytes: size,
            },
        );
    }
    let mut artifacts: Vec<ProjectArtifact> = found.into_values().collect();
    artifacts.sort_by(|left, right| right.size_bytes.cmp(&left.size_bytes));

    DiscoveredProject {
        root: root.to_path_buf(),
        name,
        stack,
        branch,
        worktree,
        last_activity_unix: last_activity,
        idle_days,
        artifacts,
        git_clean: git_is_clean(root),
        excluded: root.join(".devvisor-keep").exists() || config.is_excluded(root),
    }
}

fn read_name(root: &Path) -> Option<String> {
    if let Ok(text) = fs::read_to_string(root.join("package.json")) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(name) = value.get("name").and_then(|value| value.as_str()) {
                return Some(name.to_string());
            }
        }
    }
    if let Ok(text) = fs::read_to_string(root.join("pyproject.toml")) {
        let mut in_project = false;
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') {
                in_project = trimmed == "[project]";
                continue;
            }
            if in_project && trimmed.starts_with("name") {
                if let Some((_, value)) = trimmed.split_once('=') {
                    return Some(value.trim().trim_matches(['"', '\'']).to_string());
                }
            }
        }
    }
    None
}

pub fn git_is_clean(root: &Path) -> bool {
    Command::new("git")
        .args(["-C"])
        .arg(root)
        .arg("status")
        .arg("--porcelain")
        .output()
        .map(|output| output.status.success() && output.stdout.is_empty())
        .unwrap_or(false)
}

/// Newest modification time among source-ish files. Artifact directories and
/// `.git` are skipped, and the walk is bounded.
pub fn newest_source_mtime(root: &Path) -> Option<u64> {
    fn visit(path: &Path, relative: &Path, newest: &mut u64, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        let Ok(entries) = fs::read_dir(path) else { return };
        for entry in entries.flatten().take(MAX_ENTRIES) {
            let child = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let child_relative = relative.join(&name);
            if name == ".git" || stacks::is_artifact_relative(&child_relative) {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    if let Ok(modified) = meta.modified() {
                        if let Ok(stamp) = modified.duration_since(UNIX_EPOCH) {
                            *newest = (*newest).max(stamp.as_secs());
                        }
                    }
                } else if meta.is_dir() {
                    visit(&child, &child_relative, newest, depth + 1);
                }
            }
        }
    }
    let mut newest = 0u64;
    visit(root, Path::new(""), &mut newest, 0);
    (newest > 0).then_some(newest)
}

/// Newest modification time anywhere inside an artifact directory. Used as an
/// extra guard before permanent deletion: a directory touched moments ago is
/// probably still being written by an install or build.
pub fn dir_newest_mtime(path: &Path) -> Option<u64> {
    fn visit(path: &Path, newest: &mut u64, depth: usize, record_self: bool) {
        if depth > 4 {
            return;
        }
        let Ok(meta) = fs::symlink_metadata(path) else { return };
        if record_self {
            if let Ok(modified) = meta.modified() {
                if let Ok(stamp) = modified.duration_since(UNIX_EPOCH) {
                    *newest = (*newest).max(stamp.as_secs());
                }
            }
        }
        if !meta.is_dir() {
            return;
        }
        let Ok(entries) = fs::read_dir(path) else { return };
        for entry in entries.flatten().take(MAX_ENTRIES) {
            if entry.file_type().map(|kind| kind.is_symlink()).unwrap_or(true) {
                continue;
            }
            visit(&entry.path(), newest, depth + 1, true);
        }
    }
    let mut newest = 0u64;
    // The root directory's own mtime is ignored: it changes when a file is
    // merely listed or when a stale entry is pruned, while an in-progress
    // install or build always writes a file we will see below.
    visit(path, &mut newest, 0, false);
    (newest > 0).then_some(newest)
}

/// Size of a file or directory, skipping symlinks and deduplicating hardlinks
/// (pnpm's store makes the same bytes appear in many places).
pub fn dir_size(path: &Path) -> u64 {
    fn visit(path: &Path, seen: &mut HashSet<(u64, u64)>, depth: usize) -> u64 {
        if depth > 24 {
            return 0;
        }
        let Ok(meta) = fs::symlink_metadata(path) else { return 0 };
        if meta.file_type().is_symlink() {
            return 0;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if !seen.insert((meta.dev(), meta.ino())) {
                return 0;
            }
        }
        #[cfg(not(unix))]
        let _ = seen;
        if meta.is_file() {
            return meta.len();
        }
        if !meta.is_dir() {
            return 0;
        }
        let mut total = 0u64;
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten().take(MAX_ENTRIES) {
                total += visit(&entry.path(), seen, depth + 1);
            }
        }
        total
    }
    visit(path, &mut HashSet::new(), 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_supplies_artifact_rules() {
        let node = stacks::artifact_rules().find(|rule| rule.path == "node_modules").unwrap();
        assert_eq!(node.kind, "dependencies");
        let flutter = stacks::artifact_rules().find(|rule| rule.path == "android/app/build").unwrap();
        assert_eq!(flutter.path, "android/app/build");
        assert!(stacks::artifact_rules().all(|rule| stacks::safe_relative(rule.path)));
    }

    #[test]
    fn discovers_a_project_and_its_artifacts() {
        use std::time::{SystemTime, UNIX_EPOCH};

        let seed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("devvisor-cleanup-{seed}"));
        let project = root.join("apps").join("demo");
        let artifacts = project.join("node_modules");
        fs::create_dir_all(&artifacts).unwrap();
        fs::write(project.join("package.json"), r#"{"name":"demo"}"#).unwrap();
        fs::write(artifacts.join("big.bin"), vec![0u8; 4096]).unwrap();

        let config = CleanupConfig {
            roots: vec![root.clone()],
            ..CleanupConfig::default()
        };
        let scan = scan_projects(&config);
        assert_eq!(scan.projects.len(), 1, "{:?}", scan.projects);
        let found = &scan.projects[0];
        assert_eq!(found.name, "demo");
        assert_eq!(found.artifacts.len(), 1);
        assert_eq!(found.artifacts[0].kind, "dependencies");
        assert_eq!(found.artifacts[0].size_bytes, 4096);

        fs::remove_dir_all(&root).ok();
    }
}
