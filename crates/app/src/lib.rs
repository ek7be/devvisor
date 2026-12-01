//! Tauri builder, data-driven commands, tray and background polling.

pub mod actions;
pub mod activation;
pub mod activity;
pub mod autostart;
pub mod audio;
pub mod auto_history;
pub mod autocleanup;
pub mod cleanup_service;
pub mod commands;
pub mod config;
pub mod deep_link;
pub mod health;
pub mod hotkeys;
pub mod icons;
pub mod ipc_server;
pub mod manual_history;
pub mod menubar;
pub mod notifications;
pub mod poller;
pub mod profiles;
pub mod state;
pub mod thresholds;
pub mod volume_manifest;
pub mod tray;
pub mod wellness;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use devvisor_core::registry::Registry;
use devvisor_core::settings::Settings;
use devvisor_core::traits::{FrameworkAdapter, Integration, Platform};
use devvisor_core::types::ProjectScan;
use tauri::{Context, Manager, Wry};

pub const EVENT_INVENTORY_UPDATED: &str = "inventory_updated";
pub const EVENT_ACTIVITY_UPDATED: &str = "activity_updated";
pub const EVENT_ACTION_FINISHED: &str = "action_finished";
pub const EVENT_TRAY_COUNTS_CHANGED: &str = "tray_counts_changed";
pub const EVENT_SYSTEM_METRICS_UPDATED: &str = "system_metrics_updated";
pub const EVENT_CLEANUP_PROGRESS: &str = "cleanup_progress";
pub const EVENT_CLEANUP_SCAN_PROGRESS: &str = "cleanup_scan_progress";
pub const EVENT_CLEANUP_PLAN_UPDATED: &str = "cleanup_plan_updated";
pub const EVENT_CLEANUP_SCAN_UPDATED: &str = "cleanup_scan_updated";
pub const EVENT_CLEANUP_REFRESH_FINISHED: &str = "cleanup_refresh_finished";
pub const EVENT_AUTO_CLEANUP_STARTED: &str = "auto_cleanup_started";
pub const EVENT_AUTO_CLEANUP_FINISHED: &str = "auto_cleanup_finished";
pub const EVENT_MANUAL_CLEANUP_FINISHED: &str = "manual_cleanup_finished";
pub const EVENT_OPEN_SETTINGS: &str = "open_settings";
pub const EVENT_OPEN_PALETTE: &str = "open_palette";
pub const EVENT_MENU_BAR_NOTICE: &str = "menu_bar_notice";
pub const EVENT_SETTINGS_UPDATED: &str = "settings_updated";
pub const EVENT_LOG_CHUNK: &str = "log_chunk";
pub const EVENT_DEEP_LINK: &str = "deep_link";

pub fn run(context: Context<Wry>) {
    let platform = platform();
    let mut adapters: Registry<dyn FrameworkAdapter> = Registry::new();
    let adapter_dir = config::user_adapter_dir(&context.config().identifier);
    let adapter_errors =
        devvisor_adapters::register_with_user_adapters(&mut adapters, adapter_dir.as_deref());

    let settings: Arc<RwLock<Settings>> = Arc::new(RwLock::new(Settings::default()));
    let project_scan: Arc<RwLock<ProjectScan>> = Arc::new(RwLock::new(ProjectScan::default()));
    let tool_availability: Arc<RwLock<HashMap<String, bool>>> = Arc::new(RwLock::new(HashMap::new()));

    let mut integrations: Registry<dyn Integration> = Registry::new();
    // Shared with the Podman integration and the settings writer so enabling
    // native pods takes effect without restarting the app.
    let podman_native = Arc::new(AtomicBool::new(false));
    let docker = devvisor_docker::ContainerEngineIntegration::docker(platform.docker_endpoint());
    let podman = devvisor_docker::ContainerEngineIntegration::podman_native(podman_native.clone());
    let docker_endpoint = docker.endpoint().to_string();
    integrations.register(docker);
    // Docker is registered first and wins on a shared socket: `DOCKER_HOST`
    // often points at Podman's compatibility endpoint, and registering both
    // would duplicate every container row.
    if podman.endpoint() != docker_endpoint {
        integrations.register(podman);
    }
    integrations.register(devvisor_cleanup::CleanupIntegration::new(
        settings.clone(),
        tool_availability.clone(),
        project_scan.clone(),
    ));

    let state: state::ManagedState = Arc::new(state::build_state(
        platform,
        Arc::new(adapters),
        Arc::new(integrations),
        settings,
        project_scan,
        tool_availability,
        podman_native,
    ));
    let state_for_setup = state.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::Builder::new().app_name("Devvisor").build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(state)
        .setup(move |app| {
            // Menu-bar utility: start without a Dock tile (or app menu), so
            // the status item is the only persistent entry point. The wide
            // window promotes the app to a regular one while it is open.
            activation::install(app);

            if let Ok(directory) = app.path().app_data_dir() {
                if let Ok(mut guard) = state_for_setup.app_data_dir.write() {
                    *guard = Some(directory.clone());
                }
                let saved = config::load(&directory);
                let launch_at_login = saved.general.launch_at_login;
                state_for_setup
                    .podman_native
                    .store(saved.integrations.podman_native, Ordering::SeqCst);
                if let Ok(mut guard) = state_for_setup.settings.write() {
                    *guard = saved;
                }
                // Re-assert the preference after every start: a hand-edited
                // settings file or a login item removed in OS settings must not
                // leave the saved choice and the OS entry disagreeing.
                if let Err(error) = autostart::reconcile(app.handle(), launch_at_login) {
                    eprintln!("Could not reconcile launch at login: {error}");
                }
                if let Ok(mut guard) = state_for_setup.auto_history_dir.write() {
                    *guard = Some(directory.clone());
                }
                let history = auto_history::load(&directory);
                if let Some(last) = history.last() {
                    state_for_setup
                        .auto_cleanup_last_run_unix
                        .store(last.finished_at_unix, Ordering::Relaxed);
                }
                if let Ok(mut guard) = state_for_setup.auto_cleanup_history.write() {
                    *guard = history;
                }
                if let Ok(mut guard) = state_for_setup.manual_history_dir.write() {
                    *guard = Some(directory.clone());
                }
                if let Ok(mut guard) = state_for_setup.manual_cleanup_history.write() {
                    *guard = manual_history::load(&directory);
                }
                // The activity log uses the same app-data folder and the same
                // load-and-seed pattern; a missing or corrupt file is not fatal.
                if let Ok(mut guard) = state_for_setup.activity_dir.write() {
                    *guard = Some(directory.clone());
                }
                let activity = activity::load(&directory);
                if let Ok(mut guard) = state_for_setup.activity_log.write() {
                    *guard = activity;
                }
                // A bad adapter file is reported, never fatal to launch.
                for error in &adapter_errors {
                    activity::record(
                        &state_for_setup,
                        Some(app.handle()),
                        activity::event(
                            devvisor_core::types::ActivityKind::ADAPTER_ERROR,
                            None,
                            "User adapter could not be loaded",
                            error.clone(),
                        ),
                    );
                }
            }

            let handle = app.handle().clone();
            menubar::prepare(&handle);
            tray::setup_tray(&handle)?;
            tray::install_click_outside_to_close(&handle);
            activation::watch_wide_window(&handle);
            poller::start_poller(handle.clone(), state_for_setup.clone());
            health::start_health_worker(handle.clone(), state_for_setup.clone());
            autocleanup::start_auto_worker(handle.clone(), state_for_setup.clone());
            wellness::start_wellness_worker(handle.clone(), state_for_setup.clone());
            hotkeys::register(&handle);
            deep_link::handle_startup_args(&handle);
            ipc_server::start(&handle, state_for_setup.clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_ui_environment,
            commands::list_inventory,
            commands::get_activity,
            commands::clear_activity,
            commands::list_sockets,
            commands::stop_pid,
            commands::describe_actions,
            commands::execute_action,
            commands::get_disk_usage,
            commands::get_system_metrics,
            commands::preview_cleanup,
            commands::get_cleanup_snapshot,
            commands::refresh_cleanup,
            commands::get_settings,
            commands::update_settings,
            commands::get_cleanup_config,
            commands::update_cleanup_config,
            commands::scan_projects,
            commands::execute_cleanup,
            commands::get_storage_snapshot,
            commands::get_auto_cleanup_status,
            commands::get_auto_cleanup_history,
            commands::get_manual_cleanup_history,
            commands::undo_manual_cleanup,
            commands::inspect_volumes,
            commands::export_volume_manifest,
            commands::reveal_path,
            commands::run_auto_cleanup,
            commands::get_wellness_state,
            commands::send_test_notification,
            commands::preview_reminder_sound,
            commands::set_wellness_paused,
            commands::snooze_wellness,
            commands::get_menu_bar_state,
            commands::list_menu_bar_apps,
            commands::set_menu_bar_collapsed,
            commands::hide_window,
            commands::open_detached_window,
            commands::collapse_detached_window,
            commands::stop_log_stream,
            commands::export_settings_bundle,
            commands::import_settings_bundle,
            commands::list_profiles,
            commands::save_profile,
            commands::load_profile,
        ])
        .run(context)
        .expect("Devvisor failed to start");
}

#[cfg(target_os = "macos")]
fn platform() -> Arc<dyn Platform> {
    Arc::new(devvisor_platform_macos::MacosPlatform)
}

#[cfg(target_os = "linux")]
fn platform() -> Arc<dyn Platform> {
    Arc::new(devvisor_platform_linux::LinuxPlatform)
}

#[cfg(target_os = "windows")]
fn platform() -> Arc<dyn Platform> {
    Arc::new(devvisor_platform_windows::WindowsPlatform)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
fn platform() -> Arc<dyn Platform> {
    compile_error!("Devvisor only supports macOS, Linux and Windows");
}
