//! Shared cleanup plumbing used by both the UI commands and the low-storage
//! worker. Keeping plan building and target execution here means auto mode
//! goes through exactly the same code path as a manual sweep.

use std::sync::atomic::Ordering;

use tauri::{AppHandle, Emitter};

use devvisor_core::types::{
    CleanupOptions, CleanupPlan, CleanupTarget, ProjectScan,
};
use devvisor_core::util::now_unix;
use devvisor_cleanup::discovery::ProgressFn;

use crate::state::ManagedState;
use crate::{EVENT_CLEANUP_PROGRESS, EVENT_CLEANUP_SCAN_UPDATED};

pub(crate) fn scan_with_cache(state: &ManagedState, force: bool, progress: &ProgressFn) -> ProjectScan {
    let cached = state.project_scan.read().map(|guard| guard.clone()).unwrap_or_default();
    if !force
        && cached.scanned_at_unix > 0
        && now_unix().saturating_sub(cached.scanned_at_unix) < 60
    {
        return cached;
    }
    let config = state.settings.read().map(|guard| guard.cleanup.clone()).unwrap_or_default();
    let scan = devvisor_cleanup::discovery::scan_projects_with_progress(&config, progress);
    if let Ok(mut guard) = state.project_scan.write() {
        *guard = scan.clone();
    }
    scan
}

/// Aggregate each integration's contribution into one plan. The cheap Docker
/// estimate and the full dev-environment scan both flow through here.
pub(crate) fn build_plan(options: &CleanupOptions, state: &ManagedState, _progress: &ProgressFn) -> CleanupPlan {
    let mut plan = CleanupPlan {
        options: options.clone(),
        ..CleanupPlan::default()
    };
    for integration in state.integrations.list() {
        let Ok(part) = integration.cleanup_plan(options) else { continue };
        if !part.available {
            continue;
        }
        plan.available = true;
        plan.categories.extend(part.categories);
        plan.targets.extend(part.targets);
        if let Some(message) = part.message {
            plan.message = Some(match plan.message.take() {
                Some(existing) => format!("{existing}; {message}"),
                None => message,
            });
        }
    }

    let docker_safe: u64 = plan
        .categories
        .iter()
        .filter(|category| category.source != "cleanup" && !category.destructive)
        .map(|category| category.reclaimable_bytes)
        .sum();
    let docker_all = docker_safe
        + plan
            .categories
            .iter()
            .filter(|category| category.source != "cleanup" && category.destructive)
            .map(|category| category.reclaimable_bytes)
            .sum::<u64>();
    let target_safe: u64 = plan
        .targets
        .iter()
        .filter(|target| target.enabled && target.risk != "high")
        .map(|target| target.size_bytes)
        .sum();
    let target_high: u64 = plan
        .targets
        .iter()
        .filter(|target| target.enabled && target.risk == "high")
        .map(|target| target.size_bytes)
        .sum();
    plan.total_reclaimable_bytes = docker_safe + target_safe;
    plan.total_including_volumes_bytes = docker_all + target_safe + target_high;
    plan
}

pub(crate) fn publish_plan(state: &ManagedState, options: &CleanupOptions, plan: &CleanupPlan) {
    let scope = options.scope.clone().unwrap_or_else(|| "docker".into());
    if scope == "full" {
        if let Ok(mut guard) = state.cleanup_targets.write() {
            guard.clear();
            for target in &plan.targets {
                guard.insert(target.id.clone(), target.clone());
            }
        }
    }
    if let Ok(mut guard) = state.cleanup_plans.write() {
        guard.insert(scope, plan.clone());
    }
    if let Ok(mut guard) = state.cleanup_refreshed_at.write() {
        *guard = now_unix();
    }
}

pub(crate) fn publish_scan(app: &AppHandle, scan: &ProjectScan) {
    let _ = app.emit(EVENT_CLEANUP_SCAN_UPDATED, scan);
}

/// The result of executing a batch of already-selected targets.
#[derive(Debug, Default)]
pub(crate) struct ExecutionOutcome {
    pub freed_bytes: u64,
    pub failures: Vec<String>,
    /// Ids that succeeded, in execution order. The auto worker uses these to
    /// build its audit manifest.
    pub succeeded: Vec<String>,
}

/// Revalidate and execute a set of targets. Used unchanged by manual cleanup
/// and by the low-storage worker; `extra_guard` lets auto mode add its
/// recent-modification check without duplicating the execution code.
pub(crate) fn execute_validated_targets(
    state: &ManagedState,
    app: &AppHandle,
    targets: &[CleanupTarget],
    dry_run: bool,
    extra_guard: Option<&dyn Fn(&CleanupTarget) -> Result<(), String>>,
) -> ExecutionOutcome {
    let config = state.settings.read().map(|guard| guard.cleanup.clone()).unwrap_or_default();
    let inventory = state.inventory.read().map(|guard| guard.clone()).unwrap_or_default();
    let running = crate::state::running_project_roots(&inventory);

    let mut outcome = ExecutionOutcome::default();
    for (index, target) in targets.iter().enumerate() {
        let _ = app.emit(
            EVENT_CLEANUP_PROGRESS,
            serde_json::json!({ "current": index + 1, "total": targets.len(), "label": target.label }),
        );
        if let Err(message) = devvisor_cleanup::safety::revalidate(target, &config, &running) {
            outcome.failures.push(format!("{}: {message}", target.label));
            continue;
        }
        if let Some(guard) = extra_guard {
            if let Err(message) = guard(target) {
                outcome.failures.push(format!("{}: {message}", target.label));
                continue;
            }
        }
        match devvisor_cleanup::exec::execute_target(target, dry_run) {
            Ok(bytes) => {
                outcome.freed_bytes = outcome.freed_bytes.saturating_add(bytes);
                outcome.succeeded.push(target.id.clone());
            }
            Err(message) => outcome.failures.push(format!("{}: {message}", target.label)),
        }
    }
    // Free disk changed; make the next inventory tick pick it up immediately.
    state.refresh_requested.store(true, Ordering::Relaxed);
    outcome
}
