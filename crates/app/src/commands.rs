use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::Ordering;

use devvisor_core::settings::Settings;
use devvisor_core::types::{
    ActivityEvent, ActionResult, ActionSpec, AutoCleanupReport, AutoCleanupStatus, CleanupConfig,
    CleanupOptions, CleanupPlan, CleanupSnapshot, DiskUsage, Inventory, ManualCleanupEntry,
    ManualCleanupReport, ProjectScan, SocketView, StorageCategory, StorageProjectSummary,
    StorageSnapshot, SystemMetrics, UiEnvironment,
};
use devvisor_core::util::now_unix;
use devvisor_menubar::{MenuBarApp, MenuBarStatus};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::actions::perform_action;
use crate::activation;
use crate::autocleanup;
use crate::manual_history;
use crate::cleanup_service::{
    build_plan, execute_validated_targets, publish_plan, publish_scan, scan_with_cache,
};
use crate::profiles::ImportPreview;
use crate::state::{all_items, stop_log_stream as signal_log_stop, ManagedState};
use crate::{
    EVENT_CLEANUP_PLAN_UPDATED, EVENT_CLEANUP_REFRESH_FINISHED, EVENT_CLEANUP_SCAN_PROGRESS,
    EVENT_MANUAL_CLEANUP_FINISHED,
};

/// Progress reporter shared by every cleanup scan entry point. Takes an owned
/// `AppHandle` so it can be moved into a blocking task.
fn scan_progress_callback(app: AppHandle) -> impl Fn(usize, usize, &str) + Send + 'static {
    move |current: usize, total: usize, label: &str| {
        let _ = app.emit(
            EVENT_CLEANUP_SCAN_PROGRESS,
            serde_json::json!({ "current": current, "total": total, "label": label }),
        );
    }
}

/// OS and native theme hint, read once by the webview when it starts so the
/// default appearance can follow the platform. The user can override both
/// through Settings; nothing here is persisted.
#[tauri::command]
pub fn get_ui_environment(app: AppHandle) -> UiEnvironment {
    let theme = app
        .get_webview_window("main")
        .and_then(|window| window.theme().ok())
        .map(|theme| match theme {
            tauri::Theme::Dark => "dark",
            tauri::Theme::Light => "light",
            _ => "system",
        })
        .unwrap_or("system")
        .to_string();
    UiEnvironment {
        os: os_name().to_string(),
        theme,
    }
}

#[cfg(target_os = "macos")]
fn os_name() -> &'static str {
    "macos"
}

#[cfg(target_os = "linux")]
fn os_name() -> &'static str {
    "linux"
}

#[cfg(target_os = "windows")]
fn os_name() -> &'static str {
    "windows"
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
fn os_name() -> &'static str {
    "macos"
}

#[tauri::command]
pub fn list_inventory(state: State<'_, ManagedState>) -> Inventory {
    state.inventory.read().map(|guard| guard.clone()).unwrap_or_default()
}

/// Recent local activity, newest last. Both filters are optional so the view
/// can show everything by default and narrow to a kind or a smaller tail.
#[tauri::command]
pub fn get_activity(
    limit: Option<usize>,
    kind: Option<String>,
    state: State<'_, ManagedState>,
) -> Vec<ActivityEvent> {
    let mut entries = state.activity_log.read().map(|guard| guard.clone()).unwrap_or_default();
    if let Some(kind) = kind {
        entries.retain(|entry| entry.kind == kind);
    }
    if let Some(limit) = limit {
        if entries.len() > limit {
            entries.drain(..entries.len() - limit);
        }
    }
    entries
}

/// Explicit, user-confirmed clearing of the local history. Removes both the
/// in-memory mirror and the JSONL file; the next entry starts a fresh log.
#[tauri::command]
pub fn clear_activity(state: State<'_, ManagedState>) -> ActionResult {
    if let Ok(mut guard) = state.activity_log.write() {
        guard.clear();
    }
    let dir = state.activity_dir.read().map(|guard| guard.clone()).unwrap_or_default();
    if let Some(dir) = dir {
        if let Err(error) = crate::activity::clear(&dir) {
            return ActionResult::err(format!("Could not clear activity history: {error}"));
        }
    }
    ActionResult::ok("Local activity history cleared")
}

/// Listening sockets for the Ports segment. Runs off the webview thread like
/// every other socket listing; no new privilege is involved.
#[tauri::command]
pub async fn list_sockets(state: State<'_, ManagedState>) -> Result<Vec<SocketView>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || list_sockets_sync(&state))
        .await
        .map_err(|error| format!("Port scan failed: {error}"))
}

fn list_sockets_sync(state: &ManagedState) -> Vec<SocketView> {
    let (whitelist, monitoring) = state
        .settings
        .read()
        .map(|guard| (guard.general.port_whitelist.clone(), guard.general.monitoring_enabled))
        .unwrap_or_default();
    if !monitoring {
        return Vec::new();
    }
    let mut sockets = state.scanner.platform.listen_sockets().unwrap_or_default();
    sockets.retain(|socket| {
        socket.port >= 1024
            || whitelist.contains(&socket.port)
    });
    let mut views = Vec::new();
    let mut seen = HashSet::new();
    for socket in sockets {
        if socket.pid < state.scanner.platform.min_pid() || !seen.insert((socket.pid, socket.port)) {
            continue;
        }
        let Ok(process) = state.scanner.platform.process(socket.pid) else { continue };
        // Never present another account's process as an actionable port row.
        if let Some(current) = devvisor_core::actions::current_user() {
            if !process.user.eq_ignore_ascii_case(&current) {
                continue;
            }
        }
        let project = devvisor_core::scanner::detect_project(&process.cwd);
        let kind = state
            .scanner
            .adapters
            .best_match(&process, &project)
            .map(|adapter| adapter.display_name().to_string())
            .unwrap_or_else(|| "Unknown".into());
        views.push(SocketView {
            port: socket.port,
            addr: socket.addr,
            pid: socket.pid,
            owner: process.user,
            kind,
        });
    }
    views.sort_by_key(|view| (view.port, view.pid));
    views
}

/// Stop by port when no inventory item owns the socket. This is not a raw kill
/// path: `validate_target` re-reads the live process and re-checks cmdline,
/// start time, runtime allowlist and user before any signal is sent.
#[tauri::command]
pub async fn stop_pid(
    pid: u32,
    state: State<'_, ManagedState>,
) -> Result<ActionResult, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || stop_pid_sync(pid, &state))
        .await
        .map_err(|error| format!("Stop task failed: {error}"))
}

fn stop_pid_sync(pid: u32, state: &ManagedState) -> ActionResult {
    let inventory = state.inventory.read().map(|guard| guard.clone()).unwrap_or_default();
    if let Err(error) = state.executor.validate_target(pid, &inventory) {
        return ActionResult::err(error.to_string());
    }
    match state.scanner.platform.terminate_tree(pid, &devvisor_core::types::StopPolicy::default()) {
        Ok(()) => {
            state.refresh_requested.store(true, Ordering::Relaxed);
            ActionResult::ok(format!("Stopped validated process tree rooted at {pid}"))
        }
        Err(error) => ActionResult::err(error.to_string()),
    }
}

#[tauri::command]
pub fn describe_actions(item_id: String, state: State<'_, ManagedState>) -> Vec<ActionSpec> {
    let inventory = state.inventory.read();
    let Ok(inventory) = inventory else { return Vec::new() };
    all_items(&inventory)
        .into_iter()
        .find(|item| item.id == item_id)
        .map(|item| item.actions)
        .unwrap_or_default()
}

#[tauri::command]
pub fn get_disk_usage(state: State<'_, ManagedState>) -> DiskUsage {
    state.disk_usage.read().map(|guard| guard.clone()).unwrap_or_default()
}

#[tauri::command]
pub fn get_system_metrics(state: State<'_, ManagedState>) -> SystemMetrics {
    state.system_metrics.read().map(|guard| guard.clone()).unwrap_or_default()
}

/// Explicit preview (kept for API compatibility). The UI normally uses the
/// cached snapshot + background refresh instead.
#[tauri::command]
pub async fn preview_cleanup(
    params: Option<HashMap<String, String>>,
    state: State<'_, ManagedState>,
    app: AppHandle,
) -> Result<CleanupPlan, String> {
    let state = state.inner().clone();
    let options = CleanupOptions::from_params(&params.unwrap_or_default());
    let progress = scan_progress_callback(app.clone());
    let plan = tauri::async_runtime::spawn_blocking(move || {
        let plan = build_plan(&options, &state, &progress);
        publish_plan(&state, &options, &plan);
        plan
    })
    .await
    .map_err(|error| error.to_string())?;
    Ok(plan)
}

/// Cheap, in-memory read used the moment a view opens — no IO, no blocking.
#[tauri::command]
pub fn get_cleanup_snapshot(state: State<'_, ManagedState>) -> CleanupSnapshot {
    let plans = state.cleanup_plans.read().map(|guard| guard.clone()).unwrap_or_default();
    let project_scan = state.project_scan.read().map(|guard| guard.clone()).unwrap_or_default();
    CleanupSnapshot {
        docker_plan: plans.get("docker").cloned().unwrap_or_default(),
        full_plan: plans.get("full").cloned().unwrap_or_default(),
        project_scan,
        refreshing: state.cleanup_refresh.is_refreshing(),
        refreshed_at_unix: state.cleanup_refreshed_at.read().map(|guard| *guard).unwrap_or(0),
    }
}

/// Starts a background refresh and returns immediately. Results are delivered
/// by events; a generation counter makes sure only the newest request wins.
#[tauri::command]
pub async fn refresh_cleanup(
    params: Option<HashMap<String, String>>,
    state: State<'_, ManagedState>,
    app: AppHandle,
) -> Result<(), String> {
    let state = state.inner().clone();
    let options = CleanupOptions::from_params(&params.unwrap_or_default());
    let scope = options.scope.clone().unwrap_or_else(|| "docker".into());
    // Generations are per scope: the Cleanup view requests `full` and `docker`
    // together, and one must not cancel the other. Only a newer request for
    // the *same* scope supersedes this one.
    let generation = state.cleanup_refresh.begin(&scope);

    tauri::async_runtime::spawn_blocking(move || {
        let progress = scan_progress_callback(app.clone());
        let refresh = &state.cleanup_refresh;
        let current = || refresh.is_current(&scope, generation);

        let published = (|| {
            if scope == "full" {
                // Bail before the expensive filesystem walk when a newer full
                // request has already arrived.
                if !current() {
                    return false;
                }
                let scan = scan_with_cache(&state, true, &progress);
                if !current() {
                    return false;
                }
                publish_scan(&app, &scan);
            }

            if !current() {
                return false;
            }
            let plan = build_plan(&options, &state, &progress);
            if !current() {
                return false;
            }
            publish_plan(&state, &options, &plan);
            let _ = app.emit(
                EVENT_CLEANUP_PLAN_UPDATED,
                serde_json::json!({ "scope": scope, "plan": plan }),
            );
            true
        })();

        let _ = published;
        // Always release the in-flight slot, even when superseded. Emit the
        // single "finished" event only when no scope is refreshing any more.
        if refresh.finish(&scope) {
            let _ = app.emit(EVENT_CLEANUP_REFRESH_FINISHED, ());
        }
    });
    Ok(())
}

fn persist_settings(settings: &Settings, app: &AppHandle) -> Result<(), String> {
    let directory = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("No settings directory: {error}"))?;
    crate::config::save(&directory, settings)
        .map_err(|error| format!("Could not save settings: {error}"))
}

/// The full settings envelope. Every persisted value lives in this one file.
#[tauri::command]
pub fn get_settings(state: State<'_, ManagedState>) -> Settings {
    state.settings.read().map(|guard| guard.clone()).unwrap_or_default()
}

/// Validate, persist and apply the whole envelope. The sanitized copy is what
/// is stored, so the UI can show clamped/de-duplicated values immediately.
#[tauri::command]
pub fn update_settings(
    settings: Settings,
    state: State<'_, ManagedState>,
    app: AppHandle,
) -> ActionResult {
    let settings = settings.sanitized();
    let previous = state
        .settings
        .read()
        .map(|guard| guard.clone())
        .unwrap_or_default();
    // Compare sections as JSON so unrelated autosaves stay cheap: a reminder
    // toggle must not restart the scanner, and a cleanup edit must not restart
    // the wellness countdowns.
    let before = serde_json::to_value(&previous).ok();
    let after = serde_json::to_value(&settings).ok();
    let section_changed = |name: &str| match (&before, &after) {
        (Some(before), Some(after)) => before.get(name) != after.get(name),
        _ => true,
    };

    // Apply the OS registration before persisting: a rejected login item must
    // not leave the saved flag claiming something that did not happen. Only a
    // real change touches the OS, so saving unrelated sections stays cheap.
    if previous.general.launch_at_login != settings.general.launch_at_login {
        if let Err(error) = crate::autostart::apply(&app, settings.general.launch_at_login) {
            return ActionResult::err(error);
        }
    }
    if let Err(error) = persist_settings(&settings, &app) {
        return ActionResult::err(error);
    }
    if let Ok(mut guard) = state.settings.write() {
        *guard = settings.clone();
    }
    if section_changed("general") || section_changed("cleanup") || section_changed("auto_cleanup") {
        state.refresh_requested.store(true, Ordering::Relaxed);
    }
    // Podman's native pods are engine-scoped: flip the shared flag and rescan
    // so pod rows appear or disappear without a restart.
    if section_changed("integrations") {
        state.podman_native.store(settings.integrations.podman_native, Ordering::SeqCst);
        state.refresh_requested.store(true, Ordering::Relaxed);
    }
    // The reminder worker restarts both countdowns when its own settings change.
    if section_changed("wellness") {
        state.wellness_generation.fetch_add(1, Ordering::SeqCst);
    }
    // Disabling the feature must reveal the icons again, even if a collapse
    // was in progress when the settings were saved. An enabled envelope that
    // is not set to collapse at launch leaves the current bar untouched.
    if section_changed("menu_bar") {
        crate::menubar::apply_settings(&app, &settings);
    }
    // Every open surface keeps its own settings draft. Broadcasting the saved
    // envelope lets the detached window and a re-opened Settings view refresh
    // instead of holding a stale copy from before another window's edit.
    let _ = app.emit(crate::EVENT_SETTINGS_UPDATED, &settings);
    ActionResult::ok("Settings saved")
}

#[tauri::command]
pub fn get_cleanup_config(state: State<'_, ManagedState>) -> CleanupConfig {
    state.settings.read().map(|guard| guard.cleanup.clone()).unwrap_or_default()
}

/// Kept for API compatibility: merge a cleanup policy into the same settings
/// file rather than writing a second one.
#[tauri::command]
pub fn update_cleanup_config(
    config: CleanupConfig,
    state: State<'_, ManagedState>,
    app: AppHandle,
) -> ActionResult {
    let mut settings = state.settings.read().map(|guard| guard.clone()).unwrap_or_default();
    settings.cleanup = config;
    let settings = settings.sanitized();
    if let Err(error) = persist_settings(&settings, &app) {
        return ActionResult::err(error);
    }
    if let Ok(mut guard) = state.settings.write() {
        *guard = settings;
    }
    ActionResult::ok("Cleanup settings saved")
}

/// Send a sample notification so the user can verify OS delivery on this
/// machine independently of the reminder cadence. When sound is enabled the
/// sample also plays a chime, so this doubles as a full preview.
#[tauri::command]
pub fn send_test_notification(app: AppHandle, state: State<'_, ManagedState>) -> ActionResult {
    let sound_enabled = state
        .settings
        .read()
        .map(|settings| settings.wellness.sound_enabled)
        .unwrap_or(false);
    let shown = crate::notifications::show_notification(
        &app,
        "Devvisor · test notification",
        "If you can read this, desktop notifications are working.",
    );
    if shown && sound_enabled {
        crate::audio::play_reminder_sound(crate::audio::ReminderSound::Move);
    }
    ActionResult::ok("Test notification sent")
}

/// Audition a single reminder chime from Settings without sending a
/// notification or touching the reminder cadence.
#[tauri::command]
pub fn preview_reminder_sound(kind: &str) -> ActionResult {
    let sound = match kind {
        "eye" => crate::audio::ReminderSound::Eye,
        "move" => crate::audio::ReminderSound::Move,
        other => return ActionResult::err(format!("Unknown reminder sound: {other}")),
    };
    crate::audio::play_reminder_sound(sound);
    ActionResult::ok("Sound previewed")
}

/// Session-only state of the reminder worker, so the tray and popover can
/// reflect pause/snooze without persisting anything.
#[tauri::command]
pub fn get_wellness_state(state: State<'_, ManagedState>) -> serde_json::Value {
    let paused = state.wellness_paused.load(Ordering::SeqCst);
    let snoozed_until = state.wellness_snoozed_until_unix.load(Ordering::SeqCst);
    serde_json::json!({
        "paused": paused,
        "snoozed_until_unix": snoozed_until,
        "snoozed": snoozed_until > now_unix(),
    })
}

#[tauri::command]
pub fn set_wellness_paused(paused: bool, state: State<'_, ManagedState>) -> ActionResult {
    state.wellness_paused.store(paused, Ordering::SeqCst);
    state.wellness_generation.fetch_add(1, Ordering::SeqCst);
    ActionResult::ok(if paused { "Reminders paused" } else { "Reminders resumed" })
}

#[tauri::command]
pub fn snooze_wellness(state: State<'_, ManagedState>) -> ActionResult {
    state
        .wellness_snoozed_until_unix
        .store(now_unix() + crate::wellness::SNOOZE_SECONDS, Ordering::SeqCst);
    state.wellness_generation.fetch_add(1, Ordering::SeqCst);
    ActionResult::ok("Reminders snoozed for 1 hour")
}

/// Explicit project report. Also cached; delivered by events during a refresh.
#[tauri::command]
pub async fn scan_projects(
    force: Option<bool>,
    state: State<'_, ManagedState>,
    app: AppHandle,
) -> Result<ProjectScan, String> {
    let state = state.inner().clone();
    let progress = scan_progress_callback(app.clone());
    let scan = tauri::async_runtime::spawn_blocking(move || {
        scan_with_cache(&state, force.unwrap_or(false), &progress)
    })
    .await
    .map_err(|error| error.to_string())?;
    publish_scan(&app, &scan);
    Ok(scan)
}

#[tauri::command]
pub async fn execute_cleanup(
    target_ids: Vec<String>,
    dry_run: Option<bool>,
    state: State<'_, ManagedState>,
    app: AppHandle,
) -> Result<ActionResult, String> {
    let state = state.inner().clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        execute_batch(&state, &app, &target_ids, dry_run.unwrap_or(false))
    })
    .await
    .map_err(|error| format!("Cleanup task failed: {error}"))?;
    Ok(result)
}

fn execute_batch(
    state: &ManagedState,
    app: &AppHandle,
    ids: &[String],
    dry_run: bool,
) -> ActionResult {
    let started = now_unix();
    let config = state.settings.read().map(|guard| guard.cleanup.clone()).unwrap_or_default();
    if config.dry_run && !dry_run {
        return ActionResult::err("Dry-run mode is enabled in Settings");
    }
    let known = state.cleanup_targets.read().map(|guard| guard.clone()).unwrap_or_default();
    let mut targets = Vec::new();
    let mut failures = Vec::new();
    for id in ids {
        match known.get(id) {
            Some(target) => targets.push(target.clone()),
            None => failures.push(format!("Unknown target {id}")),
        }
    }

    let outcome = execute_validated_targets(state, app, &targets, dry_run, None);
    failures.extend(outcome.failures);
    let freed = outcome.freed_bytes;

    // Persist a full manifest of what was attempted and what succeeded. Only
    // successful `Trash` actions are restorable; everything else is recorded
    // so the run can still be audited.
    let entries: Vec<ManualCleanupEntry> = targets
        .iter()
        .filter(|target| outcome.succeeded.contains(&target.id))
        .map(ManualCleanupEntry::from_target)
        .collect();
    let report = ManualCleanupReport {
        id: format!("manual-{started}-{}", std::process::id()),
        started_at_unix: started,
        finished_at_unix: now_unix(),
        triggered_by: "manual".into(),
        dry_run,
        target_count: targets.len(),
        freed_bytes: freed,
        failures: failures.clone(),
        entries,
    };
    if let Some(directory) = state
        .manual_history_dir
        .read()
        .map(|guard| guard.clone())
        .unwrap_or_default()
    {
        if let Err(error) = manual_history::append(&directory, &report) {
            eprintln!("Could not append manual cleanup history: {error}");
        }
    }
    if let Ok(mut guard) = state.manual_cleanup_history.write() {
        guard.push(report.clone());
        let excess = guard.len().saturating_sub(100);
        if excess > 0 {
            guard.drain(..excess);
        }
    }
    let _ = app.emit(EVENT_MANUAL_CLEANUP_FINISHED, &report);

    let verb = if dry_run { "Simulated" } else { "Cleaned" };
    let message = if failures.is_empty() {
        format!("{verb} {} targets · about {:.1} GB affected", targets.len(), freed as f64 / 1_000_000_000.0)
    } else {
        format!("{verb} {} targets · {} failed", targets.len(), failures.len())
    };
    ActionResult {
        ok: failures.is_empty(),
        message,
        data: Some(serde_json::json!({
            "freed_bytes": freed,
            "failures": failures,
            "dry_run": dry_run,
            "report_id": report.id,
        })),
    }
}

/// Build the read-only storage dashboard from cached data only. No filesystem
/// walk here — the project scan and cleanup plan do that off the UI thread.
fn build_storage_snapshot(state: &ManagedState) -> StorageSnapshot {
    let metrics = state.system_metrics.read().map(|guard| guard.clone()).unwrap_or_default();
    let scan = state.project_scan.read().map(|guard| guard.clone()).unwrap_or_default();
    let plans = state.cleanup_plans.read().map(|guard| guard.clone()).unwrap_or_default();
    let plan = plans.get("full").cloned().unwrap_or_default();

    let mut categories: BTreeMap<String, StorageCategory> = BTreeMap::new();
    for category in plan.categories.iter().filter(|entry| entry.source == "cleanup") {
        let row = categories.entry(category.id.clone()).or_insert_with(|| StorageCategory {
            id: category.id.clone(),
            label: category.label.clone(),
            risk: category.risk.clone(),
            ..StorageCategory::default()
        });
        row.bytes = row.bytes.saturating_add(category.reclaimable_bytes);
        row.count += category.count;
    }
    if categories.is_empty() {
        for target in plan.targets.iter().filter(|target| target.enabled) {
            let row = categories.entry(target.category.clone()).or_insert_with(|| StorageCategory {
                id: target.category.clone(),
                label: devvisor_cleanup::stacks::stack_label(&target.category),
                risk: target.risk.clone(),
                ..StorageCategory::default()
            });
            row.bytes = row.bytes.saturating_add(target.size_bytes);
            row.count += 1;
        }
    }
    let mut category_rows: Vec<StorageCategory> = categories.into_values().collect();
    category_rows.sort_by(|left, right| right.bytes.cmp(&left.bytes));

    // From the same enabled targets that produce `reclaimable_bytes`, so the
    // project rows agree with the headline instead of showing raw discovery.
    let mut eligible_by_project: BTreeMap<String, u64> = BTreeMap::new();
    for target in plan.targets.iter().filter(|target| target.enabled) {
        if let Some(name) = &target.project {
            *eligible_by_project.entry(name.clone()).or_default() += target.size_bytes;
        }
    }
    let summarise = |project: &devvisor_core::types::DiscoveredProject| StorageProjectSummary {
        name: project.name.clone(),
        root: project.root.clone(),
        stack: devvisor_cleanup::stacks::stack_label(&project.stack),
        bytes: project.artifacts.iter().map(|artifact| artifact.size_bytes).sum(),
        eligible_bytes: eligible_by_project
            .get(&project.name)
            .copied()
            .unwrap_or(0),
        idle_days: project.idle_days,
        worktree: project.worktree,
        artifacts: project.artifacts.len(),
    };
    let mut projects: Vec<StorageProjectSummary> = scan.projects.iter().map(summarise).collect();
    projects.sort_by(|left, right| right.bytes.cmp(&left.bytes));
    let worktrees: Vec<StorageProjectSummary> = projects
        .iter()
        .filter(|project| project.worktree)
        .cloned()
        .collect();
    projects.truncate(8);

    StorageSnapshot {
        captured_at_unix: now_unix(),
        scan_at_unix: scan.scanned_at_unix,
        disk_total_bytes: metrics.disk_total_bytes,
        disk_used_bytes: metrics.disk_used_bytes,
        disk_free_bytes: metrics.disk_free_bytes,
        reclaimable_bytes: plan.total_reclaimable_bytes,
        categories: category_rows,
        projects,
        worktrees,
        errors: scan.errors,
    }
}

#[tauri::command]
pub fn get_storage_snapshot(state: State<'_, ManagedState>) -> StorageSnapshot {
    build_storage_snapshot(&state)
}

pub(crate) fn build_auto_status(state: &ManagedState) -> AutoCleanupStatus {
    let (auto_config, cleanup_config, monitoring_off) = {
        let settings = state.settings.read().map(|guard| guard.clone()).unwrap_or_default();
        (
            settings.auto_cleanup,
            settings.cleanup,
            !settings.general.monitoring_enabled,
        )
    };
    let now = now_unix();
    let last = state.auto_cleanup_last_run_unix.load(Ordering::Relaxed);
    let free = state.system_metrics.read().map(|guard| guard.disk_free_bytes).unwrap_or(0);
    let low_ticks = state.auto_cleanup_low_ticks.load(Ordering::Relaxed);
    let running = state.auto_cleanup_running.load(Ordering::Relaxed);
    let due = autocleanup::schedule_due(&auto_config, last, now);
    let decision = devvisor_cleanup::auto::decide(
        free,
        &auto_config,
        low_ticks,
        now.saturating_sub(last),
        cleanup_config.dry_run,
        running,
        due,
    );
    let cooldown_secs = auto_config.cooldown_hours.saturating_mul(3600) as u64;
    let blocked_reason = if monitoring_off {
        Some("Turn on Monitoring in Settings to allow cleanup".to_string())
    } else {
        decision.reason().map(|reason| reason.to_string())
    };
    AutoCleanupStatus {
        enabled: auto_config.enabled,
        running,
        low_ticks,
        last_run_unix: last,
        next_eligible_unix: last.saturating_add(cooldown_secs),
        next_scheduled_unix: autocleanup::next_scheduled_unix(&auto_config, last, now),
        last_report: state.auto_cleanup_history.read().map(|guard| guard.last().cloned()).unwrap_or_default(),
        blocked_reason,
        monitoring_off,
    }
}

#[tauri::command]
pub fn get_auto_cleanup_status(state: State<'_, ManagedState>) -> AutoCleanupStatus {
    build_auto_status(&state)
}

#[tauri::command]
pub fn get_auto_cleanup_history(state: State<'_, ManagedState>) -> Vec<AutoCleanupReport> {
    state.auto_cleanup_history.read().map(|guard| guard.clone()).unwrap_or_default()
}

#[tauri::command]
pub fn get_manual_cleanup_history(state: State<'_, ManagedState>) -> Vec<ManualCleanupReport> {
    state
        .manual_cleanup_history
        .read()
        .map(|guard| guard.clone())
        .unwrap_or_default()
}

/// Restore one (or all) `Trash` entries from a recorded manual run. The entry
/// must still be in the OS trash and its original location must be free; the
/// cleanup crate revalidates both sides before moving anything.
#[tauri::command]
pub fn undo_manual_cleanup(
    report_id: String,
    entry_id: Option<String>,
    state: State<'_, ManagedState>,
) -> ActionResult {
    let report = state
        .manual_cleanup_history
        .read()
        .map(|guard| guard.iter().find(|entry| entry.id == report_id).cloned())
        .unwrap_or_default();
    let Some(report) = report else {
        return ActionResult::err("Manual run not found in local history");
    };
    if report.dry_run {
        return ActionResult::err("A simulated run has nothing to restore");
    }
    let candidates: Vec<ManualCleanupEntry> = report
        .entries
        .iter()
        .filter(|entry| {
            entry.restorable
                && entry_id
                    .as_deref()
                    .map(|wanted| wanted == entry.id)
                    .unwrap_or(true)
        })
        .cloned()
        .collect();
    if candidates.is_empty() {
        return ActionResult::err("No restorable entry matches that selection");
    }
    let mut restored = 0usize;
    let mut failures = Vec::new();
    for entry in candidates {
        match devvisor_cleanup::exec::restore_from_trash(&entry.path) {
            Ok(()) => restored += 1,
            Err(message) => failures.push(format!("{}: {message}", entry.label)),
        }
    }
    if failures.is_empty() {
        ActionResult::ok(format!("Restored {restored} path(s) from Trash"))
    } else {
        ActionResult::err(format!("Restored {restored} path(s) · {}", failures.join(" · ")))
    }
}

/// Read-only volume inventory for the pre-prune manifest disclosure. All
/// engine work stays in the cached snapshot path, never on the UI thread.
#[tauri::command]
pub fn inspect_volumes(state: State<'_, ManagedState>) -> Vec<devvisor_core::types::VolumeInfo> {
    state
        .integrations
        .list()
        .iter()
        .flat_map(|integration| integration.inspect_volumes().unwrap_or_default())
        .collect()
}

/// Write the current volume list to a timestamped JSON file in app-data so it
/// can be kept before a double-confirmed prune.
#[tauri::command]
pub fn export_volume_manifest(state: State<'_, ManagedState>) -> ActionResult {
    let volumes = state
        .integrations
        .list()
        .iter()
        .flat_map(|integration| integration.inspect_volumes().unwrap_or_default())
        .collect::<Vec<_>>();
    let directory = match state.app_data_dir.read().map(|guard| guard.clone()).unwrap_or_default() {
        Some(directory) => directory,
        None => return ActionResult::err("App-data directory is unavailable"),
    };
    match crate::volume_manifest::write(&directory, &volumes) {
        Ok(path) => ActionResult::ok(format!("Volume manifest saved to {}", path.display())),
        Err(error) => ActionResult::err(format!("Could not write volume manifest: {error}")),
    }
}

/// Open a protected/excluded root in the OS file manager. Reuses the same
/// allowlisted OS opener as the inventory's `reveal` action.
#[tauri::command]
pub fn reveal_path(path: String) -> ActionResult {
    let path = PathBuf::from(path);
    if !path.exists() {
        return ActionResult::err("Path no longer exists");
    }
    match crate::actions::open_system(&path.to_string_lossy()) {
        Ok(()) => ActionResult::ok(format!("Opened {}", path.display())),
        Err(error) => ActionResult::err(format!("Could not open path: {error}")),
    }
}

/// "Run now" uses the same pass as the background worker, but is never
/// blocked by the cooldown or the low-storage threshold.
#[tauri::command]
pub async fn run_auto_cleanup(
    state: State<'_, ManagedState>,
    app: AppHandle,
) -> Result<AutoCleanupReport, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || autocleanup::run_pass(&app, &state, "manual"))
        .await
        .map_err(|error| format!("Auto cleanup task failed: {error}"))?
}

/// Engine status for the macOS-only Menu bar settings section. On Linux and
/// Windows this reports `supported: false` and the UI hides the section.
#[tauri::command]
pub fn get_menu_bar_state(app: AppHandle) -> MenuBarStatus {
    crate::menubar::status(&app)
}

/// Running apps the user may choose to hide, from the OS app catalog.
#[tauri::command]
pub fn list_menu_bar_apps() -> Vec<MenuBarApp> {
    crate::menubar::list_apps()
}

#[tauri::command]
pub fn set_menu_bar_collapsed(collapsed: bool, app: AppHandle) -> ActionResult {
    crate::menubar::set_collapsed(&app, collapsed);
    ActionResult::ok(if collapsed {
        "Other menu bar icons hidden · saved for next launch"
    } else {
        "All menu bar icons shown · saved for next launch"
    })
}

#[tauri::command]
pub fn hide_window(app: AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

#[tauri::command]
pub async fn execute_action(
    item_id: String,
    action_id: String,
    params: Option<HashMap<String, String>>,
    force: Option<bool>,
    state: State<'_, ManagedState>,
    app: AppHandle,
) -> Result<ActionResult, String> {
    // `logs` and `status` run adapter commands and may wait a few seconds for
    // output. Keep that work off the webview's main thread.
    let state = state.inner().clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        perform_action(&state, &app, &item_id, &action_id, params, force.unwrap_or(false))
    })
    .await
    .map_err(|error| format!("Action task failed: {error}"))?;
    Ok(result)
}

/// Show the wide companion surface, creating it on first use. It loads the
/// same frontend bundle with `?surface=detached`, so there is no second styling
/// language and no duplicate React tree. Detaching is a mode switch: the
/// popover is hidden first so exactly one surface stays visible, whether the
/// wide window is reused or created below.
#[tauri::command]
pub fn open_detached_window(app: AppHandle) -> ActionResult {
    // Promote before showing: the ⌘-Tab entry (and Dock tile) must already be
    // live when the wide window appears.
    activation::sync(&app, true);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    crate::tray::cancel_pending_hide();
    if let Some(window) = app.get_webview_window("detached") {
        let _ = window.show();
        let _ = window.set_focus();
        return ActionResult::ok("Wide window opened");
    }
    let result = WebviewWindowBuilder::new(
        &app,
        "detached",
        WebviewUrl::App("?surface=detached".into()),
    )
    .title("Devvisor · wide view")
    .inner_size(960.0, 720.0)
    .min_inner_size(520.0, 400.0)
    .resizable(true)
    .center()
    .visible(true)
    .build();
    match result {
        Ok(_) => {
            activation::watch_wide_window(&app);
            ActionResult::ok("Wide window opened")
        }
        Err(error) => {
            // No wide window: do not leave a Dock tile behind on macOS.
            activation::sync(&app, false);
            ActionResult::err(format!("Could not open the wide window: {error}"))
        }
    }
}

/// Collapse the wide window back to the menu-bar popover. Hiding (not closing)
/// keeps the wide webview's detail and log state alive for next time; the
/// native window close button remains the only real close.
#[tauri::command]
pub fn collapse_detached_window(app: AppHandle) -> ActionResult {
    if let Some(window) = app.get_webview_window("detached") {
        let _ = window.hide();
    }
    activation::sync(&app, false);
    crate::tray::reveal_popover(&app);
    ActionResult::ok("Back in menu bar")
}

/// Ask a running lifecycle stream to stop. The executor observes the flag and
/// kills its child; the frontend clears its own buffer on the `done` chunk.
#[tauri::command]
pub fn stop_log_stream(item_id: String, state: State<'_, ManagedState>) -> ActionResult {
    if signal_log_stop(&state, &item_id) {
        ActionResult::ok("Log stream stopped")
    } else {
        ActionResult::ok("No active log stream for this item")
    }
}

/// The current settings envelope as a versioned JSON document.
#[tauri::command]
pub fn export_settings_bundle(state: State<'_, ManagedState>) -> String {
    crate::profiles::export_bundle(
        &state.settings.read().map(|guard| guard.clone()).unwrap_or_default(),
    )
}

/// Decode and sanitise a bundle, returning a preview for explicit approval.
#[tauri::command]
pub fn import_settings_bundle(
    text: String,
    state: State<'_, ManagedState>,
) -> Result<ImportPreview, String> {
    let current = state.settings.read().map(|guard| guard.clone()).unwrap_or_default();
    crate::profiles::import_bundle(&text, &current)
}

#[tauri::command]
pub fn list_profiles(state: State<'_, ManagedState>) -> Vec<String> {
    let dir = state.app_data_dir.read().map(|guard| guard.clone()).unwrap_or_default();
    dir.map(|dir| crate::profiles::list_profiles(&dir)).unwrap_or_default()
}

#[tauri::command]
pub fn save_profile(name: String, state: State<'_, ManagedState>) -> ActionResult {
    let Some(dir) = state.app_data_dir.read().map(|guard| guard.clone()).unwrap_or_default() else {
        return ActionResult::err("App-data directory is unavailable");
    };
    let settings = state.settings.read().map(|guard| guard.clone()).unwrap_or_default();
    match crate::profiles::save_profile(&dir, &name, &settings) {
        Ok(()) => ActionResult::ok(format!("Profile '{name}' saved")),
        Err(error) => ActionResult::err(error),
    }
}

#[tauri::command]
pub fn load_profile(
    name: String,
    state: State<'_, ManagedState>,
) -> Result<ImportPreview, String> {
    let dir = state.app_data_dir.read().map(|guard| guard.clone()).unwrap_or_default();
    let current = state.settings.read().map(|guard| guard.clone()).unwrap_or_default();
    let Some(dir) = dir else {
        return Err("App-data directory is unavailable".to_string());
    };
    crate::profiles::load_profile(&dir, &name, &current)
}
