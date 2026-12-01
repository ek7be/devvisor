import type {
  AutoCleanupConfig,
  ProjectMeta,
  SortPreference,
  ThemeMode,
  ThemePreset,
  UiPreset,
  UxSettings,
  WellnessSettings,
} from "../types";

/** Fixed palette shared with `Settings::PROJECT_COLORS` in devvisor-core. */
export const PROJECT_COLORS = ["indigo", "teal", "amber", "rose", "violet", "slate"] as const;
export type ProjectColor = (typeof PROJECT_COLORS)[number];

export const DEFAULT_UX: UxSettings = { onboarding_seen: false, pinned_first: true };
export const DEFAULT_PROJECT_META: ProjectMeta = {
  pinned: false,
  label: "",
  color: "",
  note: "",
};

/** Shared labels/order for the persisted sort choice (toolbar + Settings). */
export const SORT_OPTIONS: Array<{ value: SortPreference; label: string }> = [
  { value: "port", label: "Port" },
  { value: "project", label: "Project" },
  { value: "cpu", label: "CPU" },
  { value: "memory", label: "Memory" },
];

export const UI_PRESET_OPTIONS: Array<{ value: UiPreset; label: string }> = [
  { value: "auto", label: "Auto" },
  { value: "macos", label: "macOS" },
  { value: "linux", label: "Linux" },
  { value: "windows", label: "Windows" },
];

export const UI_MODE_OPTIONS: Array<{ value: ThemeMode; label: string }> = [
  { value: "system", label: "System" },
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
];

export const PRESET_NAMES: Record<ThemePreset, string> = {
  macos: "macOS · modern",
  linux: "Linux · Ubuntu / Omarchy",
  windows: "Windows · Fluent",
};

/** OS-specific copy used by the cleanup configuration fields. */
export const OS_HINTS: Record<ThemePreset, { rootPlaceholder: string; exclusionHint: string }> = {
  macos: {
    rootPlaceholder: "/Users/me/dev",
    exclusionHint: "one substring per line — paths on this OS use / separators",
  },
  linux: {
    rootPlaceholder: "/home/me/dev",
    exclusionHint: "one substring per line — paths on this OS use / separators",
  },
  windows: {
    rootPlaceholder: "C:\\Users\\me\\dev",
    exclusionHint: "one substring per line — \\ and / both match folder separators",
  },
};

/** Per-tool switch id for the re-downloadable Cargo registry archive cache. */
export const CARGO_CACHE_ID = "cache:cargo";

/** Category names shared by the manual-sweep list and the policy matrix. */
export const CATEGORY_LABELS: Record<string, string> = {
  cache: "Tool caches",
  "stale-cache": "Stale tool stores",
  artifact: "Build output",
  python: "Python environments",
  "ide-cache": "IDE caches",
  worktree: "Git worktrees",
  "git-gc": "Git maintenance",
};

export const DEBOUNCE_TICKS = [1, 2, 4, 10];
export const COOLDOWN_HOURS = [6, 12, 24, 48];

/** Named policies bundle coupled numbers; switches and categories stay independent. */
export type AutoProfile = "gentle" | "balanced" | "aggressive" | "custom";
export type WellnessProfile = "gentle" | "standard" | "frequent" | "custom";

export const AUTO_PROFILES: Array<{ value: AutoProfile; label: string }> = [
  { value: "gentle", label: "Gentle" },
  { value: "balanced", label: "Balanced" },
  { value: "aggressive", label: "Aggressive" },
  { value: "custom", label: "Custom" },
];

export const WELLNESS_PROFILES: Array<{ value: WellnessProfile; label: string }> = [
  { value: "gentle", label: "Gentle" },
  { value: "standard", label: "Standard" },
  { value: "frequent", label: "Frequent" },
  { value: "custom", label: "Custom" },
];

type ProfileValues = Pick<
  AutoCleanupConfig,
  | "threshold_gb"
  | "reclaim_target_gb"
  | "low_ticks_required"
  | "cooldown_hours"
  | "recent_mtime_guard_minutes"
>;

type WellnessIntervals = Pick<WellnessSettings, "eye_interval_minutes" | "move_interval_minutes">;

export const PROFILE_VALUES: Record<Exclude<AutoProfile, "custom">, ProfileValues> = {
  gentle: {
    threshold_gb: 2,
    reclaim_target_gb: 2,
    low_ticks_required: 10,
    cooldown_hours: 48,
    recent_mtime_guard_minutes: 60,
  },
  balanced: {
    threshold_gb: 1,
    reclaim_target_gb: 5,
    low_ticks_required: 2,
    cooldown_hours: 12,
    recent_mtime_guard_minutes: 30,
  },
  aggressive: {
    threshold_gb: 0.5,
    reclaim_target_gb: 15,
    low_ticks_required: 1,
    cooldown_hours: 6,
    recent_mtime_guard_minutes: 5,
  },
};

export const PACE_INTERVALS: Record<Exclude<WellnessProfile, "custom">, WellnessIntervals> = {
  gentle: { eye_interval_minutes: 30, move_interval_minutes: 90 },
  standard: { eye_interval_minutes: 20, move_interval_minutes: 60 },
  frequent: { eye_interval_minutes: 15, move_interval_minutes: 30 },
};
