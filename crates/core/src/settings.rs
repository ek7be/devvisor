//! Versioned, validated local settings.
//!
//! Everything Devvisor persists lives in a single JSON envelope. The explicit
//! `version` makes upgrades safe: older files are migrated forward, unknown
//! newer versions are rejected in favour of safe defaults rather than being
//! half-interpreted, and one malformed field cannot discard the rest of a file.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use serde::de::Deserializer;
use serde::{Deserialize, Serialize};

use crate::actions::ALLOWED_RUNTIMES;
use crate::types::{
    default_auto_categories, AutoCleanupConfig, CleanupConfig, CustomAction, AUTO_CLEANUP_CATEGORIES,
};

/// Bump when the on-disk shape changes; add a migration branch in `decode`.
pub const SETTINGS_VERSION: u32 = 1;

pub const MIN_SCAN_INTERVAL_MS: u64 = 500;
pub const MAX_SCAN_INTERVAL_MS: u64 = 60_000;
const DEFAULT_SCAN_INTERVAL_MS: u64 = 2_000;
pub const MIN_HEALTH_INTERVAL_MS: u64 = 1_000;
pub const MAX_HEALTH_INTERVAL_MS: u64 = 300_000;
const DEFAULT_HEALTH_INTERVAL_MS: u64 = 5_000;
const MAX_LIST_ENTRIES: usize = 100;
const MAX_EXCLUSION_LEN: usize = 512;
const MAX_EXCLUSIONS: usize = 100;

/// Fixed project-metadata palette. A colour is a name from this list, never a
/// free-form CSS value, so a hand-edited settings file cannot inject styling.
pub const PROJECT_COLORS: &[&str] = &["indigo", "teal", "amber", "rose", "violet", "slate"];
const MAX_PROJECT_META: usize = 200;
const MAX_PROJECT_LABEL_LEN: usize = 80;
const MAX_PROJECT_NOTE_LEN: usize = 2000;
const MAX_PROJECT_KEY_LEN: usize = 1024;

pub const MIN_WELLNESS_INTERVAL_MINUTES: u32 = 1;
pub const MAX_EYE_INTERVAL_MINUTES: u32 = 480;
pub const MAX_MOVE_INTERVAL_MINUTES: u32 = 720;
pub const MAX_MINUTE_OF_DAY: u16 = 23 * 60 + 59;
pub const MIN_EYE_BREAK_SECONDS: u32 = 1;
pub const MAX_EYE_BREAK_SECONDS: u32 = 300;
pub const MIN_MOVE_BREAK_MINUTES: u32 = 1;
pub const MAX_MOVE_BREAK_MINUTES: u32 = 120;
const DEFAULT_EYE_INTERVAL_MINUTES: u32 = 20;
const DEFAULT_MOVE_INTERVAL_MINUTES: u32 = 60;
const DEFAULT_EYE_BREAK_SECONDS: u32 = 20;
const DEFAULT_MOVE_BREAK_MINUTES: u32 = 5;
const DEFAULT_QUIET_START_MINUTE: u16 = 22 * 60;
const DEFAULT_QUIET_END_MINUTE: u16 = 7 * 60;

/// Persisted sort choice. Unknown values fall back to `Port` during decode so a
/// stale or hand-edited file never breaks the whole settings read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SortPreference {
    Port,
    Project,
    Cpu,
    Memory,
}

impl Default for SortPreference {
    fn default() -> Self {
        Self::Port
    }
}

impl SortPreference {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Port => "port",
            Self::Project => "project",
            Self::Cpu => "cpu",
            Self::Memory => "memory",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "project" => Self::Project,
            "cpu" => Self::Cpu,
            "memory" => Self::Memory,
            _ => Self::Port,
        }
    }
}

impl<'de> Deserialize<'de> for SortPreference {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Ok(Self::parse(&value))
    }
}

/// Visual preset for the webview. `Auto` follows the OS Devvisor was built for;
/// the other values let a user pick a different look on any platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UiPreset {
    Auto,
    Macos,
    Linux,
    Windows,
}

impl Default for UiPreset {
    fn default() -> Self {
        Self::Auto
    }
}

impl UiPreset {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Macos => "macos",
            Self::Linux => "linux",
            Self::Windows => "windows",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "macos" => Self::Macos,
            "linux" => Self::Linux,
            "windows" => Self::Windows,
            _ => Self::Auto,
        }
    }
}

impl<'de> Deserialize<'de> for UiPreset {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Ok(Self::parse(&value))
    }
}

/// Light/dark choice that applies on top of the active preset. `System`
/// follows the OS preference; the other values force one mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UiMode {
    System,
    Light,
    Dark,
}

impl Default for UiMode {
    fn default() -> Self {
        Self::System
    }
}

impl UiMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }
}

impl<'de> Deserialize<'de> for UiMode {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Ok(Self::parse(&value))
    }
}

/// Persisted appearance choice. Additive section: older settings files get
/// these defaults through `#[serde(default)]` without a version bump.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiSettings {
    #[serde(default)]
    pub preset: UiPreset,
    #[serde(default)]
    pub mode: UiMode,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            preset: UiPreset::default(),
            mode: UiMode::default(),
        }
    }
}

/// Settings that affect scanning and actions, as opposed to cleanup policy.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneralSettings {
    #[serde(default = "default_scan_interval_ms")]
    pub scan_interval_ms: u64,
    /// Privileged ports (< 1024) that may be treated as dev servers.
    #[serde(default)]
    pub port_whitelist: Vec<u16>,
    /// Executables Devvisor is willing to signal. Narrower or wider than the
    /// built-in list, but always validated before use.
    #[serde(default = "default_allowed_runtimes")]
    pub allowed_runtimes: Vec<String>,
    #[serde(default)]
    pub default_sort: SortPreference,
    /// Minimum age of a cached health result before it is probed again.
    #[serde(default = "default_health_interval_ms")]
    pub health_interval_ms: u64,
    /// One master switch for all background monitoring: dev-server discovery,
    /// health probes, project icons, tray state and Docker/Podman polling.
    #[serde(default = "default_feature_enabled")]
    pub monitoring_enabled: bool,
    /// Register with the OS to launch Devvisor at sign-in. Off by default.
    /// Additive field: older settings files get this without a version bump.
    #[serde(default)]
    pub launch_at_login: bool,
}

fn default_scan_interval_ms() -> u64 {
    DEFAULT_SCAN_INTERVAL_MS
}

/// Monitoring is on by default so an upgrade never silently empties the list.
/// Turning it off is an explicit choice, unlike the opt-in safety features.
fn default_feature_enabled() -> bool {
    true
}

fn default_health_interval_ms() -> u64 {
    DEFAULT_HEALTH_INTERVAL_MS
}

fn default_allowed_runtimes() -> Vec<String> {
    ALLOWED_RUNTIMES.iter().map(|name| (*name).to_string()).collect()
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            scan_interval_ms: DEFAULT_SCAN_INTERVAL_MS,
            port_whitelist: Vec::new(),
            allowed_runtimes: default_allowed_runtimes(),
            default_sort: SortPreference::default(),
            health_interval_ms: DEFAULT_HEALTH_INTERVAL_MS,
            monitoring_enabled: default_feature_enabled(),
            launch_at_login: false,
        }
    }
}

/// Optional break reminders delivered as native notifications: the 20-20-20
/// eye break and an hourly prompt to stand up and walk. Additive section —
/// older settings files get these defaults without a version bump.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WellnessSettings {
    #[serde(default = "default_wellness_enabled")]
    pub enabled: bool,
    #[serde(default = "default_reminder_enabled")]
    pub eye_break_enabled: bool,
    #[serde(default = "default_eye_interval_minutes")]
    pub eye_interval_minutes: u32,
    #[serde(default = "default_reminder_enabled")]
    pub move_enabled: bool,
    #[serde(default = "default_move_interval_minutes")]
    pub move_interval_minutes: u32,
    /// How long the eye rest lasts once its reminder fires. The menu bar shows
    /// a countdown for this long. Additive: older files keep the 20-second rest.
    #[serde(default = "default_eye_break_seconds")]
    pub eye_break_seconds: u32,
    /// How long the walk lasts once its reminder fires, in whole minutes.
    #[serde(default = "default_move_break_minutes")]
    pub move_break_minutes: u32,
    /// Opt-in chime played with each reminder notification. Additive field:
    /// older settings files keep their silent notifications.
    #[serde(default)]
    pub sound_enabled: bool,
    #[serde(default)]
    pub quiet_hours_enabled: bool,
    #[serde(default = "default_quiet_start_minute")]
    pub quiet_start_minute: u16,
    #[serde(default = "default_quiet_end_minute")]
    pub quiet_end_minute: u16,
}

fn default_wellness_enabled() -> bool {
    true
}

fn default_reminder_enabled() -> bool {
    true
}

fn default_eye_interval_minutes() -> u32 {
    DEFAULT_EYE_INTERVAL_MINUTES
}

fn default_move_interval_minutes() -> u32 {
    DEFAULT_MOVE_INTERVAL_MINUTES
}

fn default_eye_break_seconds() -> u32 {
    DEFAULT_EYE_BREAK_SECONDS
}

fn default_move_break_minutes() -> u32 {
    DEFAULT_MOVE_BREAK_MINUTES
}

fn default_quiet_start_minute() -> u16 {
    DEFAULT_QUIET_START_MINUTE
}

fn default_quiet_end_minute() -> u16 {
    DEFAULT_QUIET_END_MINUTE
}

impl Default for WellnessSettings {
    fn default() -> Self {
        Self {
            enabled: default_wellness_enabled(),
            eye_break_enabled: default_reminder_enabled(),
            eye_interval_minutes: default_eye_interval_minutes(),
            move_enabled: default_reminder_enabled(),
            move_interval_minutes: default_move_interval_minutes(),
            eye_break_seconds: default_eye_break_seconds(),
            move_break_minutes: default_move_break_minutes(),
            sound_enabled: false,
            quiet_hours_enabled: false,
            quiet_start_minute: default_quiet_start_minute(),
            quiet_end_minute: default_quiet_end_minute(),
        }
    }
}

/// macOS-only menu-bar icon hiding. The whole section is ignored by the other
/// platforms, but keeping it in the shared envelope means a settings file can
/// move between machines without being rejected. Additive: older files get
/// these defaults through `#[serde(default)]` without a version bump.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MenuBarSettings {
    /// Master switch. Off by default so the menu bar is never changed silently.
    #[serde(default)]
    pub enabled: bool,
    /// Bundle identifiers of apps whose icons should be hidden while on.
    /// When the switch is turned on with no selection, Devvisor seeds this with
    /// the apps running at that moment so the switch hides something real.
    #[serde(default)]
    pub hidden_bundles: Vec<String>,
}

impl Default for MenuBarSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            hidden_bundles: Vec::new(),
        }
    }
}

const MAX_CUSTOM_ACTIONS: usize = 50;
const MAX_CUSTOM_ARGS: usize = 16;
const MAX_CUSTOM_ARG_LEN: usize = 256;

/// Characters that would give a user-defined value shell meaning. Custom
/// actions are argv-only and never pass through a shell; rejecting these up
/// front keeps a hand-edited settings file from smuggling one in.
fn shell_unsafe(text: &str) -> bool {
    text.chars()
        .any(|ch| matches!(ch, ';' | '|' | '&' | '$' | '`' | '<' | '>' | '"' | '\'' | '\n' | '\r'))
}

/// Clamp user-authored decoration by characters (not bytes) so multi-byte
/// labels and notes cannot be cut in the middle of a code point.
fn truncate_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn home_dir() -> Option<PathBuf> {
    ["HOME", "USERPROFILE"]
        .into_iter()
        .filter_map(|key| std::env::var(key).ok())
        .find(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Lexical containment check: both sides are compared with `/` separators so
/// Windows and Unix spellings of the same root behave alike. Nothing is
/// resolved through the filesystem here — sanitization stays pure.
fn path_is_under(path: &Path, root: &Path) -> bool {
    crate::util::path_is_within(path, root)
}

/// Opt-in monitoring notifications and sustained metric thresholds. All fields
/// are additive; numeric thresholds are `Option` so "unset" means disabled and
/// an older settings file keeps its silent, threshold-free behaviour.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitoringSettings {
    /// Notify on a confirmed healthy ↔ unhealthy transition (never flapping).
    #[serde(default)]
    pub notify_on_health_change: bool,
    /// Sustained CPU use, in percent. `None` disables the CPU threshold.
    #[serde(default)]
    pub cpu_threshold_pct: Option<f32>,
    /// Sustained resident memory, in MB. `None` disables the memory threshold.
    #[serde(default)]
    pub mem_threshold_mb: Option<u64>,
    /// Seconds a breach must hold before it is recorded as an event.
    #[serde(default = "default_sustained_seconds")]
    pub sustained_seconds: u64,
}

fn default_sustained_seconds() -> u64 {
    60
}

impl Default for MonitoringSettings {
    fn default() -> Self {
        Self {
            notify_on_health_change: false,
            cpu_threshold_pct: None,
            mem_threshold_mb: None,
            sustained_seconds: default_sustained_seconds(),
        }
    }
}

/// Additive integration switches. Kept separate from `monitoring` so an engine
/// capability flag does not read like a user notification preference.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntegrationsSettings {
    /// Try Podman's native libpod API for pods. Off by default; falls back to
    /// the Docker-compatible path when the probe fails.
    #[serde(default)]
    pub podman_native: bool,
}

impl Default for IntegrationsSettings {
    fn default() -> Self {
        Self { podman_native: false }
    }
}

/// UX state that is persisted but never controls safety. Both fields are
/// additive: an older file sees the first-run overlay once, then writes the
/// flag back on dismissal.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UxSettings {
    #[serde(default)]
    pub onboarding_seen: bool,
    #[serde(default = "default_pinned_first")]
    pub pinned_first: bool,
}

fn default_pinned_first() -> bool {
    true
}

impl Default for UxSettings {
    fn default() -> Self {
        Self {
            onboarding_seen: false,
            pinned_first: default_pinned_first(),
        }
    }
}

/// UI-only metadata for one project root. It never becomes an action and never
/// influences scanning, cleanup or the executor — it only decorates rows and
/// makes search match a user's own words.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectMeta {
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub note: String,
}

impl Default for ProjectMeta {
    fn default() -> Self {
        Self {
            pinned: false,
            label: String::new(),
            color: String::new(),
            note: String::new(),
        }
    }
}

/// Normalise a project root to the same `/`-separated spelling cleanup
/// exclusions use, so Windows and Unix spellings of one folder share a key.
/// Returns `None` for empty or implausibly long keys.
pub fn normalize_project_key(raw: &str) -> Option<String> {
    let trimmed = raw.trim().replace('\\', "/");
    let trimmed = trimmed.trim_end_matches('/').trim();
    if trimmed.is_empty() || trimmed.len() > MAX_PROJECT_KEY_LEN {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// The single persisted file. `version` is written first and read explicitly
/// so a future schema can be recognised before any field is interpreted.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub version: u32,
    #[serde(default)]
    pub general: GeneralSettings,
    #[serde(default)]
    pub cleanup: CleanupConfig,
    /// Low-storage auto sweeper policy. Additive: older settings files get the
    /// defaults through `#[serde(default)]` without a version bump.
    #[serde(default)]
    pub auto_cleanup: AutoCleanupConfig,
    /// Appearance preset and light/dark choice. Also additive.
    #[serde(default)]
    pub ui: UiSettings,
    /// Break reminders. Also additive.
    #[serde(default)]
    pub wellness: WellnessSettings,
    /// macOS menu-bar icon hiding. Also additive and macOS-only in effect.
    #[serde(default)]
    pub menu_bar: MenuBarSettings,
    /// Health alerts and sustained metric thresholds. Additive and opt-in.
    #[serde(default)]
    pub monitoring: MonitoringSettings,
    /// Native integration capabilities (currently Podman pods). Additive.
    #[serde(default)]
    pub integrations: IntegrationsSettings,
    /// User-defined, allowlisted actions scoped to a project root. Additive.
    #[serde(default)]
    pub custom_actions: Vec<CustomAction>,
    /// UX flags (first-run onboarding, pinned rows). Additive.
    #[serde(default)]
    pub ux: UxSettings,
    /// UI-only labels/pins keyed by normalised project root. Additive.
    #[serde(default)]
    pub projects: BTreeMap<String, ProjectMeta>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            general: GeneralSettings::default(),
            cleanup: CleanupConfig::default(),
            auto_cleanup: AutoCleanupConfig::default(),
            ui: UiSettings::default(),
            wellness: WellnessSettings::default(),
            menu_bar: MenuBarSettings::default(),
            monitoring: MonitoringSettings::default(),
            integrations: IntegrationsSettings::default(),
            custom_actions: Vec::new(),
            ux: UxSettings::default(),
            projects: BTreeMap::new(),
        }
    }
}

impl Settings {
    /// Decode a file, migrating legacy contents and sanitizing every field.
    /// Any unreadable or unknown-version input yields safe defaults.
    pub fn decode(text: &str) -> Self {
        let mut settings = Self::decode_inner(text);
        // The two area switches existed briefly before the single master was
        // introduced. Honour whatever the user chose with them.
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(text) {
            let general = value.get("general").unwrap_or(&value);
            let legacy = [
                general.get("dev_monitoring_enabled").and_then(|v| v.as_bool()),
                general.get("container_monitoring_enabled").and_then(|v| v.as_bool()),
            ]
            .into_iter()
            .flatten()
            .all(|enabled| enabled);
            if general.get("dev_monitoring_enabled").is_some()
                || general.get("container_monitoring_enabled").is_some()
            {
                settings.general.monitoring_enabled =
                    general.get("monitoring_enabled").and_then(|v| v.as_bool()).unwrap_or(legacy);
            }
        }
        // "Hide icons on launch" used to be a separate opt-in. The switch is
        // now the persisted state, so a saved launch-collapse still means the
        // user wants icons hidden — including on the next launch.
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(text) {
            if value
                .get("menu_bar")
                .and_then(|menu_bar| menu_bar.get("start_collapsed"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
            {
                settings.menu_bar.enabled = true;
            }
        }
        settings
    }

    /// Field-level recovery for the additive metadata map. Unknown keys and
    /// malformed entries are dropped here; final clamping happens in sanitize.
    fn decode_projects(value: &serde_json::Value) -> BTreeMap<String, ProjectMeta> {
        let Some(map) = value.as_object() else {
            return BTreeMap::new();
        };
        let mut projects = BTreeMap::new();
        for (key, entry) in map {
            let Some(normalized) = normalize_project_key(key) else {
                continue;
            };
            if let Ok(meta) = serde_json::from_value::<ProjectMeta>(entry.clone()) {
                projects.insert(normalized, meta);
            }
        }
        projects
    }

    fn decode_inner(text: &str) -> Self {
        let value: serde_json::Value = match serde_json::from_str(text) {
            Ok(value) => value,
            Err(_) => return Self::default(),
        };
        let version = value.get("version").and_then(serde_json::Value::as_u64).unwrap_or(0);
        if version > SETTINGS_VERSION as u64 {
            // Written by a newer Devvisor: do not guess at its meaning.
            return Self::default();
        }

        if version == SETTINGS_VERSION as u64 {
            if let Ok(mut current) = serde_json::from_value::<Self>(value.clone()) {
                current.sanitize();
                return current;
            }
            // Field-level recovery: one bad value must not lose the other
            // section (e.g. a hand-edited sort must not reset cleanup roots).
            let mut recovered = Self::default();
            if let Some(general) = value.get("general") {
                if let Ok(general) = serde_json::from_value::<GeneralSettings>(general.clone()) {
                    recovered.general = general;
                }
            }
            if let Some(cleanup) = value.get("cleanup") {
                if let Ok(cleanup) = serde_json::from_value::<CleanupConfig>(cleanup.clone()) {
                    recovered.cleanup = cleanup;
                }
            }
            if let Some(auto_cleanup) = value.get("auto_cleanup") {
                if let Ok(auto_cleanup) = serde_json::from_value::<AutoCleanupConfig>(auto_cleanup.clone()) {
                    recovered.auto_cleanup = auto_cleanup;
                }
            }
            if let Some(ui) = value.get("ui") {
                if let Ok(ui) = serde_json::from_value::<UiSettings>(ui.clone()) {
                    recovered.ui = ui;
                }
            }
            if let Some(wellness) = value.get("wellness") {
                if let Ok(wellness) = serde_json::from_value::<WellnessSettings>(wellness.clone()) {
                    recovered.wellness = wellness;
                }
            }
            if let Some(menu_bar) = value.get("menu_bar") {
                if let Ok(menu_bar) = serde_json::from_value::<MenuBarSettings>(menu_bar.clone()) {
                    recovered.menu_bar = menu_bar;
                }
            }
            if let Some(monitoring) = value.get("monitoring") {
                if let Ok(monitoring) = serde_json::from_value::<MonitoringSettings>(monitoring.clone()) {
                    recovered.monitoring = monitoring;
                }
            }
            if let Some(integrations) = value.get("integrations") {
                if let Ok(integrations) = serde_json::from_value::<IntegrationsSettings>(integrations.clone()) {
                    recovered.integrations = integrations;
                }
            }
            if let Some(custom_actions) = value.get("custom_actions") {
                if let Ok(custom_actions) = serde_json::from_value::<Vec<CustomAction>>(custom_actions.clone()) {
                    recovered.custom_actions = custom_actions;
                }
            }
            if let Some(ux) = value.get("ux") {
                if let Ok(ux) = serde_json::from_value::<UxSettings>(ux.clone()) {
                    recovered.ux = ux;
                }
            }
            if let Some(projects) = value.get("projects") {
                recovered.projects = Self::decode_projects(projects);
            }
            recovered.sanitize();
            return recovered;
        }

        // Version 0: either the old `cleanup.json`, or an unversioned flat
        // general-settings object. Both are folded into the new envelope.
        let mut migrated = Self::default();
        if let Ok(cleanup) = serde_json::from_value::<CleanupConfig>(value.clone()) {
            migrated.cleanup = cleanup;
        }
        if let Some(auto_cleanup) = value.get("auto_cleanup") {
            if let Ok(auto_cleanup) = serde_json::from_value::<AutoCleanupConfig>(auto_cleanup.clone()) {
                migrated.auto_cleanup = auto_cleanup;
            }
        }
        if let Some(ui) = value.get("ui") {
            if let Ok(ui) = serde_json::from_value::<UiSettings>(ui.clone()) {
                migrated.ui = ui;
            }
        }
        if let Some(wellness) = value.get("wellness") {
            if let Ok(wellness) = serde_json::from_value::<WellnessSettings>(wellness.clone()) {
                migrated.wellness = wellness;
            }
        }
        if let Some(menu_bar) = value.get("menu_bar") {
            if let Ok(menu_bar) = serde_json::from_value::<MenuBarSettings>(menu_bar.clone()) {
                migrated.menu_bar = menu_bar;
            }
        }
        if let Some(monitoring) = value.get("monitoring") {
            if let Ok(monitoring) = serde_json::from_value::<MonitoringSettings>(monitoring.clone()) {
                migrated.monitoring = monitoring;
            }
        }
        if let Some(integrations) = value.get("integrations") {
            if let Ok(integrations) = serde_json::from_value::<IntegrationsSettings>(integrations.clone()) {
                migrated.integrations = integrations;
            }
        }
        if let Some(custom_actions) = value.get("custom_actions") {
            if let Ok(custom_actions) = serde_json::from_value::<Vec<CustomAction>>(custom_actions.clone()) {
                migrated.custom_actions = custom_actions;
            }
        }
        if let Some(ux) = value.get("ux") {
            if let Ok(ux) = serde_json::from_value::<UxSettings>(ux.clone()) {
                migrated.ux = ux;
            }
        }
        if let Some(projects) = value.get("projects") {
            migrated.projects = Self::decode_projects(projects);
        }
        if let Some(general) = value.get("general") {
            if let Ok(general) = serde_json::from_value::<GeneralSettings>(general.clone()) {
                migrated.general = general;
            }
        } else if [
            "scan_interval_ms",
            "port_whitelist",
            "allowed_runtimes",
            "default_sort",
            "health_enabled",
            "health_interval_ms",
            "monitoring_enabled",
            "dev_monitoring_enabled",
            "container_monitoring_enabled",
            "auto_cleanup",
            "ui",
            "wellness",
            "menu_bar",
            "monitoring",
            "integrations",
            "custom_actions",
            "ux",
            "projects",
        ]
        .iter()
        .any(|key| value.get(*key).is_some())
        {
            if let Ok(general) = serde_json::from_value::<GeneralSettings>(value.clone()) {
                migrated.general = general;
            }
        }
        migrated.version = SETTINGS_VERSION;
        migrated.sanitize();
        migrated
    }

    /// Encode with the current schema version, regardless of how it was loaded.
    pub fn encode(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Clamp numeric bounds, de-duplicate lists and drop unsafe entries.
    /// Called after decoding and before every save, so the UI cannot persist
    /// values that would make the scanner or executor behave unexpectedly.
    pub fn sanitize(&mut self) {
        self.version = SETTINGS_VERSION;

        // Exclusions are data, never code: trim, drop empty/overly long entries
        // and de-duplicate so a hand-edited file cannot flood every scan.
        let cleanup = &mut self.cleanup;
        let mut exclusions: Vec<String> = Vec::new();
        for entry in cleanup.exclusions.drain(..) {
            let trimmed = entry.trim();
            if trimmed.is_empty() || trimmed.len() > MAX_EXCLUSION_LEN {
                continue;
            }
            if exclusions.iter().any(|existing| existing == trimmed) {
                continue;
            }
            exclusions.push(trimmed.to_string());
        }
        exclusions.truncate(MAX_EXCLUSIONS);
        cleanup.exclusions = exclusions;

        let general = &mut self.general;
        general.scan_interval_ms =
            general.scan_interval_ms.clamp(MIN_SCAN_INTERVAL_MS, MAX_SCAN_INTERVAL_MS);

        general.port_whitelist.retain(|port| *port > 0);
        general.port_whitelist.sort_unstable();
        general.port_whitelist.dedup();
        general.port_whitelist.truncate(MAX_LIST_ENTRIES);

        let mut runtimes: Vec<String> = Vec::new();
        for name in general.allowed_runtimes.drain(..) {
            let lowered = name.trim().to_ascii_lowercase();
            // Executable base names only: paths and whitespace would never
            // match ProcessInfo::executable() and only add noise. `.exe` is
            // stripped below so Windows spellings work too.
            if lowered.is_empty()
                || lowered.chars().any(|c| c.is_whitespace() || c == '/' || c == '\\')
            {
                continue;
            }
            let normalized = crate::actions::normalize_executable(&lowered).to_string();
            if normalized.is_empty() || normalized.len() > 64 {
                continue;
            }
            if runtimes.iter().any(|entry| entry.eq_ignore_ascii_case(&normalized)) {
                continue;
            }
            runtimes.push(normalized);
        }
        // An empty allowlist is a broken config, not an intent to disable
        // every action. Safe defaults win.
        if runtimes.is_empty() {
            runtimes = default_allowed_runtimes();
        }
        runtimes.truncate(MAX_LIST_ENTRIES);
        general.allowed_runtimes = runtimes;

        general.default_sort = SortPreference::parse(general.default_sort.as_str());
        general.health_interval_ms =
            general.health_interval_ms.clamp(MIN_HEALTH_INTERVAL_MS, MAX_HEALTH_INTERVAL_MS);

        // Unknown theme values fall back to "follow the OS" / "follow the
        // system" rather than leaving the webview with an unstyled preset.
        self.ui.preset = UiPreset::parse(self.ui.preset.as_str());
        self.ui.mode = UiMode::parse(self.ui.mode.as_str());

        // Auto-cleanup bounds and category allowlist. Only the four reviewed
        // categories can ever be enabled here, so a hand-edited file cannot
        // turn on worktree removal in unattended mode.
        let auto = &mut self.auto_cleanup;
        auto.threshold_gb = auto.threshold_gb.clamp(0.25, 100.0);
        if !auto.threshold_gb.is_finite() {
            auto.threshold_gb = 1.0;
        }
        auto.reclaim_target_gb = auto.reclaim_target_gb.clamp(0.1, 500.0);
        if !auto.reclaim_target_gb.is_finite() {
            auto.reclaim_target_gb = 5.0;
        }
        auto.low_ticks_required = auto.low_ticks_required.clamp(1, 60);
        auto.cooldown_hours = auto.cooldown_hours.clamp(1, 720);
        auto.recent_mtime_guard_minutes = auto.recent_mtime_guard_minutes.clamp(0, 1440);
        auto.allowed_categories
            .retain(|key, _| AUTO_CLEANUP_CATEGORIES.contains(&key.as_str()));
        for id in AUTO_CLEANUP_CATEGORIES {
            auto.allowed_categories
                .entry((*id).to_string())
                .or_insert(true);
        }
        if auto.allowed_categories.is_empty() {
            auto.allowed_categories = default_auto_categories();
        }
        // Schedule is additive and opt-in. A hand-edited mode falls back to
        // `off`, so an unknown value can never make the sweeper run unattended.
        auto.schedule_mode = match auto.schedule_mode.trim().to_ascii_lowercase().as_str() {
            "daily" => "daily".to_string(),
            "weekly" => "weekly".to_string(),
            _ => "off".to_string(),
        };
        auto.schedule_hour = auto.schedule_hour.min(23);

        // Reminder cadence: keep intervals sane and minute-of-day values in
        // range. Equal quiet-hours bounds mean "no window" rather than a
        // 24-hour silence, so disable that toggle instead.
        let wellness = &mut self.wellness;
        wellness.eye_interval_minutes =
            wellness.eye_interval_minutes.clamp(MIN_WELLNESS_INTERVAL_MINUTES, MAX_EYE_INTERVAL_MINUTES);
        wellness.move_interval_minutes =
            wellness.move_interval_minutes.clamp(MIN_WELLNESS_INTERVAL_MINUTES, MAX_MOVE_INTERVAL_MINUTES);
        wellness.eye_break_seconds =
            wellness.eye_break_seconds.clamp(MIN_EYE_BREAK_SECONDS, MAX_EYE_BREAK_SECONDS);
        wellness.move_break_minutes =
            wellness.move_break_minutes.clamp(MIN_MOVE_BREAK_MINUTES, MAX_MOVE_BREAK_MINUTES);
        wellness.quiet_start_minute = wellness.quiet_start_minute.min(MAX_MINUTE_OF_DAY);
        wellness.quiet_end_minute = wellness.quiet_end_minute.min(MAX_MINUTE_OF_DAY);
        if wellness.quiet_start_minute == wellness.quiet_end_minute {
            wellness.quiet_hours_enabled = false;
        }

        // Bundle ids are names, not paths: keep only plausible reverse-DNS
        // identifiers, de-duplicate them case-insensitively and bound the list
        // so a hand-edited file cannot build an enormous allow-list.
        let menu_bar = &mut self.menu_bar;
        let mut bundles: Vec<String> = Vec::new();
        for id in menu_bar.hidden_bundles.drain(..) {
            let id = id.trim();
            if id.is_empty()
                || id.len() > 256
                || id.chars().any(|c| c.is_whitespace() || c == '/' || c == '\\')
            {
                continue;
            }
            if bundles.iter().any(|entry| entry.eq_ignore_ascii_case(id)) {
                continue;
            }
            bundles.push(id.to_string());
        }
        bundles.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
        bundles.truncate(MAX_LIST_ENTRIES);
        menu_bar.hidden_bundles = bundles;

        // Monitoring thresholds: a non-finite or out-of-range value is not a
        // clamped alert, it is a broken config — treat it as disabled.
        let monitoring = &mut self.monitoring;
        monitoring.sustained_seconds = monitoring.sustained_seconds.clamp(5, 3600);
        monitoring.cpu_threshold_pct = match monitoring.cpu_threshold_pct {
            Some(value) if value.is_finite() && (1.0..=100.0).contains(&value) => Some(value),
            _ => None,
        };
        monitoring.mem_threshold_mb = match monitoring.mem_threshold_mb {
            Some(value) if (1..=1_000_000).contains(&value) => Some(value),
            _ => None,
        };

        // Custom actions are data, never code. Keep only entries whose program
        // is an allowlisted runtime, whose argv carries no shell metacharacters
        // and whose working directory is inside a configured root or home.
        let home = home_dir();
        let roots = self.cleanup.roots.clone();
        let mut seen_ids: HashSet<String> = HashSet::new();
        let mut actions: Vec<CustomAction> = Vec::new();
        for action in self.custom_actions.drain(..) {
            let id = action.id.trim();
            if id.is_empty()
                || id.len() > 64
                || shell_unsafe(id)
                || id.chars().any(|ch| ch.is_whitespace() || ch == '/' || ch == '\\')
                || !seen_ids.insert(id.to_ascii_lowercase())
            {
                continue;
            }
            let label = action.label.trim();
            if label.is_empty() || label.len() > 64 || shell_unsafe(label) {
                continue;
            }
            let program = crate::actions::normalize_executable(action.program.trim()).to_string();
            if program.is_empty() || program.len() > 64 || shell_unsafe(&program) {
                continue;
            }
            let allowed = crate::actions::is_allowed_runtime(&program)
                || self.general.allowed_runtimes.iter().any(|name| name.eq_ignore_ascii_case(&program));
            if !allowed {
                continue;
            }
            if action.args.len() > MAX_CUSTOM_ARGS
                || action.args.iter().any(|arg| {
                    arg.len() > MAX_CUSTOM_ARG_LEN || arg.chars().any(char::is_control) || shell_unsafe(arg)
                })
            {
                continue;
            }
            let root = action.project_root;
            if root.as_os_str().is_empty()
                || shell_unsafe(&root.to_string_lossy())
                || !home.as_deref().map(|home| path_is_under(&root, home)).unwrap_or(false)
                    && !roots.iter().any(|allowed| path_is_under(&root, allowed))
            {
                continue;
            }
            actions.push(CustomAction {
                id: id.to_string(),
                label: label.to_string(),
                project_root: root,
                program,
                args: action.args,
                needs_confirm: action.needs_confirm,
            });
            if actions.len() == MAX_CUSTOM_ACTIONS {
                break;
            }
        }
        self.custom_actions = actions;

        // Project metadata is decorative only. Re-key to the shared `/`
        // spelling, clamp both text fields, accept only palette colours and
        // bound the map so a hand-edited file cannot flood every scan/render.
        let mut projects: BTreeMap<String, ProjectMeta> = BTreeMap::new();
        for (key, meta) in std::mem::take(&mut self.projects) {
            let Some(key) = normalize_project_key(&key) else {
                continue;
            };
            let label = truncate_chars(meta.label.trim(), MAX_PROJECT_LABEL_LEN);
            let note = truncate_chars(meta.note.trim(), MAX_PROJECT_NOTE_LEN);
            let color = meta.color.trim().to_ascii_lowercase();
            let color = if PROJECT_COLORS.contains(&color.as_str()) {
                color
            } else {
                String::new()
            };
            if !meta.pinned && label.is_empty() && note.is_empty() && color.is_empty() {
                continue;
            }
            projects.insert(
                key,
                ProjectMeta {
                    pinned: meta.pinned,
                    label,
                    color,
                    note,
                },
            );
            if projects.len() == MAX_PROJECT_META {
                break;
            }
        }
        self.projects = projects;
    }

    pub fn sanitized(mut self) -> Self {
        self.sanitize();
        self
    }

    /// Whether a process executable is allowed under the configured list.
    pub fn is_runtime_allowed(&self, name: &str) -> bool {
        let normalized = crate::actions::normalize_executable(name);
        self.general
            .allowed_runtimes
            .iter()
            .any(|runtime| runtime.eq_ignore_ascii_case(normalized))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn defaults_are_current_version() {
        let settings = Settings::default();
        assert_eq!(settings.version, SETTINGS_VERSION);
        assert_eq!(settings.general.scan_interval_ms, 2_000);
        assert!(settings.general.port_whitelist.is_empty());
        assert_eq!(settings.general.default_sort, SortPreference::Port);
        assert_eq!(settings.general.health_interval_ms, 5_000);
        assert!(settings.general.monitoring_enabled);
        assert!(!settings.general.launch_at_login);
        assert!(!settings.wellness.sound_enabled);
        assert_eq!(settings.ui.preset, UiPreset::Auto);
        assert_eq!(settings.ui.mode, UiMode::System);
        assert!(settings.is_runtime_allowed("node"));
    }

    #[test]
    fn monitoring_defaults_on_and_round_trips() {
        // Old files have no field at all; monitoring must keep working.
        let legacy = r#"{"version":1,"general":{"default_sort":"memory"}}"#;
        assert!(Settings::decode(legacy).general.monitoring_enabled);

        let mut settings = Settings::default();
        settings.general.monitoring_enabled = false;
        assert!(!Settings::decode(&settings.encode()).general.monitoring_enabled);
    }

    #[test]
    fn legacy_area_switches_fold_into_the_single_master() {
        // A user who turned one area off before the merge keeps that choice.
        let legacy = r#"{"version":1,"general":{"dev_monitoring_enabled":true,"container_monitoring_enabled":false}}"#;
        assert!(!Settings::decode(legacy).general.monitoring_enabled);
        let legacy = r#"{"version":1,"general":{"dev_monitoring_enabled":true,"container_monitoring_enabled":true}}"#;
        assert!(Settings::decode(legacy).general.monitoring_enabled);
    }

    #[test]
    fn launch_at_login_is_opt_in_and_round_trips() {
        // Old files have no field at all; they must stay off after upgrade.
        let legacy = r#"{"version":1,"general":{"default_sort":"memory"}}"#;
        assert!(!Settings::decode(legacy).general.launch_at_login);

        let mut settings = Settings::default();
        settings.general.launch_at_login = true;
        let decoded = Settings::decode(&settings.encode());
        assert!(decoded.general.launch_at_login);
    }

    #[test]
    fn theme_settings_round_trip() {
        let mut settings = Settings::default();
        settings.ui.preset = UiPreset::Linux;
        settings.ui.mode = UiMode::Dark;

        let decoded = Settings::decode(&settings.encode());
        assert_eq!(decoded.ui.preset, UiPreset::Linux);
        assert_eq!(decoded.ui.mode, UiMode::Dark);
    }

    #[test]
    fn wellness_sound_is_opt_in_and_round_trips() {
        // Old files have no field at all; they must stay silent after upgrade.
        let legacy = r#"{"version":1,"wellness":{"eye_interval_minutes":20}}"#;
        assert!(!Settings::decode(legacy).wellness.sound_enabled);

        let mut settings = Settings::default();
        settings.wellness.sound_enabled = true;
        let decoded = Settings::decode(&settings.encode());
        assert!(decoded.wellness.sound_enabled);
    }

    #[test]
    fn invalid_theme_values_fall_back_to_auto_and_system() {
        let text = r#"{"version":1,"ui":{"preset":"beos","mode":"sepia"}}"#;
        let decoded = Settings::decode(text);
        assert_eq!(decoded.ui.preset, UiPreset::Auto);
        assert_eq!(decoded.ui.mode, UiMode::System);
    }

    #[test]
    fn settings_without_a_ui_section_get_theme_defaults() {
        let legacy = r#"{"version":1,"general":{"default_sort":"memory"}}"#;
        let decoded = Settings::decode(legacy);
        assert_eq!(decoded.general.default_sort, SortPreference::Memory);
        assert_eq!(decoded.ui.preset, UiPreset::Auto);
        assert_eq!(decoded.ui.mode, UiMode::System);
    }

    #[test]
    fn empty_or_garbage_file_yields_defaults() {
        assert_eq!(Settings::decode("").version, SETTINGS_VERSION);
        assert_eq!(Settings::decode("not json").version, SETTINGS_VERSION);
        assert_eq!(Settings::decode("[]").version, SETTINGS_VERSION);
    }

    #[test]
    fn current_version_round_trips() {
        let mut settings = Settings::default();
        settings.general.scan_interval_ms = 5_000;
        settings.general.port_whitelist = vec![80, 443];
        settings.general.allowed_runtimes = vec!["node".into(), "my-tool".into()];
        settings.general.default_sort = SortPreference::Memory;
        settings.general.health_interval_ms = 12_000;
        settings.cleanup.dry_run = false;

        let decoded = Settings::decode(&settings.encode());
        assert_eq!(decoded.version, SETTINGS_VERSION);
        assert_eq!(decoded.general.scan_interval_ms, 5_000);
        assert_eq!(decoded.general.port_whitelist, vec![80, 443]);
        assert_eq!(decoded.general.default_sort, SortPreference::Memory);
        assert_eq!(decoded.general.health_interval_ms, 12_000);
        assert!(decoded.is_runtime_allowed("my-tool"));
        assert!(!decoded.cleanup.dry_run);
    }

    #[test]
    fn migrates_legacy_cleanup_file() {
        let legacy = r#"{"roots":["/work"],"idle_days":9,"dry_run":false}"#;
        let migrated = Settings::decode(legacy);
        assert_eq!(migrated.version, SETTINGS_VERSION);
        assert_eq!(migrated.cleanup.roots, vec![PathBuf::from("/work")]);
        assert_eq!(migrated.cleanup.idle_days, 9);
        assert!(!migrated.cleanup.dry_run);
        assert_eq!(migrated.general.scan_interval_ms, 2_000);
    }

    #[test]
    fn migrates_unversioned_flat_general_settings() {
        let legacy = r#"{"scan_interval_ms":3000,"default_sort":"cpu","port_whitelist":[8080]}"#;
        let migrated = Settings::decode(legacy);
        assert_eq!(migrated.version, SETTINGS_VERSION);
        assert_eq!(migrated.general.scan_interval_ms, 3_000);
        assert_eq!(migrated.general.default_sort, SortPreference::Cpu);
        assert_eq!(migrated.general.port_whitelist, vec![8080]);
    }

    #[test]
    fn rejects_unknown_future_version() {
        let future = r#"{"version":99,"general":{"scan_interval_ms":1000},"cleanup":{"dry_run":false}}"#;
        let decoded = Settings::decode(future);
        assert_eq!(decoded.version, SETTINGS_VERSION);
        assert_eq!(decoded.general.scan_interval_ms, 2_000);
        assert!(decoded.cleanup.dry_run);
    }

    #[test]
    fn sanitizes_bounds_lists_and_sort() {
        let mut settings = Settings::default();
        settings.version = SETTINGS_VERSION + 5; // rewritten by sanitize
        settings.general.scan_interval_ms = 1;
        settings.general.port_whitelist = vec![80, 80, 0, 443];
        settings.general.allowed_runtimes =
            vec![" NODE ".into(), "node".into(), "Vite.EXE".into(), "/bin/sh".into(), "".into()];
        settings.general.default_sort = SortPreference::parse("bogus");
        settings.general.health_interval_ms = 0;

        settings.sanitize();
        assert_eq!(settings.version, SETTINGS_VERSION);
        assert_eq!(settings.general.scan_interval_ms, MIN_SCAN_INTERVAL_MS);
        assert_eq!(settings.general.health_interval_ms, MIN_HEALTH_INTERVAL_MS);
        assert_eq!(settings.general.port_whitelist, vec![80, 443]);
        assert_eq!(
            settings.general.allowed_runtimes,
            vec!["node".to_string(), "vite".to_string()]
        );
        assert_eq!(settings.general.default_sort, SortPreference::Port);
    }

    #[test]
    fn clamps_interval_upper_bound() {
        let mut settings = Settings::default();
        settings.general.scan_interval_ms = u64::MAX;
        settings.sanitize();
        assert_eq!(settings.general.scan_interval_ms, MAX_SCAN_INTERVAL_MS);
    }

    #[test]
    fn one_bad_field_does_not_lose_other_sections() {
        let text = r#"{"version":1,"general":{"scan_interval_ms":"oops"},"cleanup":{"idle_days":3}}"#;
        let decoded = Settings::decode(text);
        assert_eq!(decoded.cleanup.idle_days, 3);
        assert_eq!(decoded.general.scan_interval_ms, 2_000);
    }

    #[test]
    fn auto_cleanup_defaults_are_safe() {
        let auto = Settings::default().auto_cleanup;
        assert!(!auto.enabled);
        assert_eq!(auto.threshold_gb, 1.0);
        assert_eq!(auto.low_ticks_required, 2);
        assert_eq!(auto.cooldown_hours, 12);
        assert!(auto.notify_on_complete);
        assert!(auto.is_category_allowed("artifact"));
        assert!(auto.is_category_allowed("cache"));
        assert!(!auto.is_category_allowed("worktree"));
        assert!(!auto.is_category_allowed("git-gc"));
    }

    #[test]
    fn auto_cleanup_round_trips() {
        let mut settings = Settings::default();
        settings.auto_cleanup.enabled = true;
        settings.auto_cleanup.threshold_gb = 2.5;
        settings.auto_cleanup.cooldown_hours = 24;
        settings.auto_cleanup.notify_on_complete = false;
        settings.auto_cleanup.allowed_categories.insert("python".into(), false);

        let decoded = Settings::decode(&settings.encode());
        assert!(decoded.auto_cleanup.enabled);
        assert_eq!(decoded.auto_cleanup.threshold_gb, 2.5);
        assert_eq!(decoded.auto_cleanup.cooldown_hours, 24);
        assert!(!decoded.auto_cleanup.notify_on_complete);
        assert!(!decoded.auto_cleanup.is_category_allowed("python"));
    }

    #[test]
    fn sanitize_clamps_auto_cleanup_and_drops_unknown_categories() {
        let mut settings = Settings::default();
        let auto = &mut settings.auto_cleanup;
        auto.threshold_gb = 0.0;
        auto.reclaim_target_gb = f64::MAX;
        auto.low_ticks_required = 0;
        auto.cooldown_hours = 100_000;
        auto.recent_mtime_guard_minutes = u32::MAX;
        auto.allowed_categories.clear();
        auto.allowed_categories.insert("worktree".into(), true);
        auto.allowed_categories.insert("git-gc".into(), true);

        settings.sanitize();
        let auto = &settings.auto_cleanup;
        assert_eq!(auto.threshold_gb, 0.25);
        assert!(auto.reclaim_target_gb.is_finite());
        assert_eq!(auto.low_ticks_required, 1);
        assert_eq!(auto.cooldown_hours, 720);
        assert_eq!(auto.recent_mtime_guard_minutes, 1440);
        assert!(!auto.allowed_categories.contains_key("worktree"));
        assert!(!auto.allowed_categories.contains_key("git-gc"));
        assert_eq!(auto.allowed_categories.len(), AUTO_CLEANUP_CATEGORIES.len());
    }

    #[test]
    fn schedule_defaults_to_off_and_sanitizes_mode_and_hour() {
        let decoded = Settings::decode(r#"{"version":1}"#);
        assert_eq!(decoded.auto_cleanup.schedule_mode, "off");
        assert_eq!(decoded.auto_cleanup.schedule_hour, 3);

        let mut settings = Settings::default();
        settings.auto_cleanup.schedule_mode = "cron: 0 3 * * *".into();
        settings.auto_cleanup.schedule_hour = 99;
        settings.cleanup.exclusions = vec![
            "  ".into(),
            "x".repeat(600),
            "keep".into(),
            "keep".into(),
        ];
        settings.sanitize();
        assert_eq!(settings.auto_cleanup.schedule_mode, "off");
        assert_eq!(settings.auto_cleanup.schedule_hour, 23);
        assert_eq!(settings.cleanup.exclusions, vec!["keep".to_string()]);
    }

    #[test]
    fn additive_schedule_fields_round_trip() {
        let mut settings = Settings::default();
        settings.auto_cleanup.schedule_mode = "weekly".into();
        settings.auto_cleanup.schedule_hour = 7;
        let decoded = Settings::decode(&settings.encode());
        assert_eq!(decoded.auto_cleanup.schedule_mode, "weekly");
        assert_eq!(decoded.auto_cleanup.schedule_hour, 7);
    }

    #[test]
    fn one_bad_auto_field_keeps_other_sections() {
        let text = r#"{"version":1,"cleanup":{"idle_days":5},"auto_cleanup":{"threshold_gb":"oops"}}"#;
        let decoded = Settings::decode(text);
        assert_eq!(decoded.cleanup.idle_days, 5);
        assert_eq!(decoded.auto_cleanup.threshold_gb, 1.0);
    }

    #[test]
    fn wellness_defaults_are_20_and_60_with_quiet_hours_off() {
        let wellness = Settings::default().wellness;
        assert!(wellness.enabled);
        assert!(wellness.eye_break_enabled);
        assert_eq!(wellness.eye_interval_minutes, 20);
        assert!(wellness.move_enabled);
        assert_eq!(wellness.move_interval_minutes, 60);
        assert_eq!(wellness.eye_break_seconds, 20);
        assert_eq!(wellness.move_break_minutes, 5);
        assert!(!wellness.quiet_hours_enabled);
        assert_eq!(wellness.quiet_start_minute, 22 * 60);
        assert_eq!(wellness.quiet_end_minute, 7 * 60);
    }

    #[test]
    fn wellness_settings_round_trip() {
        let mut settings = Settings::default();
        settings.wellness.enabled = false;
        settings.wellness.eye_interval_minutes = 5;
        settings.wellness.eye_break_seconds = 30;
        settings.wellness.move_break_minutes = 10;
        settings.wellness.quiet_hours_enabled = true;
        settings.wellness.quiet_start_minute = 23 * 60;
        settings.wellness.quiet_end_minute = 6 * 60;

        let decoded = Settings::decode(&settings.encode());
        assert!(!decoded.wellness.enabled);
        assert_eq!(decoded.wellness.eye_interval_minutes, 5);
        assert_eq!(decoded.wellness.eye_break_seconds, 30);
        assert_eq!(decoded.wellness.move_break_minutes, 10);
        assert!(decoded.wellness.quiet_hours_enabled);
        assert_eq!(decoded.wellness.quiet_start_minute, 23 * 60);
        assert_eq!(decoded.wellness.quiet_end_minute, 6 * 60);
    }

    #[test]
    fn settings_without_wellness_get_reminder_defaults() {
        let legacy = r#"{"version":1,"general":{"default_sort":"memory"}}"#;
        let decoded = Settings::decode(legacy);
        assert_eq!(decoded.general.default_sort, SortPreference::Memory);
        assert!(decoded.wellness.enabled);
        assert_eq!(decoded.wellness.eye_interval_minutes, 20);
    }

    #[test]
    fn older_wellness_files_get_default_break_lengths() {
        let legacy = r#"{"version":1,"wellness":{"eye_interval_minutes":20}}"#;
        let decoded = Settings::decode(legacy);
        assert_eq!(decoded.wellness.eye_break_seconds, 20);
        assert_eq!(decoded.wellness.move_break_minutes, 5);
    }

    #[test]
    fn sanitize_clamps_wellness_and_disables_equal_quiet_window() {
        let mut settings = Settings::default();
        let wellness = &mut settings.wellness;
        wellness.eye_interval_minutes = 0;
        wellness.move_interval_minutes = u32::MAX;
        wellness.eye_break_seconds = 0;
        wellness.move_break_minutes = u32::MAX;
        wellness.quiet_start_minute = 5_000;
        wellness.quiet_end_minute = 5_000;
        wellness.quiet_hours_enabled = true;

        settings.sanitize();
        let wellness = &settings.wellness;
        assert_eq!(wellness.eye_interval_minutes, MIN_WELLNESS_INTERVAL_MINUTES);
        assert_eq!(wellness.move_interval_minutes, MAX_MOVE_INTERVAL_MINUTES);
        assert_eq!(wellness.eye_break_seconds, MIN_EYE_BREAK_SECONDS);
        assert_eq!(wellness.move_break_minutes, MAX_MOVE_BREAK_MINUTES);
        assert_eq!(wellness.quiet_start_minute, MAX_MINUTE_OF_DAY);
        assert_eq!(wellness.quiet_end_minute, MAX_MINUTE_OF_DAY);
        assert!(!wellness.quiet_hours_enabled);
    }

    #[test]
    fn one_bad_wellness_field_keeps_other_sections() {
        let text = r#"{"version":1,"cleanup":{"idle_days":5},"wellness":{"eye_interval_minutes":"oops"}}"#;
        let decoded = Settings::decode(text);
        assert_eq!(decoded.cleanup.idle_days, 5);
        assert_eq!(decoded.wellness.eye_interval_minutes, 20);
    }

    #[test]
    fn menu_bar_hiding_is_opt_in_and_round_trips() {
        // Old files have no section at all; hiding must stay off after upgrade.
        let legacy = r#"{"version":1,"general":{"default_sort":"memory"}}"#;
        let decoded = Settings::decode(legacy);
        assert!(!decoded.menu_bar.enabled);
        assert!(decoded.menu_bar.hidden_bundles.is_empty());

        let mut settings = Settings::default();
        settings.menu_bar.enabled = true;
        settings.menu_bar.hidden_bundles = vec!["com.example.tool".into()];
        let decoded = Settings::decode(&settings.encode());
        assert!(decoded.menu_bar.enabled);
        assert_eq!(decoded.menu_bar.hidden_bundles, vec!["com.example.tool"]);
    }

    #[test]
    fn legacy_launch_collapse_migrates_to_the_switch() {
        // A file saved before the switch became authoritative still hides icons.
        let legacy = r#"{"version":1,"menu_bar":{"enabled":false,"start_collapsed":true,"hidden_bundles":["com.example.tool"]}}"#;
        let decoded = Settings::decode(legacy);
        assert!(decoded.menu_bar.enabled);
        assert_eq!(decoded.menu_bar.hidden_bundles, vec!["com.example.tool"]);

        // The retired field is no longer written back out.
        assert!(!decoded.encode().contains("start_collapsed"));
    }

    #[test]
    fn one_bad_menu_bar_field_keeps_other_sections() {
        let text = r#"{"version":1,"cleanup":{"idle_days":3},"menu_bar":{"hidden_bundles":"oops"}}"#;
        let decoded = Settings::decode(text);
        assert_eq!(decoded.cleanup.idle_days, 3);
        assert!(decoded.menu_bar.hidden_bundles.is_empty());
    }

    #[test]
    fn monitoring_defaults_are_opt_in_and_round_trip() {
        let legacy = r#"{"version":1,"general":{"default_sort":"memory"}}"#;
        let decoded = Settings::decode(legacy);
        assert!(!decoded.monitoring.notify_on_health_change);
        assert_eq!(decoded.monitoring.cpu_threshold_pct, None);
        assert_eq!(decoded.monitoring.mem_threshold_mb, None);
        assert_eq!(decoded.monitoring.sustained_seconds, 60);

        let mut settings = Settings::default();
        settings.monitoring.notify_on_health_change = true;
        settings.monitoring.cpu_threshold_pct = Some(80.0);
        settings.monitoring.mem_threshold_mb = Some(512);
        settings.monitoring.sustained_seconds = 90;
        let decoded = Settings::decode(&settings.encode());
        assert!(decoded.monitoring.notify_on_health_change);
        assert_eq!(decoded.monitoring.cpu_threshold_pct, Some(80.0));
        assert_eq!(decoded.monitoring.mem_threshold_mb, Some(512));
        assert_eq!(decoded.monitoring.sustained_seconds, 90);
    }

    #[test]
    fn sanitize_disables_invalid_thresholds() {
        let mut settings = Settings::default();
        settings.monitoring.cpu_threshold_pct = Some(f32::NAN);
        settings.monitoring.mem_threshold_mb = Some(0);
        settings.monitoring.sustained_seconds = u64::MAX;
        settings.sanitize();
        assert_eq!(settings.monitoring.cpu_threshold_pct, None);
        assert_eq!(settings.monitoring.mem_threshold_mb, None);
        assert_eq!(settings.monitoring.sustained_seconds, 3600);
    }

    fn custom_action(id: &str, program: &str) -> CustomAction {
        CustomAction {
            id: id.into(),
            label: "Run checks".into(),
            project_root: home_dir().unwrap_or_else(|| PathBuf::from("/")).join("dev/app"),
            program: program.into(),
            args: vec!["test".into()],
            needs_confirm: true,
        }
    }

    #[test]
    fn custom_actions_keep_only_safe_allowlisted_entries() {
        let mut settings = Settings::default();
        settings.custom_actions = vec![
            custom_action("checks", "node"),
            custom_action("checks", "python"), // duplicate id
            custom_action("shell", "sh"), // not allowlisted
            custom_action("bad args", "node"), // whitespace in id
            {
                let mut action = custom_action("injection", "node");
                action.args = vec!["test; rm -rf /".into()];
                action
            },
            {
                let mut action = custom_action("outside", "node");
                action.project_root = PathBuf::from("/etc/passwd");
                action
            },
        ];
        settings.sanitize();
        assert_eq!(settings.custom_actions.len(), 1);
        assert_eq!(settings.custom_actions[0].id, "checks");
        assert_eq!(settings.custom_actions[0].program, "node");
        assert!(settings.custom_actions[0].needs_confirm);
    }

    #[test]
    fn one_bad_monitoring_field_keeps_other_sections() {
        let text = r#"{"version":1,"cleanup":{"idle_days":5},"monitoring":{"sustained_seconds":"oops"}}"#;
        let decoded = Settings::decode(text);
        assert_eq!(decoded.cleanup.idle_days, 5);
        assert_eq!(decoded.monitoring.sustained_seconds, 60);
    }

    #[test]
    fn sanitize_drops_invalid_bundle_ids_and_duplicates() {
        let mut settings = Settings::default();
        settings.menu_bar.hidden_bundles = vec![
            " com.example.B ".into(),
            "COM.EXAMPLE.B".into(),
            "".into(),
            "has space".into(),
            "path/to/app".into(),
            "com.example.a".into(),
        ];
        settings.sanitize();
        assert_eq!(
            settings.menu_bar.hidden_bundles,
            vec!["com.example.a", "com.example.B"]
        );
    }

    #[test]
    fn ux_flags_are_additive_and_round_trip() {
        let legacy = Settings::decode(r#"{"version":1,"general":{"default_sort":"memory"}}"#);
        assert!(!legacy.ux.onboarding_seen);
        assert!(legacy.ux.pinned_first);

        let mut settings = Settings::default();
        settings.ux.onboarding_seen = true;
        settings.ux.pinned_first = false;
        let decoded = Settings::decode(&settings.encode());
        assert!(decoded.ux.onboarding_seen);
        assert!(!decoded.ux.pinned_first);
    }

    #[test]
    fn project_metadata_normalises_keys_and_clamps_text() {
        let long_label = "x".repeat(200);
        let long_note = "n".repeat(3000);
        let text = format!(
            r#"{{"version":1,"projects":{{"C:\\Users\\me\\dev\\app":{{"pinned":true,"label":"{long_label}","color":"RED","note":"{long_note}"}}}}}}"#
        );
        let decoded = Settings::decode(&text);
        let meta = decoded.projects.get("C:/Users/me/dev/app").unwrap();
        assert!(meta.pinned);
        assert_eq!(meta.label.chars().count(), MAX_PROJECT_LABEL_LEN);
        assert_eq!(meta.note.chars().count(), MAX_PROJECT_NOTE_LEN);
        assert!(meta.color.is_empty(), "a non-palette colour is dropped");
    }

    #[test]
    fn project_metadata_is_bounded_and_drops_unknown_keys() {
        let mut settings = Settings::default();
        for index in 0..MAX_PROJECT_META + 25 {
            settings.projects.insert(
                format!("/work/project-{index}"),
                ProjectMeta {
                    pinned: true,
                    label: format!("Project {index}"),
                    ..ProjectMeta::default()
                },
            );
        }
        settings.projects.insert(
            "   ".into(),
            ProjectMeta {
                pinned: true,
                ..ProjectMeta::default()
            },
        );
        settings.sanitize();
        assert_eq!(settings.projects.len(), MAX_PROJECT_META);
        assert!(!settings.projects.contains_key(""));
        assert!(settings.projects.contains_key("/work/project-0"));
    }

    #[test]
    fn one_bad_project_entry_keeps_other_sections() {
        let text = r#"{"version":1,"cleanup":{"idle_days":5},"projects":["bad"],"ux":{"onboarding_seen":true}}"#;
        let decoded = Settings::decode(text);
        assert_eq!(decoded.cleanup.idle_days, 5);
        assert!(decoded.projects.is_empty());
        assert!(decoded.ux.onboarding_seen);
    }
}
