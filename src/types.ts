export interface ActionSpec {
  id: string;
  label: string;
  icon: string | null;
  destructive: boolean;
  needs_confirm: boolean;
  confirm_message: string | null;
}

/** One destructive action awaiting confirmation, in a sheet or inline. */
export interface ConfirmRequest {
  item: Item;
  action: ActionSpec;
}

export interface ConfirmProps extends ConfirmRequest {
  busy: boolean;
  onCancel: () => void;
  onConfirm: (includeVolumes: boolean) => void;
}

/** A detected stack as handed to its level actions and context menu. */
export interface StackTarget {
  label: string;
  items: Item[];
}

export interface ItemField {
  label: string;
  value: string;
  kind: string;
}

export interface PortDependency {
  port: number;
  label: string | null;
}

export interface ItemRelations {
  group: string | null;
  group_label: string | null;
  ports: number[];
  links: string[];
  dependencies: PortDependency[];
}

export interface Item {
  id: string;
  source: string;
  kind: string;
  title: string;
  subtitle: string;
  icon: string;
  /** Data URL of the project's own icon, when one was found. */
  icon_data: string | null;
  status: string;
  fields: ItemField[];
  actions: ActionSpec[];
  relations: ItemRelations;
  child_pids: number[];
}

export interface Counts {
  servers: number;
  containers: number;
  attention: boolean;
}

export interface MetricSample {
  at_unix: number;
  cpu_pct: number;
  mem_bytes: number;
}

export interface Inventory {
  servers: unknown[];
  items: Item[];
  scanned_at: number;
  counts: Counts;
  docker_available: boolean;
  docker_message: string | null;
  metrics_history: Record<string, MetricSample[]>;
}

export const ACTIVITY_KINDS = {
  HEALTH: "health",
  THRESHOLD: "threshold",
  SERVER_STARTED: "server-started",
  SERVER_STOPPED: "server-stopped",
  ORPHAN: "orphan",
  CUSTOM_ACTION: "custom-action",
  START_FAILED: "start-failed",
  ADAPTER_ERROR: "adapter-error",
} as const;

export type ActivityKindValue = (typeof ACTIVITY_KINDS)[keyof typeof ACTIVITY_KINDS];

/** One entry in the bounded, local-only activity log. */
export interface ActivityEvent {
  id: string;
  at_unix: number;
  kind: string;
  item_id: string | null;
  title: string;
  detail: string;
}

/** One listening socket presented by the Ports view. */
export interface SocketView {
  port: number;
  addr: string;
  pid: number;
  owner: string;
  kind: string;
}

export interface DiskUsage {
  available: boolean;
  images_bytes: number;
  containers_bytes: number;
  volumes_bytes: number;
  build_cache_bytes: number;
  build_cache_reclaimable_bytes: number;
  images_unused_bytes: number;
  reclaimable_bytes: number;
  message: string | null;
}

/** Options passed to `preview_cleanup` and to every prune action. */
export interface CleanupOptions {
  until: string | null;
  all_images: boolean;
  keep_storage: string | null;
}

export interface CleanupCategory {
  id: string;
  label: string;
  action_id: string;
  confirm_message: string | null;
  count: number;
  bytes: number;
  reclaimable_bytes: number;
  destructive: boolean;
  detail: string | null;
  source: string;
  path: string | null;
  risk: string;
  reason: string | null;
}

export interface CleanupPlan {
  available: boolean;
  message: string | null;
  categories: CleanupCategory[];
  options: CleanupOptions;
  total_reclaimable_bytes: number;
  total_including_volumes_bytes: number;
  targets: CleanupTarget[];
}

export type CleanupAction =
  | { Native: { program: string; args: string[] } }
  | { Trash: { path: string } }
  | { Delete: { path: string } }
  | { WorktreeRemove: { root: string } }
  | { GitGc: { root: string } };

export interface CleanupTarget {
  id: string;
  source: string;
  category: string;
  label: string;
  path: string;
  size_bytes: number;
  action: CleanupAction;
  risk: "safe" | "medium" | "high" | string;
  reason: string;
  enabled: boolean;
  /** Owning project name; absent for global caches. */
  project?: string;
}

export interface CleanupConfig {
  roots: string[];
  /** Substrings or glob patterns that protect matching paths from cleanup. */
  exclusions: string[];
  idle_days: number;
  python_idle_days: number;
  tool_log_max_age_days: number;
  dry_run: boolean;
  enabled: Record<string, boolean>;
}

/** Output of a `status` or `logs` action, shown in a server's details panel. */
export interface CommandOutput {
  title: string;
  command: string;
  lines: string[];
  timed_out: boolean;
}

/** Persisted inventory sort choice. */
export type SortPreference = "port" | "project" | "cpu" | "memory";

/** Named visual presets. The active one becomes the `data-theme` attribute. */
export type ThemePreset = "macos" | "linux" | "windows";

/** `auto` follows the OS the app was built for; the rest are explicit choices. */
export type UiPreset = "auto" | ThemePreset;

/** `system` follows the OS light/dark preference; the rest force one mode. */
export type ThemeMode = "system" | "light" | "dark";

/** Persisted appearance choice (an additive section of Settings). */
export interface UiSettings {
  preset: UiPreset;
  mode: ThemeMode;
}

/** OS and native theme hint reported once by the Rust side at startup. */
export interface UiEnvironment {
  os: ThemePreset;
  theme: ThemeMode;
}

/** Settings affecting scanning and actions (as opposed to cleanup policy). */
export interface GeneralSettings {
  scan_interval_ms: number;
  port_whitelist: number[];
  allowed_runtimes: string[];
  default_sort: SortPreference;
  health_interval_ms: number;
  /** One master switch for dev servers, health probes and container engines. */
  monitoring_enabled: boolean;
  /** Register with the OS to launch Devvisor when the user signs in. */
  launch_at_login: boolean;
}

/** Low-storage auto sweeper policy. Additive section of Settings. */
export interface AutoCleanupConfig {
  enabled: boolean;
  threshold_gb: number;
  reclaim_target_gb: number;
  low_ticks_required: number;
  cooldown_hours: number;
  recent_mtime_guard_minutes: number;
  notify_on_complete: boolean;
  allowed_categories: Record<string, boolean>;
  /** Additive: `off` keeps the original threshold-only behaviour. */
  schedule_mode: "off" | "daily" | "weekly" | string;
  /** Local hour (0-23) at which a scheduled pass becomes due. */
  schedule_hour: number;
}

/** Both cleanup blocks are written in one envelope: they share settings.json. */
export interface CleanupSavePayload {
  config: CleanupConfig;
  auto: AutoCleanupConfig;
}

/** Break reminders shown as OS notifications: 20-20-20 and a hourly walk.
 *  Times are minutes of day (0-1439); a window may cross midnight. */
export interface WellnessSettings {
  enabled: boolean;
  eye_break_enabled: boolean;
  eye_interval_minutes: number;
  move_enabled: boolean;
  move_interval_minutes: number;
  /** How long the eye rest lasts once notified; shown as a menu-bar countdown. */
  eye_break_seconds: number;
  /** How long the walk lasts once notified, in whole minutes. */
  move_break_minutes: number;
  /** Opt-in chime played with each reminder notification. */
  sound_enabled: boolean;
  quiet_hours_enabled: boolean;
  quiet_start_minute: number;
  quiet_end_minute: number;
}

/** Opt-in health alerts and sustained thresholds. All additive. */
export interface MonitoringSettings {
  notify_on_health_change: boolean;
  cpu_threshold_pct: number | null;
  mem_threshold_mb: number | null;
  sustained_seconds: number;
}

/** Additive engine capability switches. */
export interface IntegrationsSettings {
  podman_native: boolean;
}

/** A user-defined, allowlisted action scoped to a project root. */
export interface CustomAction {
  id: string;
  label: string;
  project_root: string;
  program: string;
  args: string[];
  needs_confirm: boolean;
}

/** macOS-only menu-bar hiding. Inert on Linux and Windows. */
export interface MenuBarSettings {
  enabled: boolean;
  hidden_bundles: string[];
}

/** One running app offered in the Menu bar settings section. */
export interface MenuBarApp {
  bundle_id: string;
  name: string;
}

/** Live state of the platform-specific hiding engine. */
export interface MenuBarStatus {
  supported: boolean;
  mode: "native" | "length" | "unsupported" | string;
  active: boolean;
  collapsed: boolean;
  detail: string;
}

/** Session-only pause/snooze state, read from the Rust worker. */
export interface WellnessState {
  paused: boolean;
  snoozed_until_unix: number;
  snoozed: boolean;
}

/** UX flags: first-run onboarding and whether pinned rows lead the list. */
export interface UxSettings {
  onboarding_seen: boolean;
  pinned_first: boolean;
}

/** UI-only decoration for one project root. Keyed by a normalised `/` path. */
export interface ProjectMeta {
  pinned: boolean;
  label: string;
  color: string;
  note: string;
}

/** The single versioned settings envelope stored in the app data folder. */
export interface Settings {
  version: number;
  general: GeneralSettings;
  cleanup: CleanupConfig;
  auto_cleanup: AutoCleanupConfig;
  ui: UiSettings;
  wellness: WellnessSettings;
  menu_bar: MenuBarSettings;
  monitoring: MonitoringSettings;
  integrations: IntegrationsSettings;
  custom_actions: CustomAction[];
  ux: UxSettings;
  projects: Record<string, ProjectMeta>;
}

/** One streamed line of a `status` / `logs` command, or the terminal marker. */
export interface LogChunk {
  item_id: string;
  action_id: string;
  line: string;
  seq: number;
  done: boolean;
}

/** Sanitised preview returned before an imported envelope is applied. */
export interface SettingsImportPreview {
  version: number;
  changed_sections: string[];
  settings: Settings;
}

/** A validated `devvisor://` navigation request. Never carries an action. */
export interface DeepLinkEvent {
  kind: "open" | "view" | "item";
  value: string | null;
}

export interface ProjectArtifact {
  path: string;
  kind: string;
  size_bytes: number;
}

export interface DiscoveredProject {
  root: string;
  name: string;
  branch: string | null;
  worktree: boolean;
  last_activity_unix: number | null;
  idle_days: number;
  artifacts: ProjectArtifact[];
  git_clean: boolean;
  excluded: boolean;
}

export interface ProjectScan {
  scanned_at_unix: number;
  projects: DiscoveredProject[];
  errors: string[];
}

export interface CleanupProgress {
  current: number;
  total: number;
  label: string;
}

export interface CleanupSnapshot {
  docker_plan: CleanupPlan;
  full_plan: CleanupPlan;
  project_scan: ProjectScan;
  refreshing: boolean;
  refreshed_at_unix: number;
}

export interface SystemMetrics {
  available: boolean;
  memory_total_bytes: number;
  memory_used_bytes: number;
  memory_free_bytes: number;
  disk_total_bytes: number;
  disk_used_bytes: number;
  disk_free_bytes: number;
  message: string | null;
}

export interface ActionResult {
  ok: boolean;
  message: string;
  data: Record<string, unknown> | null;
}

export interface AutoDeletedEntry {
  path: string;
  label: string;
  category: string;
  size_bytes: number;
}

export interface AutoCleanupReport {
  id: string;
  started_at_unix: number;
  finished_at_unix: number;
  triggered_by: string;
  dry_run: boolean;
  threshold_gb: number;
  free_before_bytes: number;
  free_after_bytes: number;
  estimated_bytes: number;
  freed_bytes: number;
  target_count: number;
  failures: string[];
  deleted: AutoDeletedEntry[];
}

export interface AutoCleanupStatus {
  enabled: boolean;
  running: boolean;
  low_ticks: number;
  last_run_unix: number;
  next_eligible_unix: number;
  /** Next wall-clock slot a daily/weekly schedule can trigger, 0 when off. */
  next_scheduled_unix: number;
  last_report: AutoCleanupReport | null;
  blocked_reason: string | null;
  /** Both monitoring switches are off, so cleanup cannot evaluate storage. */
  monitoring_off: boolean;
}

/** One trashed path from a manual cleanup run. Only `trash` entries can be undone. */
export interface ManualCleanupEntry {
  id: string;
  target_id: string;
  label: string;
  path: string;
  category: string;
  action_kind: string;
  restorable: boolean;
}

/** A bounded, local-only record of one manual cleanup run. */
export interface ManualCleanupReport {
  id: string;
  started_at_unix: number;
  finished_at_unix: number;
  triggered_by: string;
  dry_run: boolean;
  target_count: number;
  freed_bytes: number;
  failures: string[];
  entries: ManualCleanupEntry[];
}

/** A container-engine volume, as reported by the inspect endpoint. */
export interface VolumeInfo {
  name: string;
  driver: string;
  mountpoint: string;
  created_at: number;
  used_by: string[];
  size_bytes: number;
}

export interface StorageCategory {
  id: string;
  label: string;
  bytes: number;
  count: number;
  risk: string;
}

export interface StorageProjectSummary {
  name: string;
  root: string;
  stack: string;
  /** Artifact bytes found by discovery, before eligibility checks. */
  bytes: number;
  /** Bytes from enabled targets — what cleanup can actually act on. */
  eligible_bytes: number;
  idle_days: number;
  worktree: boolean;
  artifacts: number;
}

export interface StorageSnapshot {
  captured_at_unix: number;
  scan_at_unix: number;
  disk_total_bytes: number;
  disk_used_bytes: number;
  disk_free_bytes: number;
  reclaimable_bytes: number;
  categories: StorageCategory[];
  projects: StorageProjectSummary[];
  worktrees: StorageProjectSummary[];
  errors: string[];
}
