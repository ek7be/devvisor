//! Re-validation at execution time. A target that was safe in the preview can
//! become unsafe if the user edits a file in the seconds before confirming.

use std::path::{Path, PathBuf};
use std::process::Command;

use devvisor_core::types::{CleanupAction, CleanupConfig, CleanupTarget};
use devvisor_core::util::now_unix;

use crate::discovery::{git_is_clean, newest_source_mtime};

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Resolve the project root that owns an artifact path. Nested artifacts such
/// as `android/app/build` are several levels below their `pubspec.yaml`, so
/// using the artifact's immediate parent would miss `.devvisor-keep`, a dirty
/// git tree or a running dev server in that project.
fn artifact_project_root(path: &Path, config: &CleanupConfig) -> Option<PathBuf> {
    let mut current = path.parent()?.to_path_buf();
    for _ in 0..8 {
        if current.join(".git").exists()
            || crate::stacks::find_stack(&current).is_some()
            || config.roots.iter().any(|root| canonical(root) == canonical(&current))
        {
            return Some(current);
        }
        current = current.parent()?.to_path_buf();
    }
    None
}

fn require_under_roots(path: &Path, config: &CleanupConfig) -> Result<(), String> {
    let path = canonical(path);
    if config
        .roots
        .iter()
        .any(|root| path.starts_with(canonical(root)))
    {
        Ok(())
    } else {
        Err("Path is outside the configured project roots".into())
    }
}

/// A worktree may only be removed when it is clean, has no unpushed commits,
/// and its branch is already merged into the base branch.
pub fn worktree_safe(root: &Path) -> bool {
    if !git_is_clean(root) {
        return false;
    }
    let Ok(branch_output) = Command::new("git")
        .args(["-C"])
        .arg(root)
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .output()
    else {
        return false;
    };
    let branch = String::from_utf8_lossy(&branch_output.stdout).trim().to_string();
    if matches!(branch.as_str(), "main" | "master" | "HEAD" | "") {
        return false;
    }

    let Ok(unpushed) = Command::new("git")
        .args(["-C"])
        .arg(root)
        .args(["rev-list", "--count", "@{u}..HEAD"])
        .output()
    else {
        return false;
    };
    if !unpushed.status.success() {
        return false; // no upstream: refuse
    }
    let count = String::from_utf8_lossy(&unpushed.stdout).trim().parse::<u64>().unwrap_or(1);
    if count > 0 {
        return false;
    }

    for base in ["main", "master"] {
        let Ok(output) = Command::new("git")
            .args(["-C"])
            .arg(root)
            .args(["branch", "--merged", base])
            .output()
        else {
            continue;
        };
        if output.status.success()
            && String::from_utf8_lossy(&output.stdout)
                .lines()
                .any(|line| line.trim().trim_start_matches("* ").trim() == branch)
        {
            return true;
        }
    }
    false
}

/// Cargo keeps extracted sources and its local index under `registry/src` and
/// `registry/index`. Deleting either breaks offline builds, so they are never
/// eligible even if a target is hand-crafted or comes from an older rule.
fn cargo_registry_source_or_index(path: &Path) -> bool {
    let text = path.to_string_lossy().replace('\\', "/");
    ["/.cargo/registry/src", "/.cargo/registry/index"]
        .iter()
        .any(|needle| text == *needle || text.ends_with(needle) || text.contains(&format!("{needle}/")))
}

pub fn revalidate(
    target: &CleanupTarget,
    config: &CleanupConfig,
    running_roots: &[PathBuf],
) -> Result<(), String> {
    if cargo_registry_source_or_index(&target.path) {
        return Err("Cargo registry sources and index are protected for offline builds".into());
    }
    if config.is_excluded(&target.path) {
        return Err("Path is excluded by configuration".into());
    }

    if target.category == "artifact" || target.category == "worktree" || target.category == "git-gc" {
        require_under_roots(&target.path, config)?;
    }

    match &target.action {
        CleanupAction::Native { .. } => {
            if target.category == "cache" && !crate::tools::is_under_home(&target.path) {
                return Err("Cache path is outside the home directory".into());
            }
        }
        CleanupAction::Trash { path } | CleanupAction::Delete { path } => {
            if !path.exists() {
                return Err("Target no longer exists".into());
            }
            if std::fs::symlink_metadata(path)
                .map(|meta| meta.file_type().is_symlink())
                .unwrap_or(false)
            {
                return Err("Target is a symlink".into());
            }
            if matches!(target.category.as_str(), "ide-cache" | "cache" | "stale-cache")
                && !crate::tools::is_under_home(path)
            {
                return Err("Cache path is outside the home directory".into());
            }
        }
        CleanupAction::WorktreeRemove { root } => {
            if !worktree_safe(root) {
                return Err("Worktree is not clean, has unpushed work, or its branch is not merged".into());
            }
        }
        CleanupAction::GitGc { root } => {
            let Ok(output) = Command::new("git")
                .args(["-C"])
                .arg(root)
                .args(["rev-parse", "--is-inside-work-tree"])
                .output()
            else {
                return Err("git is not available".into());
            };
            if !output.status.success() {
                return Err("Not a git work tree".into());
            }
        }
    }

    if target.category == "artifact" {
        let project_root = artifact_project_root(&target.path, config)
            .ok_or_else(|| "No project root known".to_string())?;
        if project_root.join(".devvisor-keep").exists() {
            return Err("Project is protected by .devvisor-keep".into());
        }
        let canonical_project = canonical(&project_root);
        if running_roots.iter().any(|root| canonical(root) == canonical_project) {
            return Err("A dev server is still running in this project".into());
        }
        if !git_is_clean(&project_root) {
            return Err("Project has uncommitted changes".into());
        }
        let threshold = if target.path.file_name().map(|name| {
            let name = name.to_string_lossy().to_lowercase();
            name.contains("venv") || name.contains("cache") && name.starts_with("__py")
        }).unwrap_or(false) {
            config.python_idle_days
        } else {
            config.idle_days
        };
        let idle = newest_source_mtime(&project_root)
            .map(|stamp| now_unix().saturating_sub(stamp) / 86_400)
            .unwrap_or(u64::MAX);
        if idle < threshold {
            return Err(format!("Project was active in the last {idle} days"));
        }
    }

    Ok(())
}

/// Destination half of an undo, used when the OS trash library performs the
/// move itself (Linux/Windows). The library enumerates only real trash items,
/// so the source side is guaranteed by the listing.
pub fn validate_restore_destination(original: &Path) -> Result<(), String> {
    if let Ok(meta) = std::fs::symlink_metadata(original) {
        return Err(if meta.file_type().is_symlink() {
            "Original path is a symlink".into()
        } else {
            "Original path already exists".into()
        });
    }
    Ok(())
}

/// Revalidation for an undo. The caller locates the trashed item and confirms
/// it is inside the OS trash directory; this checks both endpoints so a
/// partially restored path or a planted symlink can never be overwritten.
pub fn validate_restore(original: &Path, trashed: &Path) -> Result<(), String> {
    if let Ok(meta) = std::fs::symlink_metadata(original) {
        return Err(if meta.file_type().is_symlink() {
            "Original path is a symlink".into()
        } else {
            "Original path already exists".into()
        });
    }
    let meta = std::fs::symlink_metadata(trashed)
        .map_err(|_| "Trashed item no longer exists in Trash".to_string())?;
    if meta.file_type().is_symlink() {
        return Err("Refusing to restore a symlink".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn restore_requires_absent_destination_and_real_trash_source() {
        let root = std::env::temp_dir().join(format!("devvisor-undo-{}", now_unix()));
        let trash_dir = root.join("trash");
        let source = trash_dir.join("item");
        let destination = root.join("item");
        fs::create_dir_all(&source).unwrap();
        assert!(validate_restore(&destination, &source).is_ok());

        fs::write(&destination, "occupied").unwrap();
        assert!(validate_restore(&destination, &source).is_err());
        fs::remove_file(&destination).unwrap();

        fs::remove_dir_all(&source).unwrap();
        assert!(validate_restore(&destination, &source).is_err());

        #[cfg(unix)]
        {
            fs::create_dir_all(&trash_dir).unwrap();
            std::os::unix::fs::symlink("/tmp", &source).unwrap();
            assert!(validate_restore(&destination, &source).is_err());
        }
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn nested_artifacts_inherit_the_project_root_guards() {
        let seed = now_unix();
        let root = std::env::temp_dir().join(format!("devvisor-nested-{seed}"));
        let nested = root.join("android/app/build");
        fs::create_dir_all(&nested).unwrap();
        fs::write(root.join("pubspec.yaml"), "name: demo\n").unwrap();

        let config = CleanupConfig {
            roots: vec![root.clone()],
            ..CleanupConfig::default()
        };
        let target = CleanupTarget {
            id: "artifact:nested".into(),
            source: "cleanup".into(),
            category: "artifact".into(),
            label: "demo · build".into(),
            path: nested.clone(),
            size_bytes: 100,
            action: CleanupAction::Delete { path: nested },
            risk: "medium".into(),
            reason: String::new(),
            enabled: true,
            project: Some("demo".into()),
        };
        let error = revalidate(&target, &config, &[root.clone()]).unwrap_err();
        assert!(error.contains("running"), "{error}");

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn refuses_to_clean_a_project_with_a_running_server() {
        let seed = now_unix();
        let root = std::env::temp_dir().join(format!("devvisor-safety-{seed}"));
        let artifact = root.join("node_modules");
        fs::create_dir_all(&artifact).unwrap();
        fs::write(root.join("package.json"), "{}").unwrap();

        let config = CleanupConfig {
            roots: vec![root.clone()],
            exclusions: Vec::new(),
            ..CleanupConfig::default()
        };
        let target = CleanupTarget {
            id: "artifact:test".into(),
            source: "cleanup".into(),
            category: "artifact".into(),
            label: "demo · dependencies".into(),
            path: artifact,
            size_bytes: 100,
            action: CleanupAction::Trash { path: root.join("node_modules") },
            risk: "medium".into(),
            reason: String::new(),
            enabled: true,
            project: Some("demo".into()),
        };
        let error = revalidate(&target, &config, &[root.clone()]).unwrap_err();
        assert!(error.contains("running"), "{error}");

        fs::remove_dir_all(&root).ok();
    }
}
