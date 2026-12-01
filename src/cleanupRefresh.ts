import type { View } from "./components/Header";

/**
 * Cached cleanup plans that must be refreshed for a view.
 *
 * The Cleanup page hosts both the dev-environment panel and the container
 * panel, so it needs the `full` plan (dev targets) and the `docker` plan
 * (engine estimates). Every other view only reads the cheap engine plan.
 *
 * Requesting both is safe: the backend tracks refresh generations per scope,
 * so one never cancels the other.
 */
export function refreshScopesForView(
  view: View,
  monitoringEnabled = true,
): ("docker" | "full")[] {
  // A switched-off monitor must not schedule engine scans even for the cheap
  // background refresh fired when other views are opened.
  if (!monitoringEnabled) return view === "cleanup" ? ["full"] : [];
  return view === "cleanup" ? ["full", "docker"] : ["docker"];
}
