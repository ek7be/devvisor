//! `devvisor-cli` — a read-only companion for the running menu-bar app.
//!
//! Commands and replies are newline-delimited JSON over a local Unix socket
//! guarded by a per-run token in a `0600` file. Destructive commands are
//! deliberately absent: there is no `execute`, `cleanup` or `stop` here, so the
//! CLI cannot bypass confirmations, the allowlist or the audit trail.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;

const IDENTIFIER: &str = "dev.devvisor.app";

fn app_data_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| home.join("Library").join("Application Support"));
    #[cfg(target_os = "linux")]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local").join("share")));
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    let base: Option<PathBuf> = None;
    base.map(|path| path.join(IDENTIFIER))
}

fn usage() -> ! {
    eprintln!(
        "Usage: devvisor-cli <command> [argument]\n\
         Read-only commands: list, describe <item-id>, status, export [--out FILE], open, view <section>\n\
         Destructive commands are deliberately not available over the CLI."
    );
    std::process::exit(2);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        usage();
    }
    let command = args[0].as_str();

    #[cfg(not(unix))]
    {
        eprintln!("devvisor-cli uses a local Unix socket and is unavailable on this platform.");
        std::process::exit(2);
    }

    #[cfg(unix)]
    {
        let mut request = serde_json::json!({ "command": command, "args": {} });
        match command {
            "list" | "status" | "open" => {}
            "describe" if args.len() == 2 => {
                request["args"] = serde_json::json!({ "item_id": args[1] });
            }
            "view" if args.len() == 2 => {
                request["args"] = serde_json::json!({ "section": args[1] });
            }
            "export" => {
                if args.len() > 1 && args[1] != "--out" {
                    usage();
                }
            }
            _ => usage(),
        }

        if let Err(error) = run(request, args.get(1).map(String::as_str), args.get(2).map(String::as_str)) {
            eprintln!("devvisor-cli: {error}");
            std::process::exit(1);
        }
    }
}

#[cfg(unix)]
fn run(
    mut request: serde_json::Value,
    second: Option<&str>,
    third: Option<&str>,
) -> Result<(), String> {
    use std::os::unix::net::UnixStream;

    let dir = app_data_dir().ok_or_else(|| "Could not resolve the app-data directory".to_string())?;
    let socket = dir.join("devvisor-cli.sock");
    let token_file = dir.join("devvisor-cli.token");
    let token = std::fs::read_to_string(&token_file)
        .map_err(|_| "Devvisor is not running (no CLI token file).".to_string())?;
    request["token"] = serde_json::Value::String(token.trim().to_string());

    let mut stream = UnixStream::connect(&socket)
        .map_err(|_| "Devvisor is not running (no CLI socket).".to_string())?;
    writeln!(stream, "{}", request)
        .map_err(|error| format!("Could not send request: {error}"))?;
    stream
        .flush()
        .map_err(|error| format!("Could not send request: {error}"))?;

    let mut reply = String::new();
    BufReader::new(&stream)
        .read_line(&mut reply)
        .map_err(|error| format!("Could not read reply: {error}"))?;
    let value: serde_json::Value = serde_json::from_str(reply.trim())
        .map_err(|_| "Devvisor returned an invalid reply.".to_string())?;
    if value.get("ok") != Some(&serde_json::Value::Bool(true)) {
        let message = value
            .get("error")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("Unknown error");
        return Err(message.to_string());
    }
    let data = value.get("data").cloned().unwrap_or(serde_json::Value::Null);
    if request["command"] == "export" && second == Some("--out") {
        let path = third.ok_or_else(|| "--out needs a file path".to_string())?;
        std::fs::write(path, serde_json::to_string_pretty(&data).unwrap_or_default())
            .map_err(|error| format!("Could not write export: {error}"))?;
        println!("Exported to {path}");
    } else {
        println!("{}", serde_json::to_string_pretty(&data).unwrap_or_default());
    }
    Ok(())
}
