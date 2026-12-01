//! Read-only local CLI companion, served over a Unix socket.
//!
//! The socket lives in app-data and is protected by a per-run token in a `0600`
//! file, so only the local user can talk to it. The grammar deliberately has
//! no destructive commands: `execute`, `cleanup` and anything with
//! `needs_confirm` are refused, so the CLI cannot bypass the UI's confirmation
//! or allowlist rules. No new audit path is needed because nothing can mutate
//! state except navigation (open/view deep links).

use std::io::Write;

use serde::Deserialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

use crate::deep_link::{self, DeepLink};
use crate::state::ManagedState;

/// The complete command vocabulary. Anything else is rejected before it can
/// reach application state.
pub const COMMANDS: &[&str] = &["list", "describe", "status", "export", "open", "view"];

pub fn is_allowed_command(command: &str) -> bool {
    COMMANDS.contains(&command)
}

/// Compare two tokens without short-circuiting on the first difference.
pub fn constant_time_eq(left: &str, right: &str) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut difference = 0u8;
    for (a, b) in left.bytes().zip(right.bytes()) {
        difference |= a ^ b;
    }
    difference == 0
}

#[derive(Debug, Deserialize)]
struct Request {
    token: String,
    command: String,
    #[serde(default)]
    args: Value,
}

/// Parse one request line. A request carrying an action id or a confirmation
/// field is refused even if its command name happens to be allowlisted.
fn parse_request(line: &str) -> Result<Request, String> {
    let request: Request = serde_json::from_str(line)
        .map_err(|_| "Expected one JSON request per line.".to_string())?;
    if !is_allowed_command(&request.command) {
        return Err(format!("Command '{}' is not available.", request.command));
    }
    if request.args.get("action_id").is_some() || request.args.get("needs_confirm").is_some() {
        return Err("Destructive commands are not available over the CLI.".to_string());
    }
    Ok(request)
}

pub fn start(app: &AppHandle, state: ManagedState) {
    #[cfg(unix)]
    unix::start(app, state);

    #[cfg(not(unix))]
    {
        let _ = (app, state);
        // The CLI companion uses a Unix socket in v1. On Windows the app still
        // builds and runs; the CLI reports the platform as unsupported.
    }
}

#[cfg(unix)]
mod unix {
    use std::io::Read;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;

    use super::*;

    pub(super) fn start(app: &AppHandle, state: ManagedState) {
        let Some(dir) = state
            .app_data_dir
            .read()
            .map(|guard| guard.clone())
            .unwrap_or_default()
        else {
            return;
        };
        if let Err(error) = serve(app.clone(), state, dir) {
            eprintln!("Local CLI server unavailable: {error}");
        }
    }

    fn serve(app: AppHandle, state: ManagedState, dir: std::path::PathBuf) -> std::io::Result<()> {
        std::fs::create_dir_all(&dir)?;
        let socket_path = dir.join("devvisor-cli.sock");
        let token_path = dir.join("devvisor-cli.token");
        // A socket left behind by a previous run is stale (the inode no longer
        // has a listener). Unlink it before binding so a restart always works.
        let _ = std::fs::remove_file(&socket_path);
        let token = fresh_token()?;
        std::fs::write(&token_path, &token)?;
        std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600))?;
        let listener = UnixListener::bind(&socket_path)?;

        std::thread::Builder::new()
            .name("devvisor-cli".into())
            .spawn(move || {
                let token = token;
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { continue };
                    let response = match read_request(&mut stream) {
                        Ok(line) => handle(&line, &token, &app, &state),
                        Err(error) => error_response(&error),
                    };
                    let _ = writeln!(stream, "{}", response);
                    let _ = stream.flush();
                }
                let _ = std::fs::remove_file(&socket_path);
                let _ = std::fs::remove_file(&token_path);
            })?;
        Ok(())
    }

    fn read_request(stream: &mut std::os::unix::net::UnixStream) -> Result<String, String> {
        // Stop at the newline: the client keeps its write half open while it
        // waits for the reply, so waiting for EOF would deadlock. Cap the line
        // as well so a local process cannot exhaust memory.
        let clone = stream
            .try_clone()
            .map_err(|error| format!("Could not read request: {error}"))?;
        let mut limited = clone.take(16 * 1024);
        let mut bytes = Vec::new();
        let mut byte = [0u8; 1];
        while limited.read(&mut byte).map_err(|error| format!("Could not read request: {error}"))? == 1
        {
            if byte[0] == b'\n' {
                break;
            }
            bytes.push(byte[0]);
        }
        Ok(String::from_utf8_lossy(&bytes).trim_end().to_string())
    }

    fn fresh_token() -> std::io::Result<String> {
        let mut bytes = [0u8; 32];
        std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    pub(super) fn handle(
        line: &str,
        token: &str,
        app: &AppHandle,
        state: &ManagedState,
    ) -> String {
        let request = match parse_request(line) {
            Ok(request) => request,
            Err(error) => return error_response(&error),
        };
        if !constant_time_eq(&request.token, token) {
            return error_response("Invalid token.");
        }
        match dispatch(&request.command, &request.args, app, state) {
            Ok(value) => json!({ "ok": true, "data": value }).to_string(),
            Err(error) => error_response(&error),
        }
    }

    fn dispatch(
        command: &str,
        args: &Value,
        app: &AppHandle,
        state: &ManagedState,
    ) -> Result<Value, String> {
        match command {
            "list" => {
                let inventory = state
                    .inventory
                    .read()
                    .map(|guard| guard.clone())
                    .unwrap_or_default();
                let items: Vec<Value> = inventory
                    .items
                    .iter()
                    .map(|item| {
                        json!({
                            "id": item.id,
                            "title": item.title,
                            "kind": item.kind,
                            "status": item.status,
                            "actions": item.actions.iter().map(|action| &action.id).collect::<Vec<_>>(),
                        })
                    })
                    .collect();
                Ok(json!({ "items": items, "counts": inventory.counts }))
            }
            "describe" => {
                let id = args
                    .get("item_id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "describe needs an item_id.".to_string())?;
                let inventory = state
                    .inventory
                    .read()
                    .map(|guard| guard.clone())
                    .unwrap_or_default();
                let item = inventory
                    .items
                    .iter()
                    .find(|item| item.id == id)
                    .ok_or_else(|| format!("Unknown item '{id}'"))?;
                Ok(serde_json::to_value(item).unwrap_or(Value::Null))
            }
            "status" => {
                let settings = state
                    .settings
                    .read()
                    .map(|guard| guard.clone())
                    .unwrap_or_default();
                let inventory = state
                    .inventory
                    .read()
                    .map(|guard| guard.clone())
                    .unwrap_or_default();
                Ok(json!({
                    "counts": inventory.counts,
                    "docker_available": inventory.docker_available,
                    "monitoring_enabled": settings.general.monitoring_enabled,
                    "auto_cleanup": serde_json::to_value(crate::commands::build_auto_status(state))
                        .unwrap_or(Value::Null),
                }))
            }
            "export" => {
                let inventory = state
                    .inventory
                    .read()
                    .map(|guard| guard.clone())
                    .unwrap_or_default();
                let plans = state
                    .cleanup_plans
                    .read()
                    .map(|guard| guard.clone())
                    .unwrap_or_default();
                let settings = state
                    .settings
                    .read()
                    .map(|guard| guard.clone())
                    .unwrap_or_default();
                Ok(json!({
                    "inventory": inventory,
                    "cleanup_plans": plans,
                    "project_scan": state.project_scan.read().map(|guard| guard.clone()).unwrap_or_default(),
                    "auto_cleanup_history": state.auto_cleanup_history.read().map(|guard| guard.clone()).unwrap_or_default(),
                    "manual_cleanup_history": state.manual_cleanup_history.read().map(|guard| guard.clone()).unwrap_or_default(),
                    "settings": settings,
                }))
            }
            "open" => {
                let _ = app.emit(crate::EVENT_DEEP_LINK, DeepLink {
                    kind: "open".into(),
                    value: None,
                });
                crate::tray::show_popover(app);
                Ok(json!({ "opened": true }))
            }
            "view" => {
                let section = args
                    .get("section")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "view needs a section.".to_string())?;
                let link = deep_link::parse_deep_link(&format!("devvisor://view/{section}"))
                    .ok_or_else(|| format!("Unknown section '{section}'"))?;
                deep_link::dispatch(app, link);
                Ok(json!({ "view": section }))
            }
            _ => Err(format!("Command '{command}' is not available.")),
        }
    }

    fn error_response(message: &str) -> String {
        json!({ "ok": false, "error": message }).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_read_only_commands_are_allowlisted() {
        assert!(is_allowed_command("list"));
        assert!(is_allowed_command("export"));
        assert!(!is_allowed_command("execute"));
        assert!(!is_allowed_command("cleanup"));
        assert!(!is_allowed_command("stop"));
    }

    #[test]
    fn tokens_are_compared_in_constant_time() {
        assert!(constant_time_eq("abc123", "abc123"));
        assert!(!constant_time_eq("abc123", "abc124"));
        assert!(!constant_time_eq("abc123", "abc12"));
    }

    #[test]
    fn a_request_carrying_an_action_is_refused() {
        assert!(parse_request(r#"{"token":"t","command":"list"}"#).is_ok());
        assert!(parse_request(r#"{"token":"t","command":"execute","args":{"action_id":"stop"}}"#).is_err());
        assert!(parse_request(r#"{"token":"t","command":"list","args":{"needs_confirm":true}}"#).is_err());
        assert!(parse_request(r#"{"token":"t","command":"stop"}"#).is_err());
    }
}
