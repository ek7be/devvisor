import type { CleanupProgress } from "../../types";
import { ProgressBar } from "./List";

/** The live freshness readout of a cleanup estimate. The dev-environment
 *  section uses one compact status line; the engine section stacks its notes. */
export function PlanStatus({
  refreshing,
  refreshedAt,
  scanProgress,
  variant = "inline",
}: {
  refreshing: boolean;
  refreshedAt: number;
  scanProgress?: CleanupProgress | null;
  variant?: "inline" | "stacked";
}) {
  const updated =
    refreshedAt > 0 ? `Updated ${new Date(refreshedAt * 1000).toLocaleTimeString()}` : null;

  if (variant === "stacked") {
    return (
      <div aria-busy={refreshing}>
        {refreshing && <p className="ui-note">Updating estimate…</p>}
        {!refreshing && updated && <p className="ui-note">{updated}</p>}
      </div>
    );
  }

  return (
    <>
      <div className="ui-status-line" aria-busy={refreshing}>
        {refreshing && <span className="ui-note">Updating estimate…</span>}
        {!refreshing && updated && <span className="ui-note">{updated}</span>}
        {scanProgress && (
          <span className="ui-note">Scanning {scanProgress.current}/{scanProgress.total}</span>
        )}
      </div>
      {scanProgress && <ProgressBar value={scanProgress.current} max={scanProgress.total} slim />}
    </>
  );
}
