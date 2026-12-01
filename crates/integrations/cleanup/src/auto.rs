//! Policy for unattended, low-storage cleanup.
//!
//! Auto mode is deliberately stricter than the manual sweeper:
//! * only the four reviewed categories in `AUTO_CLEANUP_CATEGORIES` may run;
//! * worktrees and any `high`-risk target are always excluded;
//! * every target still passes the manual `revalidate()` gates;
//! * artifacts touched recently (an install/build in progress) are skipped;
//! * removable paths become `CleanupAction::Delete` so space is actually
//!   reclaimed, and the caller records each one in the audit manifest.

use std::path::PathBuf;

use devvisor_core::types::{
    AutoCleanupConfig, CleanupAction, CleanupConfig, CleanupPlan, CleanupTarget,
};

use crate::discovery::dir_newest_mtime;
use crate::safety::revalidate;

/// Why the worker did (or did not) start a pass. The strings are shown in the
/// UI's auto-cleanup status card, so keep them short and human-readable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Trigger,
    Disabled(String),
    Waiting(String),
}

impl Decision {
    pub fn should_run(&self) -> bool {
        matches!(self, Decision::Trigger)
    }

    pub fn reason(&self) -> Option<&str> {
        match self {
            Decision::Trigger => None,
            Decision::Disabled(reason) | Decision::Waiting(reason) => Some(reason),
        }
    }
}

/// Pure trigger logic: no IO, no clock, no shared state. The worker supplies
/// the current free bytes, debounce counter, cooldown age and (wall-clock)
/// schedule decision. A scheduled slot replaces only the low-storage trigger;
/// enabled, dry-run, running and cooldown still apply, and target selection
/// keeps every safety gate.
pub fn decide(
    free_bytes: u64,
    config: &AutoCleanupConfig,
    low_ticks: u32,
    seconds_since_last_run: u64,
    dry_run: bool,
    running: bool,
    schedule_due: bool,
) -> Decision {
    if !config.enabled {
        return Decision::Disabled("Auto cleanup is off in Settings".into());
    }
    if dry_run {
        return Decision::Disabled("Dry-run mode is on in Settings".into());
    }
    if running {
        return Decision::Waiting("A cleanup pass is already running".into());
    }
    let cooldown_secs = config.cooldown_hours.saturating_mul(3600) as u64;
    if seconds_since_last_run < cooldown_secs {
        let hours = (cooldown_secs - seconds_since_last_run + 3599) / 3600;
        return Decision::Waiting(format!("Cooling down — next pass in about {hours}h"));
    }
    if schedule_due {
        return Decision::Trigger;
    }
    if free_bytes > config.threshold_bytes() {
        return Decision::Waiting("Free storage is above the threshold".into());
    }
    if low_ticks < config.low_ticks_required {
        return Decision::Waiting("Waiting for consecutive low-storage checks".into());
    }
    Decision::Trigger
}

/// Turn a manual (recoverable) target into its permanent auto-mode form.
/// Native cache prunes are already safe and permanent, so they pass through.
pub fn to_auto_target(target: &CleanupTarget) -> CleanupTarget {
    let mut converted = target.clone();
    let path = match &target.action {
        CleanupAction::Trash { path } | CleanupAction::Delete { path } => Some(path.clone()),
        _ => None,
    };
    if let Some(path) = path {
        converted.action = CleanupAction::Delete { path };
    }
    converted
}

fn recent(path: &PathBuf, guard_secs: u64, now: u64) -> bool {
    if guard_secs == 0 {
        return false;
    }
    dir_newest_mtime(path)
        .map(|stamp| now.saturating_sub(stamp) < guard_secs)
        .unwrap_or(false)
}

/// Re-check a target immediately before an unattended deletion. Returns a
/// human-readable reason when it must be skipped.
pub fn is_auto_eligible(
    target: &CleanupTarget,
    auto: &AutoCleanupConfig,
    cleanup: &CleanupConfig,
    running_roots: &[PathBuf],
    now: u64,
) -> Result<(), String> {
    if !target.enabled {
        return Err("Target is disabled".into());
    }
    if !auto.is_category_allowed(&target.category) {
        return Err(format!("Category '{}' is not enabled for auto cleanup", target.category));
    }
    // Defence in depth: even a hand-edited settings file cannot turn these on.
    if matches!(target.category.as_str(), "worktree" | "git-gc") {
        return Err("Worktrees and git maintenance are never auto-cleaned".into());
    }
    if target.risk == "high" {
        return Err("High-risk target".into());
    }

    // The manual gates (roots, exclusions, .devvisor-keep, running server,
    // clean tree, idle days, worktree hygiene) apply unchanged.
    revalidate(target, cleanup, running_roots)?;

    let guard_secs = auto.recent_mtime_guard_minutes.saturating_mul(60) as u64;
    let path = match &target.action {
        CleanupAction::Trash { path } | CleanupAction::Delete { path } => Some(path),
        _ => None,
    };
    if let Some(path) = path {
        if recent(path, guard_secs, now) {
            return Err("Modified recently — probably still in use".into());
        }
    }
    Ok(())
}

/// Select the largest eligible targets first, stopping once the configured
/// reclaim goal is met so a single low-storage event cannot strip everything.
pub fn select_targets(
    plan: &CleanupPlan,
    auto: &AutoCleanupConfig,
    cleanup: &CleanupConfig,
    running_roots: &[PathBuf],
    now: u64,
) -> (Vec<CleanupTarget>, Vec<String>) {
    let mut candidates: Vec<&CleanupTarget> = plan.targets.iter().collect();
    candidates.sort_by(|left, right| right.size_bytes.cmp(&left.size_bytes));

    let goal = auto.reclaim_target_bytes();
    let mut selected = Vec::new();
    let mut skipped = Vec::new();
    let mut estimated = 0u64;
    for target in candidates {
        if estimated > 0 && estimated >= goal {
            break;
        }
        match is_auto_eligible(target, auto, cleanup, running_roots, now) {
            Ok(()) => {
                estimated = estimated.saturating_add(target.size_bytes);
                selected.push(to_auto_target(target));
            }
            Err(reason) => skipped.push(format!("{}: {reason}", target.label)),
        }
    }
    (selected, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn auto_config() -> AutoCleanupConfig {
        AutoCleanupConfig { enabled: true, ..AutoCleanupConfig::default() }
    }

    fn home_cache_path() -> PathBuf {
        // Same resolution as `tools::home()`: GitHub's Windows runners set
        // USERPROFILE but not HOME, and the eligibility gates require cache
        // paths to be under the home directory.
        PathBuf::from(
            std::env::var("HOME")
                .or_else(|_| std::env::var("USERPROFILE"))
                .unwrap_or_else(|_| "/tmp".into()),
        )
        .join(".npm")
    }

    fn target(category: &str, risk: &str, size: u64) -> CleanupTarget {
        CleanupTarget {
            id: format!("{category}-{size}"),
            source: "cleanup".into(),
            category: category.into(),
            label: format!("target {size}"),
            path: home_cache_path(),
            size_bytes: size,
            action: CleanupAction::Native { program: "npm".into(), args: vec!["cache".into()] },
            risk: risk.into(),
            reason: String::new(),
            enabled: true,
            project: None,
        }
    }

    #[test]
    fn decide_requires_every_safety_gate() {
        let config = auto_config();
        assert_eq!(decide(0, &config, 2, 100_000, false, false, false), Decision::Trigger);
        assert!(matches!(decide(0, &AutoCleanupConfig::default(), 2, 100_000, false, false, false), Decision::Disabled(_)));
        assert!(matches!(decide(0, &config, 2, 100_000, true, false, false), Decision::Disabled(_)));
        assert!(matches!(decide(0, &config, 2, 100_000, false, true, false), Decision::Waiting(_)));
        assert!(matches!(decide(0, &config, 2, 0, false, false, false), Decision::Waiting(_)));
        assert!(matches!(decide(2_000_000_000, &config, 2, 100_000, false, false, false), Decision::Waiting(_)));
        assert!(matches!(decide(0, &config, 1, 100_000, false, false, false), Decision::Waiting(_)));
    }

    #[test]
    fn scheduled_pass_replaces_only_the_storage_trigger() {
        let config = auto_config();
        // Due schedule triggers even with plenty of free storage and no low ticks.
        assert_eq!(decide(u64::MAX, &config, 0, 100_000, false, false, true), Decision::Trigger);
        // Dry-run, running and cooldown still win over a due schedule.
        assert!(matches!(decide(u64::MAX, &config, 0, 100_000, true, false, true), Decision::Disabled(_)));
        assert!(matches!(decide(u64::MAX, &config, 0, 100_000, false, true, true), Decision::Waiting(_)));
        assert!(matches!(decide(u64::MAX, &config, 0, 0, false, false, true), Decision::Waiting(_)));
    }

    #[test]
    fn worktrees_and_high_risk_targets_are_never_auto_eligible() {
        let auto = auto_config();
        let cleanup = CleanupConfig::default();
        let worktree = target("worktree", "high", 500);
        assert!(is_auto_eligible(&worktree, &auto, &cleanup, &[], 0).is_err());
        let high = target("artifact", "high", 500);
        assert!(is_auto_eligible(&high, &auto, &cleanup, &[], 0).is_err());
    }

    #[test]
    fn category_switch_is_honoured() {
        let mut auto = auto_config();
        auto.allowed_categories.insert("artifact".into(), false);
        let artifact = target("artifact", "medium", 500);
        assert!(is_auto_eligible(&artifact, &auto, &CleanupConfig::default(), &[], 0).is_err());
    }

    #[test]
    fn selection_prefers_largest_and_respects_reclaim_goal() {
        let auto = AutoCleanupConfig {
            reclaim_target_gb: 0.000_000_1, // 100 bytes: stop after the first target
            ..auto_config()
        };
        let plan = CleanupPlan {
            targets: vec![
                target("cache", "safe", 100),
                target("cache", "safe", 900),
            ],
            ..CleanupPlan::default()
        };
        let (selected, _) = select_targets(&plan, &auto, &CleanupConfig::default(), &[], 0);
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].size_bytes, 900);
    }

    #[test]
    fn trash_targets_become_permanent_deletes() {
        let original = target("artifact", "medium", 100);
        let trashed = CleanupTarget {
            action: CleanupAction::Trash { path: home_cache_path() },
            ..original.clone()
        };
        let converted = to_auto_target(&trashed);
        assert!(matches!(converted.action, CleanupAction::Delete { .. }));
        assert!(matches!(to_auto_target(&original).action, CleanupAction::Native { .. }));
    }

    #[test]
    fn recent_artifact_is_skipped() {
        let root = home_cache_path().join(format!("devvisor-auto-test-{}", devvisor_core::util::now_unix()));
        let artifact = root.join("node_modules");
        std::fs::create_dir_all(&artifact).unwrap();
        let payload = artifact.join("big.bin");
        std::fs::write(&payload, vec![0u8; 4096]).unwrap();
        let config = CleanupConfig { roots: vec![root.clone()], ..CleanupConfig::default() };
        // ide-cache targets skip the git-clean gate but still get the recent
        // modification guard, which is exactly what this test exercises.
        let mut artifact_target = target("ide-cache", "medium", 100);
        artifact_target.path = artifact.clone();
        artifact_target.action = CleanupAction::Trash { path: artifact.clone() };
        let auto = auto_config();

        let now = devvisor_core::util::now_unix();
        assert!(is_auto_eligible(&artifact_target, &auto, &config, &[], now).is_err());

        let old = now - 60 * 60;
        let file = std::fs::File::options().write(true).open(&payload).unwrap();
        file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(old)).unwrap();
        assert!(is_auto_eligible(&artifact_target, &auto, &config, &[], now).is_ok());

        let _ = std::fs::remove_dir_all(&root);
    }
}
