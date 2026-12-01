//! Background worker that probes framework health endpoints.
//!
//! The 2-second inventory poll must never wait on a socket, so probes run on
//! their own thread. Results land in the shared `HealthCache`; the scanner
//! reads them on the next scan and a change requests an immediate refresh so
//! the UI updates without waiting for the next poll. Every verdict change is
//! recorded in the local activity log; only confirmed changes may notify.

use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

use tauri::AppHandle;

use devvisor_core::health;
use devvisor_core::types::{ActivityKind, HealthStatus};

use crate::activity;
use crate::state::ManagedState;

/// Wake once a second; individual probes are rate-limited by the cache TTL.
const TICK: Duration = Duration::from_secs(1);
/// Per-probe connection/read budget. A hung dev server cannot stall the worker.
const PROBE_TIMEOUT: Duration = Duration::from_millis(1_500);
const DEFAULT_TTL_MS: u64 = 5_000;
/// Two consecutive unhealthy verdicts before an alert: a single flaky probe
/// must never page the user.
const CONFIRM_STRIKES: u8 = 2;

/// Pure notification decision. `strikes` counts consecutive unhealthy probes
/// including the current one. Both directions need a confirmed outage, so a
/// one-probe dip and its immediate recovery produce activity entries but no
/// notification spam.
pub fn should_notify(previous: Option<HealthStatus>, next: HealthStatus, strikes: u8) -> bool {
    if strikes < CONFIRM_STRIKES {
        return false;
    }
    matches!(
        (previous, next),
        (Some(HealthStatus::Healthy), HealthStatus::Unhealthy)
            | (Some(HealthStatus::Unhealthy), HealthStatus::Healthy)
    )
}

fn label(status: HealthStatus) -> &'static str {
    match status {
        HealthStatus::Unknown => "unknown",
        HealthStatus::Healthy => "healthy",
        HealthStatus::Unhealthy => "unhealthy",
        HealthStatus::Unsupported => "unsupported",
    }
}

pub fn start_health_worker(app: AppHandle, state: ManagedState) {
    thread::Builder::new()
        .name("devvisor-health".into())
        .spawn(move || loop {
            if state.health_stop.load(Ordering::Relaxed) {
                break;
            }

            let (monitoring, ttl_ms, notify) = state
                .settings
                .read()
                .map(|settings| {
                    (
                        settings.general.monitoring_enabled,
                        settings.general.health_interval_ms,
                        settings.monitoring.notify_on_health_change,
                    )
                })
                .unwrap_or((true, DEFAULT_TTL_MS, false));

            // Health probes are part of the single monitoring switch; there is
            // deliberately no second switch that could leave them silently off.
            if !monitoring {
                // Do not keep showing a verdict that is no longer being
                // refreshed; rows fall back to `unknown` until probes resume.
                if state.scanner.health_cache.clear() {
                    state.refresh_requested.store(true, Ordering::Relaxed);
                }
                if let Ok(mut strikes) = state.health_strikes.write() {
                    strikes.clear();
                }
                thread::sleep(TICK);
                continue;
            }

            let inventory = state.inventory.read().map(|guard| guard.clone()).unwrap_or_default();
            let targets = health::targets(&inventory, &state.scanner.adapters);

            // Drop verdicts and strike counters for servers that disappeared,
            // so a PID reused on a different port cannot show a stale healthy
            // dot or inherit an old outage.
            let live: HashSet<String> = targets.iter().map(|target| target.id.clone()).collect();
            state.scanner.health_cache.retain(&live);
            if let Ok(mut strikes) = state.health_strikes.write() {
                strikes.retain(|id, _| live.contains(id));
            }

            let ttl = Duration::from_millis(ttl_ms);
            let mut changed = false;
            for target in targets {
                if !state.scanner.health_cache.stale(&target.id, ttl) {
                    continue;
                }
                let status = health::probe(&target, PROBE_TIMEOUT);
                let previous = state.scanner.health_cache.get(&target.id);
                if previous == Some(status) {
                    continue;
                }

                let strikes = if status == HealthStatus::Unhealthy {
                    let mut guard = state.health_strikes.write().ok();
                    let count = guard
                        .as_mut()
                        .map(|strikes| {
                            let entry = strikes.entry(target.id.clone()).or_insert(0);
                            *entry = entry.saturating_add(1);
                            *entry
                        })
                        .unwrap_or(CONFIRM_STRIKES);
                    count
                } else {
                    if let Ok(mut guard) = state.health_strikes.write() {
                        guard.remove(&target.id);
                    }
                    CONFIRM_STRIKES
                };

                activity::record(
                    &state,
                    Some(&app),
                    activity::event(
                        ActivityKind::HEALTH,
                        Some(&target.id),
                        format!("Health change · {}", target.url),
                        format!(
                            "{} → {}",
                            previous.map(label).unwrap_or("unknown"),
                            label(status)
                        ),
                    ),
                );
                if notify && should_notify(previous, status, strikes) {
                    crate::notifications::show_notification(
                        &app,
                        "Devvisor · health change",
                        format!("{} is now {}", target.url, label(status)),
                    );
                }
                state.scanner.health_cache.set(&target.id, status);
                changed = true;
            }
            if changed {
                // The poller publishes the refreshed Inventory; emitting a
                // partial payload here would break the webview's typed listener.
                state.refresh_requested.store(true, Ordering::Relaxed);
            }

            thread::sleep(TICK);
        })
        .expect("failed to spawn health worker");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_failed_probe_does_not_notify() {
        assert!(!should_notify(
            Some(HealthStatus::Healthy),
            HealthStatus::Unhealthy,
            1
        ));
    }

    #[test]
    fn two_consecutive_failures_notify_on_both_transitions() {
        assert!(should_notify(
            Some(HealthStatus::Healthy),
            HealthStatus::Unhealthy,
            2
        ));
        assert!(should_notify(
            Some(HealthStatus::Unhealthy),
            HealthStatus::Healthy,
            2
        ));
    }

    #[test]
    fn unrelated_and_unknown_transitions_are_silent() {
        assert!(!should_notify(None, HealthStatus::Unhealthy, 5));
        assert!(!should_notify(
            Some(HealthStatus::Unknown),
            HealthStatus::Healthy,
            5
        ));
        assert!(!should_notify(
            Some(HealthStatus::Healthy),
            HealthStatus::Healthy,
            5
        ));
    }
}
