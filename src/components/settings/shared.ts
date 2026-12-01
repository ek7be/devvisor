import { AUTO_CHECK_SECONDS } from "../../autoCleanup";
import { CARGO_CACHE_ID } from "../../constants/settings";
import type { AutoCleanupConfig, WellnessSettings } from "../../types";

export const CACHE_SWITCHES: Array<{ id: string; label: string }> = [
  { id: "cache:npm", label: "npm" },
  { id: "cache:pnpm", label: "pnpm" },
  { id: "cache:yarn", label: "Yarn" },
  { id: "cache:bun", label: "Bun" },
  { id: "cache:uv", label: "uv" },
  { id: "cache:pip", label: "pip" },
  { id: "cache:homebrew", label: "Homebrew" },
  { id: "cache:dart", label: "Dart" },
  { id: "cache:go", label: "Go" },
  { id: "cache:cocoapods", label: "CocoaPods" },
  { id: CARGO_CACHE_ID, label: "Cargo" },
];

export const IDE_SWITCHES: Array<{ id: string; label: string }> = [
  { id: "ide-cache:xcode", label: "Xcode DerivedData" },
];

export const CACHE_IDS = CACHE_SWITCHES.map((item) => item.id);
export const IDE_IDS = IDE_SWITCHES.map((item) => item.id);

/** The matrix works at the coarse category level; the disclosure below keeps
 *  the per-tool switches that the sweeper actually reads. */
export function allEnabled(ids: string[], map: Record<string, boolean>): boolean {
  return ids.every((id) => map[id] !== false);
}

export function debounceLabel(ticks: number): string {
  const seconds = ticks * AUTO_CHECK_SECONDS;
  return seconds < 60 ? `${seconds} s` : `${seconds / 60} min`;
}

export function describeProfile(auto: AutoCleanupConfig): string {
  return `Triggers at ≤ ${auto.threshold_gb} GB after ${debounceLabel(auto.low_ticks_required)} · up to ${auto.reclaim_target_gb} GB per pass · ${auto.cooldown_hours} h cooldown`;
}

export function describePace(wellness: WellnessSettings): string {
  return `Eyes every ${wellness.eye_interval_minutes} min · Move every ${wellness.move_interval_minutes} min`;
}
