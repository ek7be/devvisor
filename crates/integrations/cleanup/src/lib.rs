//! Dev-environment cleanup integration. Produces the same `CleanupPlan` the
//! Docker integration does, so the existing preview/confirm UI can reuse it.

pub mod auto;
pub mod discovery;
pub mod exec;
pub mod safety;
pub mod stacks;
pub mod tools;

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::{Arc, RwLock};

use devvisor_core::error::Result;
use devvisor_core::settings::Settings;
use devvisor_core::traits::Integration;
use devvisor_core::types::{
    ActionResult, ActionSpec, CleanupAction, CleanupCategory, CleanupOptions, CleanupPlan,
    CleanupTarget, ExecContext, Item, ProjectScan,
};

pub struct CleanupIntegration {
    /// The cleanup policy lives inside the shared, versioned settings file.
    pub settings: Arc<RwLock<Settings>>,
    pub tool_availability: Arc<RwLock<HashMap<String, bool>>>,
    pub project_scan: Arc<RwLock<ProjectScan>>,
}

impl CleanupIntegration {
    pub fn new(
        settings: Arc<RwLock<Settings>>,
        tool_availability: Arc<RwLock<HashMap<String, bool>>>,
        project_scan: Arc<RwLock<ProjectScan>>,
    ) -> Self {
        Self { settings, tool_availability, project_scan }
    }

    fn build_plan(&self, options: &CleanupOptions) -> CleanupPlan {
        let mut plan = CleanupPlan {
            options: options.clone(),
            ..CleanupPlan::default()
        };

        // Opening System details only needs the cheap Docker estimate.
        if options.scope.as_deref() != Some("full") {
            return plan;
        }

        // The sweeper runs on every platform now: cache paths are discovered
        // per OS and Trash uses the native recycle bin on Linux/Windows.
        {
            let config = self
                .settings
                .read()
                .map(|guard| guard.cleanup.clone())
                .unwrap_or_default();
            if config.roots.is_empty() {
                plan.message = Some("Add a project root in Settings to scan for cleanup targets".into());
            }

            let caches = match self.tool_availability.write() {
                Ok(mut guard) => tools::tool_caches(&config, &mut guard),
                Err(_) => tools::tool_caches(&config, &mut HashMap::new()),
            };
            for cache in &caches {
                if !cache.available || cache.size_bytes == 0 {
                    continue;
                }
                // A rule without a native prune command (Xcode DerivedData)
                // becomes a directory target; everything else uses the
                // tool's own cache command. Both are declarative.
                let native_prune = !cache.clean_args.is_empty();
                let action = if native_prune {
                    CleanupAction::Native {
                        program: cache.program.into(),
                        args: cache.clean_args.iter().map(|value| (*value).into()).collect(),
                    }
                } else {
                    CleanupAction::Trash { path: cache.cache_path.clone() }
                };
                let reason = if cache.id == "cargo" {
                    "Downloaded .crate archives — re-fetchable; registry/src and registry/index are left intact".into()
                } else if native_prune {
                    format!("Pruned with `{} {}`", cache.program, cache.clean_args.join(" "))
                } else {
                    "Rebuilt on demand; moved to Trash".into()
                };
                let risk = if cache.category == "ide-cache" { "medium" } else { "safe" };
                let label = if cache.category == "ide-cache" {
                    cache.label.to_string()
                } else {
                    format!("{} cache", cache.label)
                };
                plan.targets.push(CleanupTarget {
                    id: target_id(cache.category, &cache.cache_path),
                    source: "cleanup".into(),
                    category: cache.category.into(),
                    label,
                    path: cache.cache_path.clone(),
                    size_bytes: cache.size_bytes,
                    action,
                    risk: risk.into(),
                    reason,
                    enabled: true,
                    project: None,
                });
            }

            // pnpm keeps one store per major version but `pnpm store prune`
            // only touches the store of the pnpm on PATH. Other `vN` stores
            // are not pruned at all, so surface them as separate, manual-only
            // targets instead of inflating the active store's estimate.
            if config.is_enabled("cache:pnpm") {
                if let Some(active) = caches
                    .iter()
                    .find(|cache| cache.id == "pnpm" && cache.path_resolved)
                    .map(|cache| cache.cache_path.as_path())
                {
                    let stores = tools::pnpm_version_stores(&tools::pnpm_store_root(), Some(active));
                    plan.targets.extend(stale_store_targets(stores));
                }
            }

            // The refresh command scans with progress and fills this cache
            // before building the plan, so we normally do no IO here.
            let scan = match self.project_scan.read() {
                Ok(guard) if guard.scanned_at_unix > 0 => guard.clone(),
                _ => discovery::scan_projects(&config),
            };
            for project in scan.projects {
                for artifact in project.artifacts {
                    let is_python = matches!(artifact.kind.as_str(), "venv" | "python-cache");
                    let required = if is_python { config.python_idle_days } else { config.idle_days };
                    let eligible = !project.excluded
                        && project.idle_days >= required
                        && project.git_clean;
                    let reason = if project.excluded {
                        "Project is excluded or protected".into()
                    } else if !project.git_clean {
                        "Project has uncommitted changes".into()
                    } else if project.idle_days < required {
                        format!("Project active in the last {} days", project.idle_days)
                    } else {
                        format!("Idle {} days · clean working tree", project.idle_days)
                    };
                    let category = if is_python { "python" } else { "artifact" };
                    plan.targets.push(CleanupTarget {
                        id: target_id(category, &artifact.path),
                        source: "cleanup".into(),
                        category: category.into(),
                        label: format!("{} · {}", project.name, artifact.kind),
                        path: artifact.path.clone(),
                        size_bytes: artifact.size_bytes,
                        action: CleanupAction::Trash { path: artifact.path },
                        risk: "medium".into(),
                        reason,
                        enabled: eligible,
                        project: Some(project.name.clone()),
                    });
                }

                if project.worktree && project.git_clean && config.is_enabled("git:worktrees") {
                    let usable = safety::worktree_safe(&project.root);
                    plan.targets.push(CleanupTarget {
                        id: target_id("worktree", &project.root),
                        source: "cleanup".into(),
                        category: "worktree".into(),
                        label: format!("{} · worktree", project.name),
                        path: project.root.clone(),
                        size_bytes: 0,
                        action: CleanupAction::WorktreeRemove { root: project.root.clone() },
                        risk: "high".into(),
                        reason: if usable {
                            "Clean, merged branch with no unpushed commits".into()
                        } else {
                            "Not eligible: dirty, unmerged or unpushed work".into()
                        },
                        enabled: usable,
                        project: Some(project.name.clone()),
                    });
                }

                if project.root.join(".git").exists() && config.is_enabled("git:maintenance") {
                    plan.targets.push(CleanupTarget {
                        id: target_id("git-gc", &project.root),
                        source: "cleanup".into(),
                        category: "git-gc".into(),
                        label: format!("{} · git maintenance", project.name),
                        path: project.root.clone(),
                        size_bytes: 0,
                        action: CleanupAction::GitGc { root: project.root.clone() },
                        risk: "safe".into(),
                        reason: "Runs git maintenance run (safe on a dirty tree)".into(),
                        enabled: true,
                        project: Some(project.name.clone()),
                    });
                }
            }

            for entry in category_rows(&plan.targets) {
                plan.categories.push(entry);
            }
            plan.available = !plan.targets.is_empty();
            let enabled: u64 = plan
                .targets
                .iter()
                .filter(|target| target.enabled)
                .map(|target| target.size_bytes)
                .sum();
            plan.total_reclaimable_bytes = enabled;
            plan
        }
    }
}

fn target_id(prefix: &str, path: &Path) -> String {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    format!("{prefix}:{:016x}", hasher.finish())
}

/// Inactive pnpm stores are reproducible caches, but they may still be used
/// by another installed pnpm version. They are `high` risk so "Select safe"
/// and the unattended sweeper never touch them without an explicit decision.
fn stale_store_targets(stores: Vec<tools::VersionedStore>) -> Vec<CleanupTarget> {
    stores
        .into_iter()
        .map(|store| CleanupTarget {
            id: target_id("stale-cache", &store.path),
            source: "cleanup".into(),
            category: "stale-cache".into(),
            label: format!("pnpm store v{} (inactive)", store.version),
            path: store.path.clone(),
            size_bytes: store.size_bytes,
            action: CleanupAction::Trash { path: store.path },
            risk: "high".into(),
            reason: "Not the store used by pnpm on PATH — moved to Trash; rebuilt by a future install with that pnpm version".into(),
            enabled: true,
            project: None,
        })
        .collect()
}

fn category_rows(targets: &[CleanupTarget]) -> Vec<CleanupCategory> {
    let definitions = [
        ("cache", "Tool caches", "safe", "Pruned with the tool's own cache command."),
        ("artifact", "Build output", "medium", "Moved to Trash; only idle projects with a clean git tree."),
        ("python", "Python environments", "medium", "Virtualenvs and Python caches in idle projects."),
        ("ide-cache", "IDE caches", "medium", "Moved to Trash; rebuilt on demand."),
        ("worktree", "Git worktrees", "high", "Only clean, merged worktrees with no unpushed commits."),
        ("git-gc", "Git maintenance", "safe", "Runs git maintenance run in each project."),
    ];
    definitions
        .iter()
        .filter_map(|(id, label, risk, reason)| {
            let matching: Vec<&CleanupTarget> = targets.iter().filter(|target| target.category == *id).collect();
            if matching.is_empty() {
                return None;
            }
            let bytes: u64 = matching.iter().filter(|target| target.enabled).map(|target| target.size_bytes).sum();
            Some(CleanupCategory {
                id: (*id).into(),
                label: (*label).into(),
                action_id: String::new(),
                confirm_message: None,
                count: matching.len(),
                bytes,
                reclaimable_bytes: bytes,
                destructive: *risk == "high",
                detail: Some(format!("{} targets · {} available", matching.len(), matching.iter().filter(|target| target.enabled).count())),
                source: "cleanup".into(),
                path: None,
                risk: (*risk).into(),
                reason: Some((*reason).into()),
            })
        })
        .collect()
}

impl Integration for CleanupIntegration {
    fn id(&self) -> &'static str {
        "cleanup"
    }

    fn inventory(&self) -> Result<Vec<Item>> {
        Ok(Vec::new())
    }

    fn actions(&self, _item: &Item) -> Vec<ActionSpec> {
        Vec::new()
    }

    fn execute(&self, _item: &Item, action: &str, _ctx: &ExecContext) -> Result<ActionResult> {
        Ok(ActionResult::err(format!("Cleanup target '{action}' must run through execute_cleanup")))
    }

    fn cleanup_plan(&self, options: &CleanupOptions) -> Result<CleanupPlan> {
        Ok(self.build_plan(options))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_ids_are_stable_and_prefixed() {
        let path = Path::new("/tmp/example/node_modules");
        let first = target_id("artifact", path);
        assert_eq!(first, target_id("artifact", path));
        assert!(first.starts_with("artifact:"));
        assert_ne!(first, target_id("artifact", Path::new("/tmp/other/node_modules")));
    }

    #[test]
    fn inactive_pnpm_stores_are_manual_only() {
        let stores = vec![tools::VersionedStore {
            version: 11,
            path: Path::new("/tmp/pnpm/store/v11").to_path_buf(),
            size_bytes: 4096,
        }];
        let targets = stale_store_targets(stores);
        assert_eq!(targets.len(), 1);
        let target = &targets[0];
        assert_eq!(target.category, "stale-cache");
        assert_eq!(target.risk, "high");
        assert!(target.label.contains("v11"));
        assert_eq!(target.size_bytes, 4096);
        assert!(matches!(target.action, CleanupAction::Trash { .. }));
    }
}
