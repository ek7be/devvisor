use globset::GlobBuilder;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::serde_time;

/// Integration ids that provide container rows, disk usage and prune actions.
/// The scanner uses this to track engine availability generically, so adding a
/// third Docker-compatible runtime does not need another special case there.
pub const CONTAINER_ENGINE_IDS: &[&str] = &["docker", "podman"];

/// Presentation facts the webview needs once at startup to pick a default
/// theme. `os` is the compile-time target ("macos" | "linux" | "windows");
/// `theme` is the native light/dark hint when the platform exposes one, or
/// "system" when the webview should use `prefers-color-scheme` instead.
#[derive(Debug, Clone, Serialize)]
pub struct UiEnvironment {
    pub os: String,
    pub theme: String,
}

/// A TCP listening socket reported by the platform. `pair_id` collapses the
/// IPv4/IPv6 duplicate that most dev servers create for a single listener.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Socket {
    pub port: u16,
    pub addr: String,
    pub pid: u32,
    pub ipv6: bool,
    pub pair_id: String,
}

/// One established TCP connection as seen by the platform. The `remote_*`
/// fields let the core relate a host dev server to a container that publishes
/// the same host port.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connection {
    pub pid: u32,
    pub local_port: u16,
    pub remote_port: u16,
    /// Normalized remote host (`localhost` for loopback addresses).
    pub remote_addr: String,
}

/// Kinds written to the local activity log. Stored as strings (like `Item.kind`)
/// so a later feature can add an entry without changing the on-disk schema.
pub struct ActivityKind;

impl ActivityKind {
    pub const HEALTH: &'static str = "health";
    pub const THRESHOLD: &'static str = "threshold";
    pub const SERVER_STARTED: &'static str = "server-started";
    pub const SERVER_STOPPED: &'static str = "server-stopped";
    pub const ORPHAN: &'static str = "orphan";
    pub const CUSTOM_ACTION: &'static str = "custom-action";
    pub const START_FAILED: &'static str = "start-failed";
    /// A user-supplied, data-only adapter file failed validation.
    pub const ADAPTER_ERROR: &'static str = "adapter-error";
}

/// One entry in the bounded, local-only activity log. `at_unix` is whole
/// seconds since the epoch (the persisted-history convention, unlike the
/// millisecond `SystemTime` used by live snapshot types).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityEvent {
    pub id: String,
    pub at_unix: u64,
    pub kind: String,
    #[serde(default)]
    pub item_id: Option<String>,
    pub title: String,
    pub detail: String,
}

/// One listening socket as presented by the Ports view. Owner and framework
/// are resolved once by the backend so the webview never touches a socket.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocketView {
    pub port: u16,
    pub addr: String,
    pub pid: u32,
    pub owner: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessInfo {
    pub pid: u32,
    pub ppid: u32,
    pub pgid: u32,
    pub cmdline: Vec<String>,
    pub cwd: PathBuf,
    #[serde(with = "serde_time")]
    pub started: SystemTime,
    pub cpu_pct: f32,
    pub mem_bytes: u64,
    pub user: String,
}

impl ProcessInfo {
    /// The first token, without a leading path. Used by the runtime whitelist.
    pub fn executable(&self) -> &str {
        self.cmdline
            .first()
            .map(|s| {
                s.rsplit('/').next().unwrap_or(s)
            })
            .unwrap_or("")
    }

    pub fn command_text(&self) -> String {
        self.cmdline.join(" ")
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectInfo {
    pub root: PathBuf,
    pub name: String,
    pub git_branch: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Metrics {
    pub cpu_pct: f32,
    pub mem_bytes: u64,
    pub uptime_secs: u64,
}

/// One point of a server's recent metric history. Bounded to the last 60
/// samples (~2 minutes at the default 2-second scan interval).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricSample {
    pub at_unix: u64,
    pub cpu_pct: f32,
    pub mem_bytes: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HealthStatus {
    #[default]
    Unknown,
    Healthy,
    Unhealthy,
    Unsupported,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthSpec {
    /// Path or full URL to probe.
    pub path: String,
    pub expect_status: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifecycleSpec {
    pub status: Option<Vec<String>>,
    pub logs: Option<Vec<String>>,
    pub stop: Option<Vec<String>>,
    pub restart: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StopPolicy {
    /// Seconds between TERM and KILL.
    pub grace_secs: u64,
    /// Whether to escalate to KILL after the grace period.
    pub kill_after_grace: bool,
    /// Stop the parent process when it is part of the dev tree.
    pub stop_parent: bool,
}

impl Default for StopPolicy {
    fn default() -> Self {
        Self {
            grace_secs: 5,
            kill_after_grace: true,
            stop_parent: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionSpec {
    pub id: String,
    pub label: String,
    pub icon: Option<String>,
    pub destructive: bool,
    pub needs_confirm: bool,
    pub confirm_message: Option<String>,
}

impl ActionSpec {
    pub fn simple(id: &str, label: &str) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            destructive: false,
            needs_confirm: false,
            confirm_message: None,
        }
    }

    pub fn destructive(id: &str, label: &str, confirm: &str) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            destructive: true,
            needs_confirm: true,
            confirm_message: Some(confirm.into()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionResult {
    pub ok: bool,
    pub message: String,
    #[serde(default)]
    pub data: Option<serde_json::Value>,
}

impl ActionResult {
    pub fn ok(message: impl Into<String>) -> Self {
        Self { ok: true, message: message.into(), data: None }
    }
    pub fn err(message: impl Into<String>) -> Self {
        Self { ok: false, message: message.into(), data: None }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedServer {
    pub id: String,
    pub framework: String,
    pub display_name: String,
    pub icon: String,
    pub port: u16,
    pub project: ProjectInfo,
    pub cwd: PathBuf,
    pub pid: u32,
    #[serde(with = "serde_time")]
    pub started: SystemTime,
    pub process_tree: Vec<u32>,
    pub cmdline: Vec<String>,
    pub metrics: Metrics,
    pub health: Option<HealthStatus>,
    pub actions: Vec<ActionSpec>,
    pub stop_policy: StopPolicy,
    /// Score from the winning adapter, surfaced for debugging/fixtures.
    pub match_score: u8,
}

/// Correlation hints used to infer stacks automatically. This is internal to
/// the app and never serialized to the UI, which only consumes the resolved
/// `group` / `links` fields on `ItemRelations`.
#[derive(Debug, Clone, Default)]
pub struct StackSignals {
    /// Identity tokens: container name, compose service/project and
    /// dev-server project name. Networks and volumes live in the fields below
    /// so shared infrastructure cannot override a project's identity.
    pub names: Vec<String>,
    /// Non-default Docker network names.
    pub networks: Vec<String>,
    /// Host paths: compose working dirs, bind-mount sources and dev project roots.
    pub paths: Vec<PathBuf>,
    /// Named volumes attached to a container.
    pub volumes: Vec<String>,
}

/// A port a server connects to that belongs to another service. Derived from
/// the same outbound connection records used for stack inference; loopback
/// self-connections are skipped by the scanner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortDependency {
    pub port: u16,
    #[serde(default)]
    pub label: Option<String>,
}

/// Relationship metadata computed by the scanner. The UI is intentionally
/// dumb: it only renders groups and edges described by these fields.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ItemRelations {
    /// Items sharing this id belong to one stack. Derived automatically from
    /// correlated metadata; `inferred:<token>` is synthesized by the scanner.
    #[serde(default)]
    pub group: Option<String>,
    /// Human label for the stack header.
    #[serde(default)]
    pub group_label: Option<String>,
    /// Ports relevant for relationships: outbound destinations for servers,
    /// published host ports for containers.
    #[serde(default)]
    pub ports: Vec<u16>,
    /// Ids of items connected to this one (the edges of the stack graph).
    #[serde(default)]
    pub links: Vec<String>,
    /// Named outbound ports this item depends on (e.g. a local Postgres).
    #[serde(default)]
    pub dependencies: Vec<PortDependency>,
    /// Metadata used to infer stacks. Internal: skipped in serde so the UI
    /// payload stays unchanged.
    #[serde(skip)]
    pub signals: StackSignals,
}

/// A generic, UI-agnostic row returned by any Integration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    /// Integration id that produced this item (e.g. `docker`).
    pub source: String,
    /// `server` or `container` etc. Drives grouping in the UI.
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    pub icon: String,
    pub status: String,
    /// Optional data URL for a project-provided icon (favicon/app icon).
    /// When absent the UI falls back to the brand glyph or icon letter.
    #[serde(default)]
    pub icon_data: Option<String>,
    /// Filesystem root used to find a project icon. Internal to the app: the
    /// scanner sets it for server rows and the poller resolves it before the
    /// inventory is sent to the UI.
    #[serde(skip)]
    pub icon_path: Option<PathBuf>,
    pub fields: Vec<ItemField>,
    pub actions: Vec<ActionSpec>,
    /// Optional clustering/edge metadata. Defaults keep older callers working.
    #[serde(default)]
    pub relations: ItemRelations,
    /// Child process ids from the detected process tree. Shown as copyable
    /// chips in expanded details; never used as a signal path.
    #[serde(default)]
    pub child_pids: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemField {
    pub label: String,
    pub value: String,
    /// One of `text`, `port`, `pid`, `bytes`, `duration`, `badge`.
    pub kind: String,
}

impl ItemField {
    pub fn new(label: &str, value: impl Into<String>, kind: &str) -> Self {
        Self { label: label.into(), value: value.into(), kind: kind.into() }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Counts {
    pub servers: usize,
    pub containers: usize,
    pub attention: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Inventory {
    pub servers: Vec<DetectedServer>,
    pub items: Vec<Item>,
    #[serde(with = "serde_time")]
    pub scanned_at: SystemTime,
    pub counts: Counts,
    pub docker_available: bool,
    pub docker_message: Option<String>,
    /// Recent CPU/memory samples per server id, for the sparklines. Filled by
    /// the poller from its in-memory history; additive so an older payload
    /// without the field still deserializes.
    #[serde(default)]
    pub metrics_history: HashMap<String, VecDeque<MetricSample>>,
}

impl Default for Inventory {
    fn default() -> Self {
        Self {
            servers: Vec::new(),
            items: Vec::new(),
            scanned_at: SystemTime::now(),
            counts: Counts::default(),
            docker_available: false,
            docker_message: None,
            metrics_history: HashMap::new(),
        }
    }
}

/// One container-engine volume, as returned by the read-only inspector.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VolumeInfo {
    pub name: String,
    pub driver: String,
    pub mountpoint: String,
    pub created_at: u64,
    pub used_by: Vec<String>,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DiskUsage {
    pub available: bool,
    pub images_bytes: u64,
    pub containers_bytes: u64,
    pub volumes_bytes: u64,
    pub build_cache_bytes: u64,
    /// Portion of the build cache the Engine reports as reclaimable.
    #[serde(default)]
    pub build_cache_reclaimable_bytes: u64,
    /// Size of images no container references.
    #[serde(default)]
    pub images_unused_bytes: u64,
    pub reclaimable_bytes: u64,
    pub message: Option<String>,
}

/// Options shared by the cleanup preview and the prune actions. Values are
/// strings because they travel over the same `params` map as every other
/// generic action (`until=24h`, `keep_storage=2gb`, …).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CleanupOptions {
    /// Engine `until` filter (`24h`, `168h`, …). `None` means any age.
    #[serde(default)]
    pub until: Option<String>,
    /// Include every unused image, not just dangling ones.
    #[serde(default)]
    pub all_images: bool,
    /// Keep this much build cache (`2gb`, `500m`, …). `None` means no budget.
    #[serde(default)]
    pub keep_storage: Option<String>,
    /// `full` asks integrations to run expensive dev-environment scans.
    /// The System page only needs the cheap Docker estimate.
    #[serde(default)]
    pub scope: Option<String>,
}

impl CleanupOptions {
    pub fn from_params(params: &HashMap<String, String>) -> Self {
        let until = params
            .get("until")
            .filter(|value| !value.is_empty() && value.as_str() != "all")
            .cloned();
        let all_images = params
            .get("all_images")
            .map(|value| matches!(value.as_str(), "true" | "1" | "on"))
            .unwrap_or(false);
        let keep_storage = params
            .get("keep_storage")
            .filter(|value| !value.is_empty() && value.as_str() != "none")
            .cloned();
        let scope = params.get("scope").filter(|value| !value.is_empty()).cloned();
        Self { until, all_images, keep_storage, scope }
    }

    pub fn to_params(&self) -> HashMap<String, String> {
        let mut params = HashMap::new();
        if let Some(until) = &self.until {
            params.insert("until".into(), until.clone());
        }
        if self.all_images {
            params.insert("all_images".into(), "true".into());
        }
        if let Some(keep_storage) = &self.keep_storage {
            params.insert("keep_storage".into(), keep_storage.clone());
        }
        if let Some(scope) = &self.scope {
            params.insert("scope".into(), scope.clone());
        }
        params
    }
}

/// Everything the UI needs to render a cleanup view instantly, without IO.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CleanupSnapshot {
    pub docker_plan: CleanupPlan,
    pub full_plan: CleanupPlan,
    pub project_scan: ProjectScan,
    pub refreshing: bool,
    pub refreshed_at_unix: u64,
}

/// User-tunable policy for the dev-environment sweeper. Stored locally as JSON;
/// no account, no telemetry.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CleanupConfig {
    /// Directories that may contain projects. Nothing outside them is touched.
    pub roots: Vec<PathBuf>,
    /// Substrings or glob patterns that protect a path from cleanup. Plain
    /// strings keep the original substring behaviour so older files still work.
    pub exclusions: Vec<String>,
    /// Minimum idle time for build output, in days.
    pub idle_days: u64,
    /// Minimum idle time for Python venvs/caches, in days.
    pub python_idle_days: u64,
    /// Age limit for tool logs, in days.
    pub tool_log_max_age_days: u64,
    /// When true the UI can only simulate a cleanup.
    pub dry_run: bool,
    /// Per-category switches; a missing key means enabled.
    pub enabled: std::collections::BTreeMap<String, bool>,
}

impl Default for CleanupConfig {
    fn default() -> Self {
        let home = std::env::var("HOME").unwrap_or_default();
        let roots = ["dev", "src", "projects", "worktrees", "dev/test-apps"]
            .iter()
            .map(|name| PathBuf::from(&home).join(name))
            .filter(|path| path.is_dir())
            .collect();
        Self {
            roots,
            exclusions: Vec::new(),
            idle_days: 7,
            python_idle_days: 14,
            tool_log_max_age_days: 30,
            dry_run: true,
            enabled: std::collections::BTreeMap::new(),
        }
    }
}

impl CleanupConfig {
    pub fn is_enabled(&self, category: &str) -> bool {
        self.enabled.get(category).copied().unwrap_or(true)
    }

    pub fn is_excluded(&self, path: &Path) -> bool {
        let text = path.to_string_lossy();
        // Windows renders paths with `\`, Unix with `/`. Match both spellings so
        // an exclusion typed with either separator works on every OS.
        let slashed = text.replace('\\', "/");
        self.exclusions.iter().any(|entry| {
            let pattern = entry.trim().replace('\\', "/");
            if pattern.is_empty() {
                return false;
            }
            // No negation in v1: an entry is either a plain substring or a glob.
            if !pattern.contains(['*', '?', '[']) {
                return text.contains(entry.as_str()) || slashed.contains(&pattern);
            }
            let prefixed = format!("**/{pattern}");
            [pattern.as_str(), prefixed.as_str()].iter().any(|candidate| {
                let Ok(glob) = GlobBuilder::new(candidate)
                    .literal_separator(true)
                    .build()
                else {
                    return false;
                };
                let matcher = glob.compile_matcher();
                matcher.is_match(&slashed) || matcher.is_match(text.as_ref())
            })
        })
    }
}

/// What a cleanup target actually does. Kept as data so the UI never needs to
/// know about programs, paths or git commands.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CleanupAction {
    /// Run an allowlisted tool with explicit arguments (no shell).
    Native { program: String, args: Vec<String> },
    /// Move a file/directory to the OS trash (recoverable). Used by manual
    /// cleanup; auto cleanup uses `Delete` so disk space is actually reclaimed.
    Trash { path: PathBuf },
    /// Permanently remove a reproducible artifact. Only produced by the
    /// low-storage auto sweeper, after the same revalidation as manual targets.
    /// Every removal is written to the audit manifest.
    Delete { path: PathBuf },
    /// `git worktree remove` — git can veto the removal.
    WorktreeRemove { root: PathBuf },
    /// `git maintenance run` / `git gc` in a repository.
    GitGc { root: PathBuf },
}

/// A single selectable thing the sweeper can remove.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupTarget {
    pub id: String,
    pub source: String,
    /// `cache` | `artifact` | `worktree` | `git-gc` | `ide-cache`
    pub category: String,
    pub label: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub action: CleanupAction,
    /// `safe` | `medium` | `high`
    pub risk: String,
    pub reason: String,
    pub enabled: bool,
    /// Owning project name for project-local targets; None for global caches.
    #[serde(default)]
    pub project: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectArtifact {
    pub path: PathBuf,
    pub kind: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DiscoveredProject {
    pub root: PathBuf,
    pub name: String,
    /// Stack id that identified this project (from the declarative registry).
    #[serde(default)]
    pub stack: String,
    pub branch: Option<String>,
    pub worktree: bool,
    pub last_activity_unix: Option<u64>,
    pub idle_days: u64,
    pub artifacts: Vec<ProjectArtifact>,
    pub git_clean: bool,
    pub excluded: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectScan {
    pub scanned_at_unix: u64,
    pub projects: Vec<DiscoveredProject>,
    pub errors: Vec<String>,
}

/// One row of the on-demand cleanup estimate shown on the System page.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CleanupCategory {
    pub id: String,
    pub label: String,
    /// Action id on the synthetic `docker:system` item that removes this data.
    pub action_id: String,
    pub confirm_message: Option<String>,
    pub count: usize,
    pub bytes: u64,
    pub reclaimable_bytes: u64,
    /// Volumes may hold real data, so they are excluded from the safe total.
    pub destructive: bool,
    pub detail: Option<String>,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub path: Option<PathBuf>,
    #[serde(default)]
    pub risk: String,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CleanupPlan {
    pub available: bool,
    pub message: Option<String>,
    pub categories: Vec<CleanupCategory>,
    pub options: CleanupOptions,
    pub total_reclaimable_bytes: u64,
    pub total_including_volumes_bytes: u64,
    /// Selectable targets produced by the dev-environment sweeper.
    #[serde(default)]
    pub targets: Vec<CleanupTarget>,
}

/// Machine-wide RAM and primary-volume storage, independent of Docker.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemMetrics {
    pub available: bool,
    pub memory_total_bytes: u64,
    pub memory_used_bytes: u64,
    pub memory_free_bytes: u64,
    pub disk_total_bytes: u64,
    pub disk_used_bytes: u64,
    pub disk_free_bytes: u64,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExecContext {
    pub params: HashMap<String, String>,
    pub force: bool,
}

/// Categories the low-storage sweeper is allowed to touch. Worktrees and git
/// maintenance are deliberately absent: worktrees may hold unmerged agent work
/// and must be reviewed manually, and git maintenance frees no disk space.
pub const AUTO_CLEANUP_CATEGORIES: &[&str] = &["cache", "artifact", "python", "ide-cache"];

/// Categories enabled by default for unattended cleanup.
pub fn default_auto_categories() -> BTreeMap<String, bool> {
    AUTO_CLEANUP_CATEGORIES
        .iter()
        .map(|id| ((*id).to_string(), true))
        .collect()
}

/// Policy for the low-storage auto sweeper. This is an additive, defaulted
/// section of the versioned settings file, so older files keep working.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoCleanupConfig {
    /// Master switch. Unattended cleanup never runs unless this is true.
    pub enabled: bool,
    /// Trigger when free storage falls to this many GB (or less).
    pub threshold_gb: f64,
    /// Stop selecting targets once roughly this much space would be reclaimed.
    pub reclaim_target_gb: f64,
    /// Consecutive low-storage checks required before acting (debounce).
    pub low_ticks_required: u32,
    /// Minimum time between two auto runs.
    pub cooldown_hours: u32,
    /// Skip artifacts modified within this many minutes (in-progress work).
    pub recent_mtime_guard_minutes: u32,
    /// Show a native notification when a pass completes.
    pub notify_on_complete: bool,
    /// Per-category switches. Unknown keys are dropped during sanitisation.
    pub allowed_categories: BTreeMap<String, bool>,
    /// Additive: `off` keeps the threshold-only trigger, `daily`/`weekly` add a
    /// wall-clock slot on top of the existing safety gates.
    #[serde(default)]
    pub schedule_mode: String,
    /// Local hour (0-23) at which a scheduled pass becomes due.
    #[serde(default = "default_schedule_hour")]
    pub schedule_hour: u8,
}

fn default_schedule_hour() -> u8 {
    3
}

impl Default for AutoCleanupConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            threshold_gb: 1.0,
            reclaim_target_gb: 5.0,
            low_ticks_required: 2,
            cooldown_hours: 12,
            recent_mtime_guard_minutes: 30,
            notify_on_complete: true,
            allowed_categories: default_auto_categories(),
            schedule_mode: "off".into(),
            schedule_hour: default_schedule_hour(),
        }
    }
}

impl AutoCleanupConfig {
    pub fn is_category_allowed(&self, category: &str) -> bool {
        self.allowed_categories.get(category).copied().unwrap_or(false)
    }

    pub fn threshold_bytes(&self) -> u64 {
        (self.threshold_gb * 1_000_000_000.0).max(0.0) as u64
    }

    pub fn reclaim_target_bytes(&self) -> u64 {
        (self.reclaim_target_gb * 1_000_000_000.0).max(0.0) as u64
    }
}

/// A user-defined action scoped to one project root. Stored in the additive
/// `custom_actions` settings section and executed through the same argv-only,
/// allowlisted command runner as adapter lifecycle actions — never via a shell.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomAction {
    pub id: String,
    pub label: String,
    /// Action only attaches to server rows whose project root is under this path.
    pub project_root: PathBuf,
    /// Executable base name; must satisfy the runtime allowlist.
    pub program: String,
    pub args: Vec<String>,
    #[serde(default)]
    pub needs_confirm: bool,
}

/// One line of the auto-cleanup audit manifest. Deletions are permanent but
/// always recorded, so the user can see exactly what was removed and when.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoDeletedEntry {
    pub path: PathBuf,
    pub label: String,
    pub category: String,
    pub size_bytes: u64,
}

/// The complete record of one auto (or manual "run now") cleanup pass.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoCleanupReport {
    pub id: String,
    pub started_at_unix: u64,
    pub finished_at_unix: u64,
    /// `threshold` or `manual`.
    pub triggered_by: String,
    pub dry_run: bool,
    pub threshold_gb: f64,
    pub free_before_bytes: u64,
    pub free_after_bytes: u64,
    pub estimated_bytes: u64,
    pub freed_bytes: u64,
    pub target_count: usize,
    pub failures: Vec<String>,
    pub deleted: Vec<AutoDeletedEntry>,
}

/// One entry of a manual cleanup manifest. Only `trash` actions can be undone;
/// every other action is recorded so the manifest is complete and auditable.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManualCleanupEntry {
    pub id: String,
    pub target_id: String,
    pub label: String,
    pub path: PathBuf,
    pub category: String,
    /// `trash`, `native`, `delete`, `worktree-remove` or `git-gc`.
    pub action_kind: String,
    pub restorable: bool,
}

impl ManualCleanupEntry {
    pub fn from_target(target: &CleanupTarget) -> Self {
        let (action_kind, path, restorable) = match &target.action {
            CleanupAction::Native { .. } => ("native", target.path.clone(), false),
            CleanupAction::Trash { path } => ("trash", path.clone(), true),
            CleanupAction::Delete { path } => ("delete", path.clone(), false),
            CleanupAction::WorktreeRemove { root } => ("worktree-remove", root.clone(), false),
            CleanupAction::GitGc { root } => ("git-gc", root.clone(), false),
        };
        Self {
            id: format!("{}:{}", target.id, action_kind),
            target_id: target.id.clone(),
            label: target.label.clone(),
            path,
            category: target.category.clone(),
            action_kind: action_kind.into(),
            restorable,
        }
    }
}

/// The bounded, local-only record of one manual cleanup run. Kept separate
/// from settings and from the auto-sweeper's audit history.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManualCleanupReport {
    pub id: String,
    pub started_at_unix: u64,
    pub finished_at_unix: u64,
    pub triggered_by: String,
    pub dry_run: bool,
    pub target_count: usize,
    pub freed_bytes: u64,
    pub failures: Vec<String>,
    pub entries: Vec<ManualCleanupEntry>,
}

/// A read-only, instantly rendered view of disk usage across projects. Built
/// from cached data only; it never walks the filesystem on the UI thread.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StorageSnapshot {
    pub captured_at_unix: u64,
    pub scan_at_unix: u64,
    pub disk_total_bytes: u64,
    pub disk_used_bytes: u64,
    pub disk_free_bytes: u64,
    pub reclaimable_bytes: u64,
    pub categories: Vec<StorageCategory>,
    pub projects: Vec<StorageProjectSummary>,
    pub worktrees: Vec<StorageProjectSummary>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StorageCategory {
    pub id: String,
    pub label: String,
    pub bytes: u64,
    pub count: usize,
    pub risk: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StorageProjectSummary {
    pub name: String,
    pub root: PathBuf,
    pub stack: String,
    /// Artifact bytes found by discovery, before any eligibility check.
    pub bytes: u64,
    /// Bytes from enabled targets for this project — what cleanup can act on.
    pub eligible_bytes: u64,
    pub idle_days: u64,
    pub worktree: bool,
    pub artifacts: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AutoCleanupStatus {
    pub enabled: bool,
    pub running: bool,
    pub low_ticks: u32,
    pub last_run_unix: u64,
    pub next_eligible_unix: u64,
    /// Next wall-clock slot a daily/weekly schedule can trigger; 0 when off.
    #[serde(default)]
    pub next_scheduled_unix: u64,
    pub last_report: Option<AutoCleanupReport>,
    pub blocked_reason: Option<String>,
    /// Both monitoring areas are off, so no fresh free-space reading exists.
    pub monitoring_off: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusions_match_either_separator() {
        let mut config = CleanupConfig::default();
        config.exclusions = vec!["node_modules/.cache".into()];
        assert!(config.is_excluded(Path::new("C:\\dev\\app\\node_modules\\.cache")));

        config.exclusions = vec!["node_modules\\.cache".into()];
        assert!(config.is_excluded(Path::new("/home/me/app/node_modules/.cache")));
    }

    #[test]
    fn empty_exclusions_are_ignored() {
        let mut config = CleanupConfig::default();
        config.exclusions = vec![String::new(), "   ".into()];
        assert!(!config.is_excluded(Path::new("/home/me/app")));
    }

    #[test]
    fn glob_exclusions_match_either_separator() {
        let mut config = CleanupConfig::default();
        config.exclusions = vec!["projects/**/keep*".into()];
        assert!(config.is_excluded(Path::new("/home/me/projects/agent/keep-notes")));
        assert!(config.is_excluded(Path::new(r"C:\dev\projects\agent\keep-notes")));
        assert!(!config.is_excluded(Path::new("/home/me/projects/agent/notes")));
    }

    #[test]
    fn glob_exclusions_support_single_star_and_question_marks() {
        let mut config = CleanupConfig::default();
        config.exclusions = vec!["/home/me/dev/cache?/*".into()];
        assert!(config.is_excluded(Path::new("/home/me/dev/cache1/tmp")));
        assert!(!config.is_excluded(Path::new("/home/me/dev/cache1/deep/tmp")));
    }

    #[test]
    fn substring_fallback_keeps_old_configs_working() {
        let mut config = CleanupConfig::default();
        config.exclusions = vec!["node_modules".into()];
        assert!(config.is_excluded(Path::new("/home/me/app/node_modules/.cache")));
        assert!(config.is_excluded(Path::new(r"C:\dev\app\node_modules\.cache")));
        assert!(!config.is_excluded(Path::new("/home/me/app/src")));
    }

    #[test]
    fn invalid_globs_do_not_match_anything() {
        let mut config = CleanupConfig::default();
        config.exclusions = vec!["[unclosed".into()];
        assert!(!config.is_excluded(Path::new("/home/me/app")));
    }
}
