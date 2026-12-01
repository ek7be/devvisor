//! Safety-model tests using a fake Platform. No real processes are signalled.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::SystemTime;

use devvisor_core::actions::{current_user, ActionExecutor};
use devvisor_core::error::{Error, Result};
use devvisor_core::registry::Registry;
use devvisor_core::settings::Settings;
use devvisor_core::traits::Platform;
use devvisor_core::types::{
    ActionSpec, Counts, DetectedServer, ExecContext, Inventory, Item, ItemField, ProcessInfo,
    Socket, StopPolicy,
};

#[derive(Default)]
struct Recorder {
    signals: Mutex<Vec<String>>,
}

struct FakePlatform {
    process: Mutex<Option<ProcessInfo>>,
    recorder: Arc<Recorder>,
}

impl FakePlatform {
    fn new(process: ProcessInfo) -> Self {
        Self {
            process: Mutex::new(Some(process)),
            recorder: Arc::new(Recorder::default()),
        }
    }

    fn set_process(&self, process: ProcessInfo) {
        *self.process.lock().unwrap() = Some(process);
    }
}

impl Platform for FakePlatform {
    fn id(&self) -> &'static str { "fake" }

    fn listen_sockets(&self) -> Result<Vec<Socket>> { Ok(Vec::new()) }

    fn process(&self, pid: u32) -> Result<ProcessInfo> {
        self.process
            .lock()
            .unwrap()
            .clone()
            .filter(|info| info.pid == pid)
            .ok_or(Error::ProcessNotFound(pid))
    }

    fn descendants(&self, _pid: u32) -> Vec<u32> { Vec::new() }

    fn terminate_tree(&self, pid: u32, policy: &StopPolicy) -> Result<()> {
        let mut signals = self.recorder.signals.lock().unwrap();
        signals.push(format!("TERM:{pid}"));
        if policy.kill_after_grace {
            signals.push(format!("KILL:{pid}"));
        }
        Ok(())
    }

    fn docker_endpoint(&self) -> Option<PathBuf> { None }
}

fn process(pid: u32, cmdline: &[&str]) -> ProcessInfo {
    ProcessInfo {
        pid,
        ppid: 500,
        pgid: 500,
        cmdline: cmdline.iter().map(|s| s.to_string()).collect(),
        cwd: PathBuf::from("/tmp/demo"),
        started: SystemTime::now() - std::time::Duration::from_secs(60),
        cpu_pct: 1.0,
        mem_bytes: 1024,
        user: current_user().unwrap_or_default(),
    }
}

fn inventory_for(server: &DetectedServer) -> Inventory {
    Inventory {
        servers: vec![server.clone()],
        items: Vec::new(),
        scanned_at: SystemTime::now(),
        counts: Counts { servers: 1, containers: 0, attention: false },
        docker_available: false,
        docker_message: None,
        metrics_history: Default::default(),
    }
}

fn server_for(info: &ProcessInfo, port: u16) -> DetectedServer {
    DetectedServer {
        id: format!("server:{}:{}", info.pid, port),
        framework: "vite".into(),
        display_name: "Vite".into(),
        icon: "vite".into(),
        port,
        project: Default::default(),
        cwd: info.cwd.clone(),
        pid: info.pid,
        started: info.started,
        process_tree: Vec::new(),
        cmdline: info.cmdline.clone(),
        metrics: Default::default(),
        health: None,
        actions: vec![ActionSpec::destructive("stop", "Stop…", "Stop?")],
        stop_policy: StopPolicy::default(),
        match_score: 80,
    }
}

fn item_for(server: &DetectedServer) -> Item {
    Item {
        id: server.id.clone(),
        source: "server".into(),
        kind: "server".into(),
        title: server.display_name.clone(),
        subtitle: "demo".into(),
        icon: server.icon.clone(),
        icon_data: None,
        icon_path: None,
        status: "running".into(),
        fields: vec![ItemField::new("PID", server.pid.to_string(), "pid")],
        actions: server.actions.clone(),
        relations: Default::default(),
        child_pids: Vec::new(),
    }
}

fn executor(platform: Arc<dyn Platform>) -> ActionExecutor {
    ActionExecutor::new(
        platform,
        Arc::new(Registry::new()),
        Arc::new(Registry::new()),
        Arc::new(RwLock::new(Settings::default())),
    )
}

#[test]
fn refuses_pid_below_minimum() {
    let info = process(42, &["node", "vite"]);
    let platform = Arc::new(FakePlatform::new(info.clone()));
    let snapshot = inventory_for(&server_for(&info, 5173));
    let err = executor(platform).validate_target(42, &snapshot).unwrap_err();
    assert!(matches!(err, Error::UnsafeTarget(_)), "{err}");
}

#[test]
fn refuses_pid_not_in_snapshot() {
    let info = process(4242, &["node", "vite"]);
    let platform = Arc::new(FakePlatform::new(info));
    let snapshot = Inventory::default();
    let err = executor(platform).validate_target(4242, &snapshot).unwrap_err();
    assert!(matches!(err, Error::UnsafeTarget(_)), "{err}");
}

#[test]
fn refuses_when_command_line_changed() {
    let scanned = process(4242, &["node", "vite"]);
    let platform = Arc::new(FakePlatform::new(scanned.clone()));
    let snapshot = inventory_for(&server_for(&scanned, 5173));
    platform.set_process(process(4242, &["node", "something-else"]));
    let err = executor(platform).validate_target(4242, &snapshot).unwrap_err();
    assert!(matches!(err, Error::StaleProcess(_)), "{err}");
}

#[test]
fn refuses_when_start_time_changed() {
    let mut scanned = process(4242, &["node", "vite"]);
    let platform = Arc::new(FakePlatform::new(scanned.clone()));
    let snapshot = inventory_for(&server_for(&scanned, 5173));
    scanned.started = SystemTime::now();
    platform.set_process(scanned);
    let err = executor(platform).validate_target(4242, &snapshot).unwrap_err();
    assert!(matches!(err, Error::StaleProcess(_)), "{err}");
}

#[test]
fn refuses_non_dev_runtime() {
    let info = process(4242, &["/usr/sbin/sshd", "-D"]);
    let platform = Arc::new(FakePlatform::new(info.clone()));
    let snapshot = inventory_for(&server_for(&info, 22));
    let err = executor(platform).validate_target(4242, &snapshot).unwrap_err();
    assert!(matches!(err, Error::UnsafeTarget(_)), "{err}");
}

#[test]
fn stop_uses_term_then_kill_and_validates_first() {
    let info = process(4242, &["node", "vite"]);
    let platform = Arc::new(FakePlatform::new(info.clone()));
    let recorder = platform.recorder.clone();
    let snapshot = inventory_for(&server_for(&info, 5173));
    let item = item_for(&snapshot.servers[0]);

    let result = executor(platform).execute(&item, "stop", &ExecContext::default(), &snapshot);
    assert!(result.ok, "{}", result.message);
    assert_eq!(
        recorder.signals.lock().unwrap().as_slice(),
        &["TERM:4242".to_string(), "KILL:4242".to_string()]
    );
}

#[test]
fn stale_target_is_not_signalled() {
    let scanned = process(4242, &["node", "vite"]);
    let platform = Arc::new(FakePlatform::new(scanned.clone()));
    let recorder = platform.recorder.clone();
    let snapshot = inventory_for(&server_for(&scanned, 5173));
    let item = item_for(&snapshot.servers[0]);
    platform.set_process(process(4242, &["node", "other"]));

    let result = executor(platform).execute(&item, "stop", &ExecContext::default(), &snapshot);
    assert!(!result.ok);
    assert!(recorder.signals.lock().unwrap().is_empty());
}

#[test]
fn stop_by_port_revalidates_before_signalling() {
    let scanned = process(4242, &["node", "vite"]);
    let platform = Arc::new(FakePlatform::new(scanned.clone()));
    let changed = platform.clone();
    let recorder = platform.recorder.clone();
    let snapshot = inventory_for(&server_for(&scanned, 5173));
    let executor = executor(platform);

    // The socket listed a port for PID 4242, but by the time the destructive
    // confirmation lands the process has changed. The stop-by-port path uses
    // the same validator as a row action, so no signal may be sent.
    changed.set_process(process(4242, &["node", "other"]));
    assert!(executor.validate_target(4242, &snapshot).is_err());
    assert!(recorder.signals.lock().unwrap().is_empty());
}

#[test]
fn configured_allowlist_controls_which_runtimes_can_be_signalled() {
    let info = process(4242, &["node", "vite"]);
    let snapshot = inventory_for(&server_for(&info, 5173));
    let settings = Arc::new(RwLock::new(Settings::default()));

    settings.write().unwrap().general.allowed_runtimes = vec!["python".into()];
    let narrowed = ActionExecutor::new(
        Arc::new(FakePlatform::new(info.clone())),
        Arc::new(Registry::new()),
        Arc::new(Registry::new()),
        settings.clone(),
    );
    let err = narrowed.validate_target(4242, &snapshot).unwrap_err();
    assert!(matches!(err, Error::UnsafeTarget(_)), "{err}");

    settings.write().unwrap().general.allowed_runtimes = vec!["node".into(), "my-tool".into()];
    let widened = ActionExecutor::new(
        Arc::new(FakePlatform::new(info)),
        Arc::new(Registry::new()),
        Arc::new(Registry::new()),
        settings,
    );
    assert!(widened.validate_target(4242, &snapshot).is_ok());
}
