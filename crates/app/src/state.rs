use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8};
use std::sync::{Arc, RwLock};

use tauri::{AppHandle, Manager};

use devvisor_core::actions::ActionExecutor;
use devvisor_core::registry::Registry;
use devvisor_core::scanner::Scanner;
use devvisor_core::settings::Settings;
use devvisor_core::traits::{FrameworkAdapter, Integration, Platform};
use devvisor_core::types::{
    ActivityEvent, AutoCleanupReport, CleanupPlan, CleanupTarget, DiskUsage, Inventory,
    ManualCleanupReport, MetricSample, ProjectScan, SystemMetrics,
};

use crate::icons::{self, IconCache};

/// The exact type registered with `App::manage`. Every reader must use this
/// alias; asking Tauri for `AppState` directly returns `None`.
pub type ManagedState = Arc<AppState>;

/// Tracks cleanup refreshes *per scope*. The Cleanup page opens both the
/// dev-environment plan (`full`) and the container-engine plan (`docker`) at
/// once, so a request for one scope must never invalidate an in-flight refresh
/// of the other. Within a single scope the newest request still wins.
#[derive(Debug, Default)]
pub struct CleanupRefreshState {
    inner: RwLock<CleanupRefreshInner>,
}

#[derive(Debug, Default)]
struct CleanupRefreshInner {
    /// Generation of the newest request for each scope.
    generations: HashMap<String, u64>,
    /// Scopes with an in-flight refresh. A superseded task still counts until
    /// it exits; the single UI busy flag stays true while any scope is working.
    in_flight: HashMap<String, u32>,
}

impl CleanupRefreshState {
    /// Register the start of a refresh for `scope` and return its generation.
    pub fn begin(&self, scope: &str) -> u64 {
        let mut inner = self.inner.write().unwrap_or_else(|error| error.into_inner());
        let generation = inner.generations.entry(scope.to_string()).or_insert(0);
        *generation += 1;
        let generation = *generation;
        *inner.in_flight.entry(scope.to_string()).or_insert(0) += 1;
        generation
    }

    /// True only while `generation` is still the newest request for `scope`.
    pub fn is_current(&self, scope: &str, generation: u64) -> bool {
        self.inner
            .read()
            .map(|inner| inner.generations.get(scope).copied() == Some(generation))
            .unwrap_or(false)
    }

    /// Mark a refresh finished. Returns `true` when no scope is refreshing any
    /// more, so the caller can emit the single "finished" UI event once.
    pub fn finish(&self, scope: &str) -> bool {
        let mut inner = self.inner.write().unwrap_or_else(|error| error.into_inner());
        if let Some(count) = inner.in_flight.get_mut(scope) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                inner.in_flight.remove(scope);
            }
        }
        inner.in_flight.is_empty()
    }

    pub fn is_refreshing(&self) -> bool {
        self.inner
            .read()
            .map(|inner| !inner.in_flight.is_empty())
            .unwrap_or(false)
    }
}

/// Single lookup path for managed state, used by commands and the tray.
pub fn from_app(app: &AppHandle) -> Option<ManagedState> {
    app.try_state::<ManagedState>().map(|state| state.inner().clone())
}

pub struct AppState {
    /// App-data directory resolved in setup; local manifests live here.
    pub app_data_dir: RwLock<Option<PathBuf>>,
    pub inventory: RwLock<Inventory>,
    pub disk_usage: RwLock<DiskUsage>,
    pub system_metrics: RwLock<SystemMetrics>,
    pub scanner: Arc<Scanner>,
    pub executor: Arc<ActionExecutor>,
    pub integrations: Arc<Registry<dyn Integration>>,
    /// Project icons keyed by path + mtime so the 2-second poll does not
    /// re-read and re-encode the same favicon on every scan.
    pub icon_cache: IconCache,
    pub refresh_requested: AtomicBool,
    /// Set on shutdown so the health probe worker can stop between ticks.
    pub health_stop: AtomicBool,
    /// The one in-memory source of truth for persisted settings. The scanner,
    /// executor and poller each hold a clone so edits take effect immediately.
    pub settings: Arc<RwLock<Settings>>,
    /// Targets produced by the last preview, keyed by id for safe execution.
    pub cleanup_targets: RwLock<HashMap<String, CleanupTarget>>,
    /// Last published plans, keyed by scope (`docker` / `full`). Reads are
    /// instant; all expensive work happens in a background task.
    pub cleanup_plans: RwLock<HashMap<String, CleanupPlan>>,
    pub cleanup_refresh: CleanupRefreshState,
    pub cleanup_refreshed_at: RwLock<u64>,
    /// Shared caches so the sweeper integration never repeats expensive work.
    pub project_scan: Arc<RwLock<ProjectScan>>,
    pub tool_availability: Arc<RwLock<HashMap<String, bool>>>,
    /// Opt-in flag for Podman's native libpod pod API, shared with the engine
    /// integration so a Settings edit applies on the next scan.
    pub podman_native: Arc<AtomicBool>,

    /// Low-storage worker state. The audit history is both in memory (instant
    /// UI reads) and appended to a JSONL file in the app-data folder.
    pub auto_cleanup_running: AtomicBool,
    pub auto_cleanup_stop: AtomicBool,
    /// Consecutive ticks with free storage at or below the threshold.
    pub auto_cleanup_low_ticks: AtomicU32,
    pub auto_cleanup_last_run_unix: AtomicU64,
    pub auto_cleanup_history: RwLock<Vec<AutoCleanupReport>>,
    /// Set by setup once the app-data directory is known.
    pub auto_history_dir: RwLock<Option<PathBuf>>,

    /// Manual cleanup runs. Same bounded JSONL pattern as auto history, but a
    /// separate file so a manual undo never disturbs the auto audit trail.
    pub manual_cleanup_history: RwLock<Vec<ManualCleanupReport>>,
    pub manual_history_dir: RwLock<Option<PathBuf>>,

    /// Bounded session history of metric samples per server id. The poller
    /// pushes one sample per scan; a copy is published with each Inventory so
    /// the UI gets sparklines through the existing `inventory_updated` event.
    pub metrics_history: RwLock<HashMap<String, VecDeque<MetricSample>>>,
    /// Consecutive unhealthy health probes per server id. Only a confirmed
    /// transition (two strikes) may produce a notification.
    pub health_strikes: RwLock<HashMap<String, u8>>,
    /// Sustained-threshold evaluation state, keyed by server id. Holds the
    /// first time a breach was seen so recovery can be reported once.
    pub threshold_state: RwLock<HashMap<String, crate::thresholds::BreachState>>,
    /// Local activity log: the in-memory mirror is instant to read, the
    /// directory is set in setup once app-data is known.
    pub activity_log: RwLock<Vec<ActivityEvent>>,
    pub activity_dir: RwLock<Option<PathBuf>>,

    /// Session-only stop flags for streaming `status` / `logs` commands, keyed
    /// by item id. A newer stream for the same item replaces the older flag.
    pub log_streams: RwLock<HashMap<String, Arc<AtomicBool>>>,

    /// Break reminders. `paused` is a session-only manual toggle; `snoozed_until`
    /// is a one-shot unix deadline; `generation` is bumped whenever settings or
    /// snooze state change so the worker restarts its countdowns.
    pub wellness_paused: AtomicBool,
    pub wellness_snoozed_until_unix: AtomicU64,
    pub wellness_generation: AtomicU64,
    /// A break currently in progress, shown as a countdown in the menu bar.
    /// `wellness_break_kind` is 0 for none, 1 for eye, 2 for walk; the matching
    /// `ends_at_unix` deadline is written before the kind on start and cleared
    /// after the kind on dismiss, so a reader never sees a half-updated break.
    pub wellness_break_kind: AtomicU8,
    pub wellness_break_ends_unix: AtomicU64,
}

pub fn build_state(
    platform: Arc<dyn Platform>,
    adapters: Arc<Registry<dyn FrameworkAdapter>>,
    integrations: Arc<Registry<dyn Integration>>,
    settings: Arc<RwLock<Settings>>,
    project_scan: Arc<RwLock<ProjectScan>>,
    tool_availability: Arc<RwLock<HashMap<String, bool>>>,
    podman_native: Arc<AtomicBool>,
) -> AppState {
    let scanner = Arc::new(Scanner::new(
        platform.clone(),
        adapters.clone(),
        integrations.clone(),
        settings.clone(),
    ));
    let executor = Arc::new(ActionExecutor::new(
        platform,
        integrations.clone(),
        adapters.clone(),
        settings.clone(),
    ));
    AppState {
        app_data_dir: RwLock::new(None),
        inventory: RwLock::new(Inventory::default()),
        disk_usage: RwLock::new(DiskUsage::default()),
        system_metrics: RwLock::new(SystemMetrics::default()),
        scanner,
        executor,
        integrations,
        icon_cache: icons::new_cache(),
        refresh_requested: AtomicBool::new(true),
        health_stop: AtomicBool::new(false),
        settings,
        cleanup_targets: RwLock::new(HashMap::new()),
        cleanup_plans: RwLock::new(HashMap::new()),
        cleanup_refresh: CleanupRefreshState::default(),
        cleanup_refreshed_at: RwLock::new(0),
        project_scan,
        tool_availability,
        podman_native,
        auto_cleanup_running: AtomicBool::new(false),
        auto_cleanup_stop: AtomicBool::new(false),
        auto_cleanup_low_ticks: AtomicU32::new(0),
        auto_cleanup_last_run_unix: AtomicU64::new(0),
        auto_cleanup_history: RwLock::new(Vec::new()),
        auto_history_dir: RwLock::new(None),
        manual_cleanup_history: RwLock::new(Vec::new()),
        manual_history_dir: RwLock::new(None),
        metrics_history: RwLock::new(HashMap::new()),
        health_strikes: RwLock::new(HashMap::new()),
        threshold_state: RwLock::new(HashMap::new()),
        activity_log: RwLock::new(Vec::new()),
        activity_dir: RwLock::new(None),
        log_streams: RwLock::new(HashMap::new()),
        wellness_paused: AtomicBool::new(false),
        wellness_snoozed_until_unix: AtomicU64::new(0),
        wellness_generation: AtomicU64::new(0),
        wellness_break_kind: AtomicU8::new(0),
        wellness_break_ends_unix: AtomicU64::new(0),
    }
}

/// Project roots with a dev server currently running in them. Used to refuse
/// cleaning an active project even if its files look idle.
pub fn running_project_roots(inventory: &Inventory) -> Vec<PathBuf> {
    inventory.servers.iter().map(|server| server.cwd.clone()).collect()
}

/// All UI rows in the current snapshot. `Inventory.items` already contains
/// server rows (normalized by the scanner) plus integration rows.
pub fn all_items(inventory: &Inventory) -> Vec<devvisor_core::types::Item> {
    inventory.items.clone()
}

/// Register a fresh stop flag for one item's stream. Replacing an older flag
/// means a stale "Stop" can never cancel a newer tail for the same row.
pub fn begin_log_stream(state: &ManagedState, item_id: &str) -> Arc<AtomicBool> {
    let flag = Arc::new(AtomicBool::new(false));
    if let Ok(mut streams) = state.log_streams.write() {
        streams.insert(item_id.to_string(), flag.clone());
    }
    flag
}

/// Signal the current stream for an item to stop. Returns whether one existed.
pub fn stop_log_stream(state: &ManagedState, item_id: &str) -> bool {
    let flag = state
        .log_streams
        .read()
        .ok()
        .and_then(|streams| streams.get(item_id).cloned());
    if let Some(flag) = flag {
        flag.store(true, std::sync::atomic::Ordering::SeqCst);
        true
    } else {
        false
    }
}

/// Remove a finished stream's stop flag so a later "Stop" cannot touch it.
pub fn finish_log_stream(state: &ManagedState, item_id: &str) {
    if let Ok(mut streams) = state.log_streams.write() {
        streams.remove(item_id);
    }
}

pub fn stop_all_log_streams(state: &ManagedState) {
    if let Ok(streams) = state.log_streams.read() {
        for flag in streams.values() {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_docker_refresh_does_not_invalidate_a_full_refresh() {
        let refresh = CleanupRefreshState::default();
        let full = refresh.begin("full");
        let docker = refresh.begin("docker");

        // This was the regression: the single global counter made `full` stale
        // as soon as `docker` was requested, so the dev-environment plan was
        // never published when the Cleanup view opened both at once.
        assert!(refresh.is_current("full", full));
        assert!(refresh.is_current("docker", docker));
        assert!(refresh.is_refreshing());
    }

    #[test]
    fn within_one_scope_the_newest_request_wins() {
        let refresh = CleanupRefreshState::default();
        let first = refresh.begin("full");
        let second = refresh.begin("full");

        assert!(!refresh.is_current("full", first));
        assert!(refresh.is_current("full", second));
        // The other scope is untouched.
        assert!(!refresh.is_current("docker", 1));
    }

    #[test]
    fn finished_is_reported_only_when_no_scope_is_refreshing() {
        let refresh = CleanupRefreshState::default();
        let full = refresh.begin("full");
        let _docker = refresh.begin("docker");

        assert!(!refresh.finish("docker"));
        assert!(refresh.is_refreshing());
        assert!(refresh.is_current("full", full));

        assert!(refresh.finish("full"));
        assert!(!refresh.is_refreshing());
    }

    #[test]
    fn a_superseded_task_still_counts_as_in_flight_until_it_exits() {
        let refresh = CleanupRefreshState::default();
        let first = refresh.begin("full");
        let _second = refresh.begin("full");

        // The older task returns early but must still call finish.
        assert!(!refresh.finish("full"));
        assert!(refresh.is_refreshing());
        assert!(!refresh.is_current("full", first));

        assert!(refresh.finish("full"));
        assert!(!refresh.is_refreshing());
    }
}
