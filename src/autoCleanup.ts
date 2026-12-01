import type { BadgeTone } from "./components/ui";
import type { AutoCleanupConfig, AutoCleanupStatus } from "./types";

// The background worker wakes every 30 seconds; debounce is counted in ticks.
export const AUTO_CHECK_SECONDS = 30;

export interface AutoStateSummary {
  tone: BadgeTone;
  label: string;
  title: string;
  detail: string;
}

/** Derive the armed/blocked readout from the saved policy and worker state.
 *  This is informational only — settings edits are reflected after saving. */
export function describeAutoState(
  auto: AutoCleanupConfig | null,
  status: AutoCleanupStatus | null,
  dryRun: boolean,
  freeBytes: number | null,
): AutoStateSummary {
  const freeGb = freeBytes == null ? null : freeBytes / 1_000_000_000;
  const ticks = auto ? Math.min(status?.low_ticks ?? 0, auto.low_ticks_required) : 0;
  const checks = auto
    ? `${ticks} of ${auto.low_ticks_required} low checks (${AUTO_CHECK_SECONDS} s apart)`
    : "No policy loaded";

  if (!auto?.enabled) {
    return {
      tone: "neutral",
      label: "Disabled",
      title: "Auto cleanup is off",
      detail: "Turn it on in Settings → Auto cleanup to allow low-storage passes.",
    };
  }
  if (status?.monitoring_off) {
    return {
      tone: "warning",
      label: "Blocked",
      title: "Monitoring is off",
      detail: "Turn on Monitoring in Settings → General.",
    };
  }
  if (dryRun) {
    return {
      tone: "warning",
      label: "Simulated",
      title: "Dry-run is on in Cleanup settings",
      detail: "Passes are simulated until you turn dry-run off.",
    };
  }
  if (status?.running) {
    return {
      tone: "info",
      label: "Running",
      title: "A cleanup pass is in progress",
      detail: "Triggers are paused until it finishes.",
    };
  }
  const now = Math.floor(Date.now() / 1000);
  if (status && status.next_eligible_unix > now) {
    const hours = Math.ceil((status.next_eligible_unix - now) / 3600);
    return {
      tone: "warning",
      label: "Cooling down",
      title: `Next pass in about ${hours} h`,
      detail: checks,
    };
  }
  if (freeGb == null) {
    return {
      tone: "neutral",
      label: "Unknown",
      title: "Free storage is unavailable",
      detail: "The trigger cannot be evaluated right now.",
    };
  }
  if (freeGb > auto.threshold_gb) {
    return {
      tone: "neutral",
      label: "Armed",
      title: `Fires when free storage reaches ${auto.threshold_gb} GB`,
      detail: `${freeGb.toFixed(1)} GB free · ${checks}`,
    };
  }
  if (ticks < auto.low_ticks_required) {
    return {
      tone: "success",
      label: "Armed",
      title: "Below the trigger",
      detail: `${freeGb.toFixed(1)} GB free · ${checks}`,
    };
  }
  return {
    tone: "success",
    label: "Ready",
    title: "Trigger met",
    detail: `${freeGb.toFixed(1)} GB free · a pass can start on the next check`,
  };
}
