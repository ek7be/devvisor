use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};

use devvisor_core::types::{ActivityKind, Inventory, MetricSample, CONTAINER_ENGINE_IDS};
use devvisor_core::util::now_unix;

use crate::activity;
use crate::icons;
use crate::state::AppState;
use crate::thresholds::{self, ThresholdEvent};
use crate::tray::refresh_tray;
use crate::{EVENT_INVENTORY_UPDATED, EVENT_SYSTEM_METRICS_UPDATED, EVENT_TRAY_COUNTS_CHANGED};

const DEFAULT_SCAN_INTERVAL: Duration = Duration::from_secs(2);
const TICK: Duration = Duration::from_millis(200);
/// 60 samples at the default 2-second interval is roughly two minutes of trend.
const MAX_SAMPLES: usize = 60;

/// Read on every tick so a Settings change takes effect within one tick
/// without restarting the poller thread.
fn scan_interval(state: &AppState) -> Duration {
    state
        .settings
        .read()
        .map(|guard| Duration::from_millis(guard.general.scan_interval_ms))
        .unwrap_or(DEFAULT_SCAN_INTERVAL)
}

/// Read every tick so a Settings change takes effect within one tick without
/// restarting the poller thread.
fn monitoring_enabled(state: &AppState) -> bool {
    state
        .settings
        .read()
        .map(|guard| guard.general.monitoring_enabled)
        .unwrap_or(true)
}

/// The port shown on a row keeps dependencies and timeline entries meaningful
/// without another IPC lookup.
fn port_of(item: &devvisor_core::types::Item) -> Option<u16> {
    item.fields
        .iter()
        .find(|field| field.kind == "port")
        .and_then(|field| field.value.rsplit(':').next())
        .and_then(|value| value.parse().ok())
}

pub fn start_poller(app: AppHandle, state: Arc<AppState>) {
    thread::Builder::new()
        .name("devvisor-scanner".into())
        .spawn(move || {
            let mut last_scan = Instant::now() - scan_interval(&state);
            let mut monitoring = monitoring_enabled(&state);
            loop {
                let interval = scan_interval(&state);
                let current = monitoring_enabled(&state);
                if current != monitoring {
                    monitoring = current;
                    if monitoring {
                        // Resume with a fresh scan instead of waiting a full
                        // interval after the user turns the switch back on.
                        state.refresh_requested.store(true, Ordering::Relaxed);
                    } else {
                        // Publish one empty snapshot so stale rows disappear
                        // from the Home view and the tray icon goes idle.
                        let empty = Inventory::default();
                        if let Ok(mut guard) = state.inventory.write() {
                            *guard = empty.clone();
                        }
                        let _ = app.emit(EVENT_INVENTORY_UPDATED, &empty);
                        let _ = app.emit(EVENT_TRAY_COUNTS_CHANGED, &empty.counts);
                        let app_for_tray = app.clone();
                        let _ = app.run_on_main_thread(move || refresh_tray(&app_for_tray));
                        state.refresh_requested.store(false, Ordering::Relaxed);
                    }
                }
                if !monitoring {
                    thread::sleep(TICK);
                    continue;
                }
                let requested = state.refresh_requested.swap(false, Ordering::Relaxed);
                if !requested && last_scan.elapsed() < interval {
                    thread::sleep(TICK);
                    continue;
                }
                last_scan = Instant::now();

                // Keep the previous snapshot for the session timeline and
                // orphan comparison before it is replaced below.
                let previous = state.inventory.read().map(|guard| guard.clone()).unwrap_or_default();
                let mut inventory = state.scanner.scan();

                // Server rows carry the project root internally; resolve the
                // project's own icon here, where the cache lives. Everything
                // else keeps its brand glyph or letter fallback.
                for item in &mut inventory.items {
                    if item.icon_data.is_none() {
                        item.icon_data =
                            icons::icon_for_project(item.icon_path.as_deref(), &state.icon_cache);
                    }
                }

                // Metrics and thresholds: one sample per server per scan, then
                // evaluate sustained breaches and record transitions locally.
                let now = Instant::now();
                let at_unix = now_unix();
                let monitoring_settings = state
                    .settings
                    .read()
                    .map(|guard| guard.monitoring.clone())
                    .unwrap_or_default();
                if let Ok(mut history) = state.metrics_history.write() {
                    for server in &inventory.servers {
                        let series = history.entry(server.id.clone()).or_default();
                        series.push_back(MetricSample {
                            at_unix,
                            cpu_pct: server.metrics.cpu_pct,
                            mem_bytes: server.metrics.mem_bytes,
                        });
                        if series.len() > MAX_SAMPLES {
                            series.pop_front();
                        }
                    }
                    history.retain(|id, _| inventory.servers.iter().any(|server| &server.id == id));
                    inventory.metrics_history = history.clone();
                }
                if let Ok(mut states) = state.threshold_state.write() {
                    for server in &inventory.servers {
                        let tracker = states.entry(server.id.clone()).or_default();
                        if let Some(event) = thresholds::evaluate(
                            tracker,
                            server.metrics.cpu_pct,
                            server.metrics.mem_bytes,
                            &monitoring_settings,
                            now,
                        ) {
                            let (title, detail) = match event {
                                ThresholdEvent::Breach { metric, value } => (
                                    format!("{metric} threshold reached · {}", server.display_name),
                                    format!("{metric} has been at {value} for {}s", monitoring_settings.sustained_seconds),
                                ),
                                ThresholdEvent::Recovered => (
                                    format!("Thresholds recovered · {}", server.display_name),
                                    "CPU and memory are back below the configured thresholds".into(),
                                ),
                            };
                            activity::record(
                                &state,
                                Some(&app),
                                activity::event(
                                    devvisor_core::types::ActivityKind::THRESHOLD,
                                    Some(&server.id),
                                    title.clone(),
                                    detail,
                                ),
                            );
                            if monitoring_settings.notify_on_health_change {
                                crate::notifications::show_notification(&app, "Devvisor · threshold", title);
                            }
                        }
                    }
                    states.retain(|id, _| inventory.servers.iter().any(|server| &server.id == id));
                }

                // Session timeline: only server rows are tracked; container
                // churn is deliberately excluded from v1 to avoid noise.
                let previous_servers: HashMap<&str, &devvisor_core::types::Item> = previous
                    .items
                    .iter()
                    .filter(|item| item.kind == "server")
                    .map(|item| (item.id.as_str(), item))
                    .collect();
                let current_servers: HashMap<&str, &devvisor_core::types::Item> = inventory
                    .items
                    .iter()
                    .filter(|item| item.kind == "server")
                    .map(|item| (item.id.as_str(), item))
                    .collect();
                for (id, item) in &current_servers {
                    if !previous_servers.contains_key(id) {
                        let detail = port_of(item)
                            .map(|port| format!("Listening on port {port}"))
                            .unwrap_or_else(|| "Dev server detected".into());
                        activity::record(
                            &state,
                            Some(&app),
                            activity::event(
                                ActivityKind::SERVER_STARTED,
                                Some(*id),
                                format!("Server started · {}", item.title),
                                detail,
                            ),
                        );
                    }
                }
                for (id, item) in &previous_servers {
                    if !current_servers.contains_key(id) {
                        let detail = port_of(item)
                            .map(|port| format!("Was listening on port {port}"))
                            .unwrap_or_else(|| "Dev server no longer detected".into());
                        activity::record(
                            &state,
                            Some(&app),
                            activity::event(
                                ActivityKind::SERVER_STOPPED,
                                Some(*id),
                                format!("Server stopped · {}", item.title),
                                detail,
                            ),
                        );
                    }
                }

                // Orphans: a child that vanished from every process tree while
                // its parent's port is still listening. No signal is sent here;
                // this is a diagnostic entry only.
                let current_children: HashSet<u32> = inventory
                    .servers
                    .iter()
                    .flat_map(|server| server.process_tree.iter().copied())
                    .collect();
                let mut reported: HashSet<u32> = HashSet::new();
                for server in &previous.servers {
                    if !current_servers.contains_key(server.id.as_str()) {
                        continue;
                    }
                    for pid in &server.process_tree {
                        if current_children.contains(pid) || !reported.insert(*pid) {
                            continue;
                        }
                        activity::record(
                            &state,
                            Some(&app),
                            activity::event(
                                ActivityKind::ORPHAN,
                                Some(&server.id),
                                format!("Orphaned child process {pid}"),
                                format!("Child of {} disappeared while port {} is still listening", server.display_name, server.port),
                            ),
                        );
                    }
                }

                // Either engine can own the disk readout. Prefer the first
                // reachable one so a stopped Docker does not overwrite a live
                // Podman estimate (or the other way round).
                for integration in state.integrations.list() {
                    if !CONTAINER_ENGINE_IDS.contains(&integration.id()) {
                        continue;
                    }
                    if let Ok(usage) = integration.disk_usage() {
                        if !usage.available {
                            continue;
                        }
                        if let Ok(mut guard) = state.disk_usage.write() {
                            *guard = usage;
                        }
                        break;
                    }
                }

                if let Ok(metrics) = state.scanner.platform.system_metrics() {
                    if let Ok(mut guard) = state.system_metrics.write() {
                        *guard = metrics.clone();
                    }
                    let _ = app.emit(EVENT_SYSTEM_METRICS_UPDATED, &metrics);
                }

                if let Ok(mut guard) = state.inventory.write() {
                    *guard = inventory.clone();
                }

                let _ = app.emit(EVENT_INVENTORY_UPDATED, &inventory);
                let _ = app.emit(EVENT_TRAY_COUNTS_CHANGED, &inventory.counts);
                // Menu creation is main-thread-only on macOS; dispatch there.
                let app_for_tray = app.clone();
                let _ = app.run_on_main_thread(move || refresh_tray(&app_for_tray));

                thread::sleep(TICK);
            }
        })
        .expect("failed to spawn scanner thread");
}
