import type {
  ActivityEvent,
  AutoCleanupReport,
  AutoCleanupStatus,
  CleanupConfig,
  CleanupPlan,
  CleanupTarget,
  GeneralSettings,
  Inventory,
  Item,
  ManualCleanupReport,
  SocketView,
  Settings,
  StorageSnapshot,
  SystemMetrics,
} from "../types";

export const general: GeneralSettings = {
  scan_interval_ms: 2000,
  port_whitelist: [],
  allowed_runtimes: ["node", "python", "uvicorn"],
  default_sort: "port",
  health_interval_ms: 5000,
  monitoring_enabled: true,
  launch_at_login: false,
};

export const cleanup: CleanupConfig = {
  roots: ["/Users/eric/dev"],
  exclusions: [],
  idle_days: 7,
  python_idle_days: 14,
  tool_log_max_age_days: 30,
  dry_run: false,
  enabled: {},
};

export const auto = {
  enabled: true,
  threshold_gb: 1,
  reclaim_target_gb: 5,
  low_ticks_required: 2,
  cooldown_hours: 12,
  recent_mtime_guard_minutes: 30,
  notify_on_complete: true,
  allowed_categories: { cache: true, artifact: true, python: true, "ide-cache": true },
  schedule_mode: "off",
  schedule_hour: 3,
};

export const wellness = {
  enabled: true,
  eye_break_enabled: true,
  eye_interval_minutes: 20,
  move_enabled: true,
  move_interval_minutes: 60,
  eye_break_seconds: 20,
  move_break_minutes: 5,
  sound_enabled: false,
  quiet_hours_enabled: false,
  quiet_start_minute: 22 * 60,
  quiet_end_minute: 7 * 60,
};

export const menuBar = {
  enabled: false,
  hidden_bundles: [],
};

export const monitoring = {
  notify_on_health_change: false,
  cpu_threshold_pct: null,
  mem_threshold_mb: null,
  sustained_seconds: 60,
};

export const integrations = { podman_native: false };

export const ux = { onboarding_seen: true, pinned_first: true };

export const settings: Settings = {
  version: 1,
  general,
  cleanup,
  auto_cleanup: auto,
  ui: { preset: "auto", mode: "system" },
  wellness,
  menu_bar: menuBar,
  monitoring,
  integrations,
  custom_actions: [],
  ux,
  projects: {},
};

export const item = (overrides: Partial<Item> = {}): Item => ({
  id: "server:4242:3000",
  source: "server",
  kind: "server",
  title: "Next.js",
  subtitle: "my-next-app",
  icon: "nextjs",
  icon_data: null,
  status: "healthy",
  fields: [
    { label: "URL", value: "127.0.0.1:3000", kind: "port" },
    { label: "PID", value: "4242", kind: "pid" },
  ],
  actions: [],
  relations: { group: null, group_label: null, ports: [], links: [], dependencies: [] },
  child_pids: [],
  ...overrides,
});

export const inventory = (overrides: Partial<Inventory> = {}): Inventory => ({
  servers: [],
  items: [],
  scanned_at: 0,
  counts: { servers: 0, containers: 0, attention: false },
  docker_available: false,
  docker_message: null,
  metrics_history: {},
  ...overrides,
});

export const activityEvent = (overrides: Partial<ActivityEvent> = {}): ActivityEvent => ({
  id: "event-1",
  at_unix: 1_700_000_000,
  kind: "server-started",
  item_id: "server:4242:3000",
  title: "Server started · Next.js",
  detail: "Listening on port 3000",
  ...overrides,
});

export const socket = (overrides: Partial<SocketView> = {}): SocketView => ({
  port: 5432,
  addr: "127.0.0.1",
  pid: 5000,
  owner: "eric",
  kind: "Postgres",
  ...overrides,
});

export const systemMetrics = (overrides: Partial<SystemMetrics> = {}): SystemMetrics => ({
  available: true,
  memory_total_bytes: 100,
  memory_used_bytes: 50,
  memory_free_bytes: 50,
  disk_total_bytes: 100,
  disk_used_bytes: 50,
  disk_free_bytes: 50,
  message: null,
  ...overrides,
});

export const target: CleanupTarget = {
  id: "artifact:1234",
  source: "cleanup",
  category: "artifact",
  label: "demo · dependencies",
  path: "/Users/eric/dev/demo/node_modules",
  size_bytes: 2_000_000_000,
  action: { Trash: { path: "/Users/eric/dev/demo/node_modules" } },
  risk: "medium",
  reason: "Idle 12 days · clean working tree",
  enabled: true,
};

export const plan: CleanupPlan = {
  available: true,
  message: null,
  categories: [],
  options: { until: "24h", all_images: false, keep_storage: null },
  total_reclaimable_bytes: 2_000_000_000,
  total_including_volumes_bytes: 2_000_000_000,
  targets: [target],
};

export const snapshot: StorageSnapshot = {
  captured_at_unix: 1_700_000_100,
  scan_at_unix: 1_700_000_000,
  disk_total_bytes: 250_000_000_000,
  disk_used_bytes: 249_000_000_000,
  disk_free_bytes: 1_000_000_000,
  reclaimable_bytes: 2_000_000_000,
  categories: [
    { id: "artifact", label: "Build output", bytes: 1_500_000_000, count: 3, risk: "medium" },
    { id: "cache", label: "Tool caches", bytes: 500_000_000, count: 2, risk: "safe" },
  ],
  projects: [
    {
      name: "demo",
      root: "/Users/eric/dev/demo",
      stack: "Node.js",
      bytes: 1_500_000_000,
      eligible_bytes: 500_000_000,
      idle_days: 12,
      worktree: false,
      artifacts: 2,
    },
  ],
  worktrees: [
    {
      name: "agent-task",
      root: "/Users/eric/worktrees/agent-task",
      stack: "Git repository",
      bytes: 300_000_000,
      eligible_bytes: 0,
      idle_days: 20,
      worktree: true,
      artifacts: 1,
    },
  ],
  errors: [],
};

export const report: AutoCleanupReport = {
  id: "1700000100-1234",
  started_at_unix: 1_700_000_000,
  finished_at_unix: 1_700_000_100,
  triggered_by: "threshold",
  dry_run: false,
  threshold_gb: 1,
  free_before_bytes: 900_000_000,
  free_after_bytes: 2_900_000_000,
  estimated_bytes: 2_000_000_000,
  freed_bytes: 2_000_000_000,
  target_count: 2,
  failures: [],
  deleted: [
    {
      path: "/Users/eric/dev/demo/node_modules",
      label: "demo · dependencies",
      category: "artifact",
      size_bytes: 2_000_000_000,
    },
  ],
};

export const status: AutoCleanupStatus = {
  enabled: true,
  running: false,
  low_ticks: 2,
  last_run_unix: 1_700_000_100,
  next_eligible_unix: 1_700_043_300,
  next_scheduled_unix: 0,
  last_report: report,
  blocked_reason: null,
  monitoring_off: false,
};

export const manualReport: ManualCleanupReport = {
  id: "manual-1700000200-1234",
  started_at_unix: 1_700_000_150,
  finished_at_unix: 1_700_000_200,
  triggered_by: "manual",
  dry_run: false,
  target_count: 2,
  freed_bytes: 2_000_000_000,
  failures: [],
  entries: [
    {
      id: "entry-1",
      target_id: "artifact:1234",
      label: "demo · dependencies",
      path: "/Users/eric/dev/demo/node_modules",
      category: "artifact",
      action_kind: "trash",
      restorable: true,
    },
    {
      id: "entry-2",
      target_id: "git:worktrees:5678",
      label: "agent-task worktree",
      path: "/Users/eric/worktrees/agent-task",
      category: "worktree",
      action_kind: "worktree-remove",
      restorable: false,
    },
  ],
};
