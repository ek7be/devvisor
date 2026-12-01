use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::error::{Error, Result};
use crate::registry::Registry;
use crate::scanner::inline_env;
use crate::settings::Settings;
use crate::traits::{FrameworkAdapter, Integration, Platform};
use crate::types::{ActionResult, ActionSpec, ExecContext, Inventory, Item, StopPolicy};

/// Cap on lifecycle command output so a chatty `logs` command cannot flood the
/// webview. Only the last lines are kept (a tail, not a full capture).
pub const LOG_MAX_LINES: usize = 1000;
pub const STATUS_MAX_LINES: usize = 200;
/// A `logs` command may be a long-lived tail. Stream it for up to 30 seconds
/// (or until the UI stops it), then return the bounded tail we captured.
pub const LIFECYCLE_TIMEOUT: Duration = Duration::from_secs(30);

/// One line (or the terminal marker) of a streamed lifecycle command. The app
/// layer forwards these verbatim as `log_chunk` events; the core crate stays
/// free of any Tauri dependency.
#[derive(Debug, Clone, Serialize)]
pub struct LogChunk {
    pub item_id: String,
    pub action_id: String,
    pub line: String,
    pub seq: u64,
    pub done: bool,
}

/// Optional sink for a streaming lifecycle command. `emit` is called from the
/// collector thread; `stopped` is shared with the `stop_log_stream` command.
pub struct LogStream {
    pub item_id: String,
    pub action_id: String,
    pub emit: Arc<dyn Fn(LogChunk) + Send + Sync>,
    pub stopped: Arc<AtomicBool>,
}

/// Runtimes we are willing to signal. Compiled app binaries are matched by
/// their base name too, so the list doubles as a coarse allowlist.
pub const ALLOWED_RUNTIMES: &[&str] = &[
    "node", "bun", "deno", "python", "python3", "ruby", "go", "php", "java",
    "pnpm", "npm", "yarn", "next", "next-server", "vite", "nuxt", "nuxi",
    "astro", "uvicorn", "gunicorn", "django-admin", "artisan", "rails", "puma",
];

/// Strip either path separator and an optional Windows `.exe` suffix so a
/// process executable can be compared against `ALLOWED_RUNTIMES` on any OS.
pub fn normalize_executable(name: &str) -> &str {
    let base = name.rsplit(|c| c == '/' || c == '\\').next().unwrap_or(name);
    if base.len() > 4 && base[base.len() - 4..].eq_ignore_ascii_case(".exe") {
        &base[..base.len() - 4]
    } else {
        base
    }
}

/// Case-insensitive allowlist check that understands Windows path/suffix forms.
pub fn is_allowed_runtime(name: &str) -> bool {
    let normalized = normalize_executable(name);
    ALLOWED_RUNTIMES
        .iter()
        .any(|runtime| runtime.eq_ignore_ascii_case(normalized))
}

/// Best-effort current account name. Unix exposes `USER`, Windows `USERNAME`.
pub fn current_user() -> Option<String> {
    ["USER", "USERNAME"]
        .into_iter()
        .filter_map(|key| std::env::var(key).ok())
        .find(|value| !value.is_empty())
}

pub struct ActionExecutor {
    pub platform: Arc<dyn Platform>,
    pub integrations: Arc<Registry<dyn Integration>>,
    /// Adapters supply the (fixed) argv for `status` and `logs` actions.
    pub adapters: Arc<Registry<dyn FrameworkAdapter>>,
    /// Shared with the app; the configured allowlist is re-read on every
    /// validation so Settings changes apply without restarting the poller.
    pub settings: Arc<RwLock<Settings>>,
}

impl ActionExecutor {
    pub fn new(
        platform: Arc<dyn Platform>,
        integrations: Arc<Registry<dyn Integration>>,
        adapters: Arc<Registry<dyn FrameworkAdapter>>,
        settings: Arc<RwLock<Settings>>,
    ) -> Self {
        Self { platform, integrations, adapters, settings }
    }

    /// Single safety path for both the popover and the native tray menu.
    pub fn execute(
        &self,
        item: &Item,
        action_id: &str,
        ctx: &ExecContext,
        snapshot: &Inventory,
    ) -> ActionResult {
        self.execute_with_logs(item, action_id, ctx, snapshot, None)
    }

    /// Same path, with an optional live-output sink for `status` / `logs`.
    /// Without a sink the command keeps the original bounded-snapshot behaviour.
    pub fn execute_with_logs(
        &self,
        item: &Item,
        action_id: &str,
        ctx: &ExecContext,
        snapshot: &Inventory,
        stream: Option<&LogStream>,
    ) -> ActionResult {
        let Some(action) = item.actions.iter().find(|action| action.id == action_id) else {
            return ActionResult::err(format!("Unknown action '{action_id}'"));
        };

        if item.source == "server" {
            self.execute_server(item, action, ctx, snapshot, stream)
        } else if let Some(integration) = self.integrations.find(&item.source) {
            match integration.execute(item, action_id, ctx) {
                Ok(result) => result,
                Err(err) => ActionResult::err(err.to_string()),
            }
        } else {
            ActionResult::err(format!("Unknown source '{}'", item.source))
        }
    }

    fn execute_server(
        &self,
        item: &Item,
        action: &ActionSpec,
        ctx: &ExecContext,
        snapshot: &Inventory,
        stream: Option<&LogStream>,
    ) -> ActionResult {
        let pid = match parse_server_pid(&item.id) {
            Some(pid) => pid,
            None => return ActionResult::err("Malformed server id"),
        };

        // UI-only actions need no process validation.
        if matches!(action.id.as_str(), "open" | "copy-url" | "reveal") {
            return ActionResult::ok(format!("Action '{}' dispatched", action.id));
        }

        // Custom actions are scoped to the row's project root by the scanner
        // and validated once by Settings::sanitize. They still pass through the
        // allowlist and bounded-output runner on every execution.
        if let Some(custom_id) = action.id.strip_prefix("custom:") {
            let custom = self
                .settings
                .read()
                .ok()
                .and_then(|settings| {
                    settings.custom_actions.iter().find(|action| action.id == custom_id).cloned()
                });
            return match custom {
                Some(action) => self.run_lifecycle_command(
                    &std::iter::once(action.program.clone()).chain(action.args).collect::<Vec<_>>(),
                    &action.project_root,
                    STATUS_MAX_LINES,
                    stream,
                ),
                None => ActionResult::err(format!("Unknown custom action '{custom_id}'")),
            };
        }

        // `start` launches a fresh process from the manifest, so there is no
        // live target to revalidate. It still goes through the allowlist and
        // the same explicit-argv rule as every other command.
        if action.id == "start" {
            let server = snapshot.servers.iter().find(|server| server.pid == pid);
            let root = server.map(|server| server.cwd.as_path()).unwrap_or_else(|| Path::new(""));
            let framework = server.map(|server| server.framework.as_str()).unwrap_or("");
            return match crate::startup::derive_start(root, framework) {
                Some(command) => self.run_start_command(&command),
                None => ActionResult::err("No start command could be derived from this project"),
            };
        }

        let target = match self.validate_target(pid, snapshot) {
            Ok(target) => target,
            Err(err) => return ActionResult::err(err.to_string()),
        };

        match action.id.as_str() {
            "stop" | "force-stop" => {
                let policy = if action.id == "force-stop" {
                    StopPolicy { grace_secs: 0, kill_after_grace: true, stop_parent: true }
                } else {
                    snapshot
                        .servers
                        .iter()
                        .find(|server| server.pid == pid)
                        .map(|server| server.stop_policy.clone())
                        .unwrap_or_default()
                };
                match self.platform.terminate_tree(pid, &policy) {
                    Ok(()) => ActionResult::ok(format!("Stopped process tree rooted at {pid}")),
                    Err(err) => ActionResult::err(err.to_string()),
                }
            }
            "restart" => self.restart(&target, ctx),
            "status" | "logs" => match self.lifecycle_command(pid, snapshot, &action.id) {
                Some((argv, cwd)) => {
                    let limit = if action.id == "logs" { LOG_MAX_LINES } else { STATUS_MAX_LINES };
                    self.run_lifecycle_command(&argv, &cwd, limit, stream)
                }
                None => ActionResult::err("This server has no command for that action"),
            },
            other => ActionResult::err(format!("Unsupported server action '{other}'")),
        }
    }

    /// Resolve the fixed argv and working directory for a lifecycle action
    /// from the winning adapter. No user input ever reaches this command.
    fn lifecycle_command(
        &self,
        pid: u32,
        snapshot: &Inventory,
        kind: &str,
    ) -> Option<(Vec<String>, PathBuf)> {
        let server = snapshot.servers.iter().find(|server| server.pid == pid)?;
        let adapter = self.adapters.find(&server.framework)?;
        let lifecycle = adapter.lifecycle()?;
        let argv = match kind {
            "status" => lifecycle.status,
            "logs" => lifecycle.logs,
            _ => None,
        }?;
        if argv.is_empty() {
            return None;
        }
        Some((argv, server.cwd.clone()))
    }

    /// Run an adapter-provided command, streaming each line to an optional sink
    /// and returning the last `max_lines` lines of combined stdout/stderr. No
    /// shell is involved: argv comes from a fixed adapter or an allowlisted
    /// custom action. The command stops after `LIFECYCLE_TIMEOUT`, when the
    /// shared `stopped` flag is set, or when it exits on its own. Without a
    /// sink the original bounded-snapshot behaviour is preserved verbatim.
    fn run_lifecycle_command(
        &self,
        argv: &[String],
        cwd: &Path,
        max_lines: usize,
        stream: Option<&LogStream>,
    ) -> ActionResult {
        let program = match argv.first() {
            Some(program) => program,
            None => return ActionResult::err("Empty lifecycle command"),
        };
        let allowed = self
            .settings
            .read()
            .map(|settings| settings.is_runtime_allowed(program))
            .unwrap_or(false);
        if !allowed {
            return ActionResult::err(format!(
                "Lifecycle command '{program}' is not an allowed runtime"
            ));
        }

        let mut command = Command::new(program);
        command
            .args(&argv[1..])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if !cwd.as_os_str().is_empty() {
            command.current_dir(cwd);
        }
        #[cfg(windows)]
        {
            // Do not flash a console window when polling a dev server's logs.
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }

        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => return ActionResult::err(format!("Could not run '{program}': {error}")),
        };

        // Reader threads drain both pipes into a channel so a chatty process
        // can never fill its pipe buffer and block. One collector owns the
        // bounded ring and emits chunks in arrival order with a single seq.
        let (sender, receiver) = mpsc::channel::<String>();
        let mut pipes: Vec<Box<dyn Read + Send>> = Vec::new();
        if let Some(stdout) = child.stdout.take() {
            pipes.push(Box::new(stdout));
        }
        if let Some(stderr) = child.stderr.take() {
            pipes.push(Box::new(stderr));
        }
        let readers: Vec<_> = pipes
            .into_iter()
            .map(|pipe| {
                let sender = sender.clone();
                thread::spawn(move || {
                    for line in BufReader::new(pipe).lines().map_while(std::result::Result::ok) {
                        if sender.send(line).is_err() {
                            break;
                        }
                    }
                })
            })
            .collect();
        drop(sender);

        let lines: Arc<Mutex<VecDeque<String>>> = Arc::new(Mutex::new(VecDeque::new()));
        let seq = Arc::new(AtomicU64::new(0));
        let finish = Arc::new(AtomicBool::new(false));
        let collector_lines = lines.clone();
        let collector_seq = seq.clone();
        let collector_finish = finish.clone();
        let emit = stream.map(|sink| sink.emit.clone());
        let item_id = stream.map(|sink| sink.item_id.clone()).unwrap_or_default();
        let action_id = stream.map(|sink| sink.action_id.clone()).unwrap_or_default();
        let collector = thread::spawn(move || {
            while !collector_finish.load(Ordering::SeqCst) {
                match receiver.recv_timeout(Duration::from_millis(25)) {
                    Ok(line) => {
                        if let Ok(mut buffer) = collector_lines.lock() {
                            if buffer.len() == max_lines {
                                buffer.pop_front();
                            }
                            buffer.push_back(line.clone());
                        }
                        if let Some(emit) = &emit {
                            let number = collector_seq.fetch_add(1, Ordering::SeqCst);
                            emit(LogChunk {
                                item_id: item_id.clone(),
                                action_id: action_id.clone(),
                                line,
                                seq: number,
                                done: false,
                            });
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        });

        let started = Instant::now();
        let mut timed_out = false;
        let mut stopped = false;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => {
                    if stream.map_or(false, |sink| sink.stopped.load(Ordering::SeqCst)) {
                        stopped = true;
                        let _ = child.kill();
                        let _ = child.wait();
                        break;
                    }
                    if started.elapsed() >= LIFECYCLE_TIMEOUT {
                        timed_out = true;
                        let _ = child.kill();
                        let _ = child.wait();
                        break;
                    }
                    thread::sleep(Duration::from_millis(25));
                }
                Err(error) => {
                    finish.store(true, Ordering::SeqCst);
                    let _ = collector.join();
                    let _ = child.kill();
                    return ActionResult::err(format!("Could not read '{program}': {error}"));
                }
            }
        }

        // Give readers a brief grace period to drain buffered output. A
        // surviving grandchild can keep a pipe open, so never join forever.
        let deadline = Instant::now() + Duration::from_millis(250);
        for reader in &readers {
            while !reader.is_finished() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(10));
            }
        }
        finish.store(true, Ordering::SeqCst);
        let _ = collector.join();
        if let Some(sink) = stream {
            let number = seq.fetch_add(1, Ordering::SeqCst);
            (sink.emit)(LogChunk {
                item_id: sink.item_id.clone(),
                action_id: sink.action_id.clone(),
                line: String::new(),
                seq: number,
                done: true,
            });
        }

        let captured: Vec<String> = lines
            .lock()
            .map(|buffer| buffer.iter().cloned().collect())
            .unwrap_or_default();
        let message = if timed_out {
            format!(
                "Stopped '{program}' after {}s · captured {} lines",
                LIFECYCLE_TIMEOUT.as_secs(),
                captured.len()
            )
        } else if stopped {
            format!("Stopped '{program}' · captured {} lines", captured.len())
        } else {
            format!("Captured {} lines", captured.len())
        };
        ActionResult {
            ok: true,
            message,
            data: Some(serde_json::json!({
                "kind": "command_output",
                "command": argv.join(" "),
                "lines": captured,
                "timed_out": timed_out,
                "stopped": stopped,
            })),
        }
    }

    /// Spawn a manifest-derived start command. No shell, no inherited secrets
    /// beyond the child's own environment, and the program must be allowlisted.
    fn run_start_command(&self, command: &crate::startup::StartCommand) -> ActionResult {
        let allowed = self
            .settings
            .read()
            .ok()
            .map(|settings| settings.is_runtime_allowed(&command.program))
            .unwrap_or_else(|| is_allowed_runtime(&command.program));
        if !allowed {
            return ActionResult::err(format!(
                "Start program '{}' is not an allowed runtime",
                command.program
            ));
        }
        let mut process = Command::new(&command.program);
        process
            .args(&command.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if !command.cwd.as_os_str().is_empty() {
            process.current_dir(&command.cwd);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            process.creation_flags(0x0800_0000);
        }
        match process.spawn() {
            Ok(child) => ActionResult::ok(format!(
                "Started '{}' as PID {}",
                command.program,
                child.id()
            )),
            Err(error) => ActionResult::err(format!(
                "Could not start '{}': {error}",
                command.program
            )),
        }
    }

    /// PID re-check, whitelist, user and ancestry checks. Refuses on any mismatch.
    pub fn validate_target(&self, pid: u32, snapshot: &Inventory) -> Result<crate::types::ProcessInfo> {
        let min_pid = self.platform.min_pid();
        if pid < min_pid {
            return Err(Error::UnsafeTarget(format!("PID {pid} is below {min_pid}")));
        }

        let live = self.platform.process(pid)?;
        let scanned = snapshot
            .servers
            .iter()
            .find(|server| server.pid == pid)
            .ok_or_else(|| Error::UnsafeTarget(format!("PID {pid} was not in the last scan")))?;

        if live.cmdline != scanned.cmdline {
            return Err(Error::StaleProcess(format!(
                "command line for PID {pid} changed since the scan"
            )));
        }
        let started_delta = live
            .started
            .duration_since(scanned.started)
            .unwrap_or_else(|_| scanned.started.duration_since(live.started).unwrap_or_default());
        if started_delta > Duration::from_secs(2) {
            return Err(Error::StaleProcess(format!(
                "start time for PID {pid} changed since the scan"
            )));
        }

        // The configured list gates which servers Devvisor will act on. Each
        // platform keeps its own built-in allowlist as an independent safety
        // floor when deciding which *parent* processes join a tree stop, so
        // widening this list cannot bypass that check.
        let executable = live.executable();
        let allowed = self
            .settings
            .read()
            .ok()
            .map(|guard| guard.is_runtime_allowed(executable))
            // A poisoned settings lock must not silently widen the allowlist.
            .unwrap_or_else(|| is_allowed_runtime(executable));
        if !allowed {
            return Err(Error::UnsafeTarget(format!(
                "'{executable}' is not an allowed dev runtime"
            )));
        }

        if let Some(current_user) = current_user() {
            if !live.user.eq_ignore_ascii_case(&current_user) {
                return Err(Error::UnsafeTarget(format!(
                    "PID {pid} is owned by '{}', not '{current_user}'",
                    live.user
                )));
            }
        }

        Ok(live)
    }

    /// Best-effort restart: reuses the original command, working directory and
    /// inline `PORT=…` assignments. Refuses rather than guessing when a command
    /// cannot be reconstructed.
    fn restart(&self, process: &crate::types::ProcessInfo, ctx: &ExecContext) -> ActionResult {
        let env = inline_env(&process.cmdline);
        let rest: Vec<&String> = process
            .cmdline
            .iter()
            .skip_while(|token| token.contains('=') && token.split('=').next().is_some_and(|k| k.chars().all(|c| c.is_ascii_uppercase() || c == '_')))
            .collect();

        let Some(program) = rest.first() else {
            return ActionResult::err("Cannot reconstruct restart command");
        };
        let program_path = Path::new(program.as_str());
        if !program_path.exists() && which(program).is_none() {
            return ActionResult::err(format!(
                "Exact restart unavailable: '{}' is no longer on disk",
                program
            ));
        }

        let args: Vec<&String> = rest[1..].to_vec();
        let mut command = Command::new(program.as_str());
        command.args(args).envs(&env);
        // Windows process APIs do not always expose a working directory. An
        // empty path is not a valid `current_dir`, so let the child inherit
        // ours instead of refusing the restart.
        if !process.cwd.as_os_str().is_empty() {
            command.current_dir(&process.cwd);
        }
        for (key, value) in &ctx.params {
            if key.starts_with("env.") {
                command.env(&key[4..], value);
            }
        }

        match command.spawn() {
            Ok(child) => ActionResult::ok(format!(
                "Restarted '{}' as PID {}",
                program,
                child.id()
            )),
            Err(err) => ActionResult::err(format!("Restart failed: {err}")),
        }
    }
}

/// Minimal PATH lookup so `[pnpm, node, …]`-style commands can be restarted.
fn which(program: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(program))
        .find(|candidate| candidate.is_file())
}

fn parse_server_pid(id: &str) -> Option<u32> {
    let mut parts = id.split(':');
    if parts.next() != Some("server") {
        return None;
    }
    parts.next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_server_pid() {
        assert_eq!(parse_server_pid("server:4242:3000"), Some(4242));
        assert_eq!(parse_server_pid("docker:abc"), None);
    }

    #[test]
    fn whitelist_contains_common_runtimes() {
        assert!(ALLOWED_RUNTIMES.contains(&"node"));
        assert!(ALLOWED_RUNTIMES.contains(&"uvicorn"));
        assert!(!ALLOWED_RUNTIMES.contains(&"launchd"));
    }

    #[test]
    fn normalizes_windows_executable_names() {
        assert_eq!(normalize_executable(r"C:\Program Files\nodejs\node.exe"), "node");
        assert_eq!(normalize_executable("/usr/local/bin/python3"), "python3");
        assert_eq!(normalize_executable("NEXT-SERVER.EXE"), "NEXT-SERVER");
    }

    #[test]
    fn allowlist_accepts_windows_spellings() {
        assert!(is_allowed_runtime(r"C:\Program Files\nodejs\node.exe"));
        assert!(is_allowed_runtime("Vite.EXE"));
        assert!(!is_allowed_runtime(r"C:\Windows\System32\cmd.exe"));
    }

    #[test]
    fn log_chunks_serialize_with_the_event_field_names() {
        let chunk = LogChunk {
            item_id: "server:1:3000".into(),
            action_id: "logs".into(),
            line: "first".into(),
            seq: 7,
            done: false,
        };
        let value = serde_json::to_value(&chunk).unwrap();
        assert_eq!(value["item_id"], "server:1:3000");
        assert_eq!(value["action_id"], "logs");
        assert_eq!(value["line"], "first");
        assert_eq!(value["seq"], 7);
        assert_eq!(value["done"], false);
    }

    #[test]
    fn lifecycle_timeout_is_the_new_thirty_seconds() {
        assert_eq!(LIFECYCLE_TIMEOUT, Duration::from_secs(30));
        assert_eq!(LOG_MAX_LINES, 1000);
    }
}
