//! Background worker for low-storage cleanup.
//!
//! The 2-second inventory poll already refreshes free storage. This worker
//! watches that value, applies the pure policy in `devvisor_cleanup::auto`,
//! and — when triggered — runs the same plan/select/execute path a manual
//! sweep uses. Every pass writes an audit record to the history file.

use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

use chrono::{DateTime, Duration as ChronoDuration, Local, TimeZone};
use tauri::{AppHandle, Emitter};

use devvisor_core::types::{
    AutoCleanupConfig, AutoCleanupReport, AutoDeletedEntry, CleanupAction, CleanupOptions,
};
use devvisor_core::util::{format_bytes, now_unix};
use devvisor_cleanup::auto;

use crate::cleanup_service::{build_plan, execute_validated_targets, publish_scan, scan_with_cache};
use crate::state::ManagedState;
use crate::{EVENT_AUTO_CLEANUP_FINISHED, EVENT_AUTO_CLEANUP_STARTED, EVENT_SYSTEM_METRICS_UPDATED};

/// Wake every 30 seconds. The debounce setting is expressed in these ticks.
const TICK: Duration = Duration::from_secs(30);
const MAX_HISTORY: usize = 200;

/// Show a native notification when a pass finishes.
fn notify_completion(app: &AppHandle, report: &AutoCleanupReport) {
    let freed = format_bytes(report.freed_bytes);
    let body = if report.dry_run {
        format!("Simulated {} targets · {freed} would be affected", report.target_count)
    } else if report.failures.is_empty() {
        format!("Freed {freed} across {} targets", report.target_count)
    } else {
        format!("Freed {freed} · {} targets skipped", report.failures.len())
    };
    crate::notifications::show_notification(app, "Devvisor auto cleanup", body);
}

/// Pure, wall-clock schedule helpers. The clock is supplied by the caller so
/// the slot arithmetic is testable; chrono's `Local` converts unix seconds to
/// the user's timezone. Fixed 24-hour steps may drift an hour across a DST
/// boundary, which is acceptable for a maintenance slot.
fn local_at(unix: u64) -> DateTime<Local> {
    Local
        .timestamp_opt(unix as i64, 0)
        .single()
        .unwrap_or_else(Local::now)
}

fn schedule_period(config: &AutoCleanupConfig) -> ChronoDuration {
    ChronoDuration::days(if config.schedule_mode == "weekly" { 7 } else { 1 })
}

fn slot_after(base: DateTime<Local>, config: &AutoCleanupConfig) -> DateTime<Local> {
    let naive = base.date_naive().and_hms_opt(config.schedule_hour as u32, 0, 0);
    let candidate = naive
        .and_then(|value| Local.from_local_datetime(&value).single())
        .unwrap_or_else(|| base.clone());
    let period = schedule_period(config);
    let mut slot = candidate;
    while slot.timestamp() <= base.timestamp() {
        slot += period;
    }
    slot
}

fn schedule_base(config: &AutoCleanupConfig, last_run_unix: u64, now: DateTime<Local>) -> DateTime<Local> {
    // Never run: anchor one period back so today's slot can still be due.
    if last_run_unix == 0 {
        now - schedule_period(config)
    } else {
        local_at(last_run_unix)
    }
}

pub fn schedule_due(config: &AutoCleanupConfig, last_run_unix: u64, now_unix: u64) -> bool {
    if config.schedule_mode != "daily" && config.schedule_mode != "weekly" {
        return false;
    }
    let now = local_at(now_unix);
    let base = schedule_base(config, last_run_unix, now.clone());
    slot_after(base, config).timestamp() <= now.timestamp()
}

pub fn next_scheduled_unix(config: &AutoCleanupConfig, last_run_unix: u64, now_unix: u64) -> u64 {
    if config.schedule_mode != "daily" && config.schedule_mode != "weekly" {
        return 0;
    }
    let now = local_at(now_unix);
    let base = schedule_base(config, last_run_unix, now.clone());
    let period = schedule_period(config);
    let mut next = slot_after(base, config);
    while next.timestamp() <= now.timestamp() {
        next += period;
    }
    next.timestamp().max(0) as u64
}

pub fn start_auto_worker(app: AppHandle, state: ManagedState) {
    thread::Builder::new()
        .name("devvisor-auto-cleanup".into())
        .spawn(move || loop {
            if state.auto_cleanup_stop.load(Ordering::Relaxed) {
                break;
            }
            tick(&app, &state);
            thread::sleep(TICK);
        })
        .expect("failed to spawn auto-cleanup worker");
}

fn tick(app: &AppHandle, state: &ManagedState) {
    let (enabled, monitoring, auto_config, cleanup_config) = {
        let Ok(settings) = state.settings.read() else { return };
        (
            settings.auto_cleanup.enabled,
            settings.general.monitoring_enabled,
            settings.auto_cleanup.clone(),
            settings.cleanup.clone(),
        )
    };
    // Monitoring off means no fresh free-storage reading, so a pass cannot be
    // evaluated safely. The status command reports this as a blocked reason.
    if !enabled || !monitoring {
        state.auto_cleanup_low_ticks.store(0, Ordering::Relaxed);
        return;
    }

    // Never act on a placeholder metric: a failed platform readout would
    // otherwise look like zero bytes free and trigger a false cleanup.
    let metrics = state.system_metrics.read().map(|guard| guard.clone()).unwrap_or_default();
    if !metrics.available || metrics.disk_total_bytes == 0 {
        return;
    }
    let free_bytes = metrics.disk_free_bytes;
    let low = free_bytes <= auto_config.threshold_bytes();
    let ticks = if low {
        state.auto_cleanup_low_ticks.fetch_add(1, Ordering::Relaxed) + 1
    } else {
        state.auto_cleanup_low_ticks.store(0, Ordering::Relaxed);
        0
    };

    let now = now_unix();
    let last = state.auto_cleanup_last_run_unix.load(Ordering::Relaxed);
    let due = schedule_due(&auto_config, last, now);
    let decision = auto::decide(
        free_bytes,
        &auto_config,
        ticks,
        now.saturating_sub(last),
        cleanup_config.dry_run,
        state.auto_cleanup_running.load(Ordering::Relaxed),
        due,
    );
    if decision.should_run() {
        // A scheduled slot with plenty of free space is recorded as such; a
        // low-storage pass keeps the original label.
        let triggered_by = if due && !low { "schedule" } else { "threshold" };
        let _ = app.emit(EVENT_AUTO_CLEANUP_STARTED, serde_json::json!({ "triggered_by": triggered_by }));
        if let Err(error) = run_pass(app, state, triggered_by) {
            let _ = app.emit(EVENT_AUTO_CLEANUP_FINISHED, serde_json::json!({ "error": error }));
        }
    }
}

/// Run one cleanup pass. This is also used by the UI's "Run now" button, with
/// `triggered_by = "manual"`, so the two paths cannot drift apart.
pub fn run_pass(app: &AppHandle, state: &ManagedState, triggered_by: &str) -> Result<AutoCleanupReport, String> {
    if let Ok(settings) = state.settings.read() {
        if !settings.general.monitoring_enabled {
            return Err("Turn on Monitoring in Settings to run cleanup".into());
        }
    }
    if state
        .auto_cleanup_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("A cleanup pass is already running".into());
    }
    let result = run_pass_inner(app, state, triggered_by);
    state.auto_cleanup_running.store(false, Ordering::SeqCst);
    result
}

fn run_pass_inner(app: &AppHandle, state: &ManagedState, triggered_by: &str) -> Result<AutoCleanupReport, String> {
    let (auto_config, cleanup_config) = {
        let settings = state.settings.read().map_err(|error| error.to_string())?;
        (settings.auto_cleanup.clone(), settings.cleanup.clone())
    };
    let dry_run = cleanup_config.dry_run;
    let started = now_unix();
    let free_before = state.system_metrics.read().map(|guard| guard.disk_free_bytes).unwrap_or(0);

    let progress_app = app.clone();
    let progress = move |current: usize, total: usize, label: &str| {
        let _ = progress_app.emit(
            crate::EVENT_CLEANUP_SCAN_PROGRESS,
            serde_json::json!({ "current": current, "total": total, "label": label }),
        );
    };

    // Refresh project sizes first so selection sees the current state of the
    // filesystem; the scan is shared with the UI cache.
    let scan = scan_with_cache(state, true, &progress);
    publish_scan(app, &scan);

    let options = CleanupOptions {
        scope: Some("full".into()),
        ..CleanupOptions::default()
    };
    let plan = build_plan(&options, state, &progress);
    let running_roots = state
        .inventory
        .read()
        .map(|guard| crate::state::running_project_roots(&guard))
        .unwrap_or_default();

    let estimated: u64 = plan
        .targets
        .iter()
        .filter(|target| target.enabled)
        .map(|target| target.size_bytes)
        .sum();
    let (selected, skipped) = auto::select_targets(
        &plan,
        &auto_config,
        &cleanup_config,
        &running_roots,
        started,
    );

    // Re-check eligibility immediately before execution. The first pass may
    // have taken seconds while a scan ran, and a project can become active.
    let guard_config = cleanup_config.clone();
    let guard_auto = auto_config.clone();
    let guard_roots = running_roots.clone();
    let extra_guard = move |target: &devvisor_core::types::CleanupTarget| {
        auto::is_auto_eligible(target, &guard_auto, &guard_config, &guard_roots, now_unix())
    };
    let outcome = execute_validated_targets(state, app, &selected, dry_run, Some(&extra_guard));

    let mut failures = outcome.failures;
    failures.extend(skipped);

    let succeeded: Vec<&devvisor_core::types::CleanupTarget> = selected
        .iter()
        .filter(|target| outcome.succeeded.contains(&target.id))
        .collect();
    let deleted: Vec<AutoDeletedEntry> = if dry_run {
        Vec::new()
    } else {
        succeeded
            .iter()
            .map(|target| {
                let path = match &target.action {
                    CleanupAction::Delete { path } | CleanupAction::Trash { path } => path.clone(),
                    _ => target.path.clone(),
                };
                AutoDeletedEntry {
                    path,
                    label: target.label.clone(),
                    category: target.category.clone(),
                    size_bytes: target.size_bytes,
                }
            })
            .collect()
    };

    // Refresh the free-storage readout so the report shows bytes after the
    // pass rather than a stale 2-second-old value.
    let free_after = match state.scanner.platform.system_metrics() {
        Ok(metrics) => {
            if let Ok(mut guard) = state.system_metrics.write() {
                *guard = metrics.clone();
            }
            let _ = app.emit(EVENT_SYSTEM_METRICS_UPDATED, &metrics);
            metrics.disk_free_bytes
        }
        Err(_) => free_before,
    };

    let finished = now_unix();
    let report = AutoCleanupReport {
        id: format!("{}-{}", started, std::process::id()),
        started_at_unix: started,
        finished_at_unix: finished,
        triggered_by: triggered_by.into(),
        dry_run,
        threshold_gb: auto_config.threshold_gb,
        free_before_bytes: free_before,
        free_after_bytes: free_after,
        estimated_bytes: estimated,
        freed_bytes: outcome.freed_bytes,
        target_count: succeeded.len(),
        failures,
        deleted,
    };

    state.auto_cleanup_last_run_unix.store(finished, Ordering::Relaxed);
    state.auto_cleanup_low_ticks.store(0, Ordering::Relaxed);
    if let Ok(mut guard) = state.auto_cleanup_history.write() {
        guard.push(report.clone());
        let length = guard.len();
        if length > MAX_HISTORY {
            guard.drain(..length - MAX_HISTORY);
        }
    }
    let dir = state.auto_history_dir.read().map(|guard| guard.clone()).unwrap_or_default();
    if let Some(dir) = dir {
        if let Err(error) = crate::auto_history::append(&dir, &report) {
            eprintln!("Could not persist auto-cleanup history: {error}");
        }
    }
    let _ = app.emit(EVENT_AUTO_CLEANUP_FINISHED, &report);
    if auto_config.notify_on_complete {
        notify_completion(app, &report);
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Timelike;

    fn config(mode: &str, hour: u8) -> AutoCleanupConfig {
        AutoCleanupConfig {
            schedule_mode: mode.into(),
            schedule_hour: hour,
            ..AutoCleanupConfig::default()
        }
    }

    #[test]
    fn schedule_off_never_due_and_has_no_next_slot() {
        let off = config("off", 3);
        let now = local_at(1_700_000_000);
        assert!(!schedule_due(&off, 0, now.timestamp() as u64));
        assert_eq!(next_scheduled_unix(&off, 0, now.timestamp() as u64), 0);
    }

    #[test]
    fn daily_slot_becomes_due_at_the_chosen_local_hour() {
        let daily = config("daily", 3);
        // Midnight local: today's 03:00 slot is still ahead.
        let midnight = local_at(1_700_000_000)
            .date_naive()
            .and_hms_opt(0, 0, 0)
            .and_then(|value| Local.from_local_datetime(&value).single())
            .unwrap();
        let now = midnight.timestamp() as u64;
        let last = now - 3600; // ran just before midnight
        assert!(!schedule_due(&daily, last, now));
        let next = next_scheduled_unix(&daily, last, now);
        assert!(next > now);
        assert_eq!(local_at(next).hour(), 3);
        // Two hours past the slot: due, with the next slot one day later.
        let due_at = next + 2 * 3600;
        assert!(schedule_due(&daily, last, due_at));
        assert!(next_scheduled_unix(&daily, last, due_at) > due_at);
    }

    #[test]
    fn weekly_slot_waits_a_week_after_a_run() {
        let weekly = config("weekly", 3);
        let last = 1_700_000_000u64;
        let slot = slot_after(local_at(last), &weekly);
        assert!(slot.timestamp() > last as i64);
        assert!(slot.timestamp() <= last as i64 + 7 * 86_400);
        assert_eq!(local_at(slot.timestamp() as u64).hour(), 3);
        assert!(!schedule_due(&weekly, last, last + 3600));
        assert!(schedule_due(&weekly, last, slot.timestamp() as u64 + 60));
    }
}
