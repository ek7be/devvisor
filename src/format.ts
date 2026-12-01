import type { AutoCleanupReport, SystemMetrics } from "./types";

export type Severity = "ok" | "warning" | "critical";

export function formatBytes(bytes: number): string {
  if (!bytes) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  return `${value.toFixed(1)} ${units[index]}`;
}

export function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

const DAY_MINUTES = 24 * 60;

/** Minutes since midnight as a padded 24-hour clock string. */
export function formatMinute(minute: number): string {
  const value = clamp(Math.round(minute), 0, DAY_MINUTES - 1);
  const hours = Math.floor(value / 60);
  const minutes = value % 60;
  return `${String(hours).padStart(2, "0")}:${String(minutes).padStart(2, "0")}`;
}

export function percent(part: number, total: number): number {
  return total > 0 ? clamp((part / total) * 100, 0, 100) : 0;
}

/** Memory pressure: higher used-percentage is worse. */
export function memorySeverity(system: SystemMetrics): Severity {
  const used = percent(system.memory_used_bytes, system.memory_total_bytes);
  if (used >= 95) return "critical";
  if (used >= 85) return "warning";
  return "ok";
}

/** Storage pressure: lower free-percentage is worse. */
export function storageSeverity(system: SystemMetrics): Severity {
  const free = percent(system.disk_free_bytes, system.disk_total_bytes);
  if (free <= 5) return "critical";
  if (free <= 15) return "warning";
  return "ok";
}

export const severityLabel: Record<Severity, string> = {
  ok: "Normal",
  warning: "Running low",
  critical: "Critically low",
};

/** One wording for errors coming from IPC or an unexpected throw. */
export function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function formatAutoReportToast(report: AutoCleanupReport): string {
  return report.dry_run
    ? `Simulated ${report.target_count} targets · about ${formatBytes(report.freed_bytes)}`
    : `Freed ${formatBytes(report.freed_bytes)} across ${report.target_count} targets`;
}
