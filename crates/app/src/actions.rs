//! The single path for dispatching an item action, shared by the webview
//! commands and the native tray menu.

use std::collections::HashMap;
use std::process::Command as ProcessCommand;
use std::sync::Arc;

use devvisor_core::actions::LogStream;
use devvisor_core::types::{ActionResult, Item};
use tauri::{AppHandle, Emitter};

use crate::state::{all_items, begin_log_stream, finish_log_stream, ManagedState};
use crate::{EVENT_ACTION_FINISHED, EVENT_INVENTORY_UPDATED, EVENT_LOG_CHUNK};

/// Run one action on one item from the current inventory snapshot.
///
/// UI-only actions (`open`, `copy-url`, `reveal`) are handled here rather than
/// by the executor so the tray menu behaves exactly like the popover.
pub fn perform_action(
    state: &ManagedState,
    app: &AppHandle,
    item_id: &str,
    action_id: &str,
    params: Option<HashMap<String, String>>,
    force: bool,
) -> ActionResult {
    let Some(inventory) = state.inventory.read().ok().map(|guard| guard.clone()) else {
        return ActionResult::err("Inventory is not available yet");
    };
    let Some(item) = all_items(&inventory).into_iter().find(|item| item.id == item_id) else {
        return ActionResult::err(format!("Unknown item '{item_id}'"));
    };

    let ctx = devvisor_core::types::ExecContext {
        params: params.unwrap_or_default(),
        force,
    };
    // A volume prune is double-confirmed in the UI. Before it runs, persist a
    // JSON manifest of every volume the Engine currently reports. If the
    // manifest cannot be written, refuse the prune rather than delete blind.
    let mut manifest_path = None;
    if action_id == "prune-volumes" {
        let volumes: Vec<devvisor_core::types::VolumeInfo> = state
            .integrations
            .list()
            .iter()
            .flat_map(|integration| integration.inspect_volumes().unwrap_or_default())
            .collect();
        let directory = state
            .app_data_dir
            .read()
            .map(|guard| guard.clone())
            .unwrap_or_default()
            .ok_or_else(|| "App-data directory is unavailable".to_string());
        let written = directory.and_then(|dir| {
            crate::volume_manifest::write(&dir, &volumes)
                .map_err(|error| format!("Could not write volume manifest: {error}"))
        });
        match written {
            Ok(path) => manifest_path = Some(path),
            Err(message) => return ActionResult::err(message),
        }
    }

    // Streaming is opt-in per action. Every other action keeps the original
    // bounded-snapshot path; `done` is always emitted by the executor so the
    // UI can drop its Live badge even when the command exits immediately.
    let stream = if matches!(action_id, "logs" | "status") || action_id.starts_with("custom:") {
        let app_for_stream = app.clone();
        let item_key = item_id.to_string();
        let action_key = action_id.to_string();
        Some(LogStream {
            item_id: item_key.clone(),
            action_id: action_key.clone(),
            emit: Arc::new(move |chunk| {
                let _ = app_for_stream.emit(EVENT_LOG_CHUNK, chunk);
            }),
            stopped: begin_log_stream(state, item_id),
        })
    } else {
        None
    };

    let mut result = if matches!(action_id, "open" | "copy-url" | "reveal") {
        ui_action(&item, action_id)
    } else {
        state
            .executor
            .execute_with_logs(&item, action_id, &ctx, &inventory, stream.as_ref())
    };
    if stream.is_some() {
        finish_log_stream(state, item_id);
    }
    if let Some(path) = manifest_path {
        result.message = format!(
            "{} · volume manifest: {}",
            result.message,
            path.display()
        );
        if let Some(data) = result.data.as_mut() {
            let _ = data
                .as_object_mut()
                .map(|object| object.insert("manifest_path".into(), serde_json::json!(path.to_string_lossy())));
        }
    }

    if result.ok {
        state.refresh_requested.store(true, std::sync::atomic::Ordering::Relaxed);
        let _ = app.emit(EVENT_INVENTORY_UPDATED, &inventory);
    }
    // Start and custom actions always leave a local trace: a refused start is
    // as useful to diagnose later as a successful one.
    if action_id == "start" && !result.ok {
        crate::activity::record(
            state,
            Some(app),
            crate::activity::event(
                devvisor_core::types::ActivityKind::START_FAILED,
                Some(item_id),
                format!("Start failed · {}", item.title),
                result.message.clone(),
            ),
        );
    }
    if action_id.starts_with("custom:") {
        crate::activity::record(
            state,
            Some(app),
            crate::activity::event(
                devvisor_core::types::ActivityKind::CUSTOM_ACTION,
                Some(item_id),
                format!("Custom action · {}", item.title),
                format!("{action_id}: {}", result.message),
            ),
        );
    }
    let _ = app.emit(EVENT_ACTION_FINISHED, &result);
    result
}

fn ui_action(item: &Item, action: &str) -> ActionResult {
    match action {
        "open" => {
            let Some(port) = port_for(item) else {
                return ActionResult::err("No published port found for this item");
            };
            let url = format!("http://127.0.0.1:{port}");
            open_system(&url)
                .map(|_| ActionResult::ok(format!("Opened {url}")))
                .unwrap_or_else(|err| ActionResult::err(err.to_string()))
        }
        "copy-url" => {
            let Some(port) = port_for(item) else {
                return ActionResult::err("No port found for this item");
            };
            ActionResult {
                ok: true,
                message: "URL copied".into(),
                data: Some(serde_json::json!({ "url": format!("http://127.0.0.1:{port}") })),
            }
        }
        "reveal" => {
            let path = item
                .fields
                .iter()
                .find(|field| field.label == "Project")
                .map(|field| field.value.clone())
                .unwrap_or_default();
            if path.is_empty() {
                return ActionResult::err("No project folder known");
            }
            open_system(&path)
                .map(|_| ActionResult::ok(format!("Revealed {path}")))
                .unwrap_or_else(|err| ActionResult::err(err.to_string()))
        }
        other => ActionResult::err(format!("Unsupported UI action '{other}'")),
    }
}

fn port_for(item: &Item) -> Option<u16> {
    item.fields
        .iter()
        .filter(|field| field.kind == "port")
        .find_map(|field| {
            field
                .value
                .rsplit(':')
                .next()
                .and_then(|value| value.trim().parse::<u16>().ok())
        })
}

pub(crate) fn open_system(target: &str) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    let status = ProcessCommand::new("open").arg(target).status()?;
    #[cfg(target_os = "linux")]
    let status = ProcessCommand::new("xdg-open").arg(target).status()?;
    #[cfg(target_os = "windows")]
    let status = ProcessCommand::new("cmd").args(["/C", "start", "", target]).status()?;

    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!("Failed to open '{target}'")))
    }
}
