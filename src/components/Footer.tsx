import { FiAlertTriangle } from "react-icons/fi";
import { formatBytes, memorySeverity, percent, severityLabel, storageSeverity } from "../format";
import type { SystemMetrics } from "../types";

export function Footer({
  system,
  onMemory,
  onStorage,
  memoryTarget = "container cleanup",
}: {
  system: SystemMetrics | null;
  onMemory: () => void;
  onStorage: () => void;
  /** Where the memory readout leads; changes when containers are switched off. */
  memoryTarget?: string;
}) {
  const memoryPct = system ? percent(system.memory_used_bytes, system.memory_total_bytes) : 0;
  const memorySev = system ? memorySeverity(system) : "ok";
  const storageSev = system ? storageSeverity(system) : "ok";
  const memoryDetail = system?.available
    ? `Memory: ${formatBytes(system.memory_used_bytes)} / ${formatBytes(system.memory_total_bytes)} used (${memoryPct.toFixed(0)}%) · ${formatBytes(system.memory_free_bytes)} available · ${severityLabel[memorySev]}\nOpen ${memoryTarget}.`
    : null;
  const storageDetail = system?.available
    ? `Storage: ${formatBytes(system.disk_free_bytes)} free of ${formatBytes(system.disk_total_bytes)} · ${severityLabel[storageSev]}\nOpen disk health.`
    : null;

  return (
    <footer className="ui-footer">
      <div className="ui-readouts">
        {memoryDetail && (
          <button
            type="button"
            data-system-readout
            className={`ui-readout ${memorySev}`}
            title={memoryDetail}
            aria-label={memoryDetail}
            onClick={onMemory}
          >
            {memorySev !== "ok" && <FiAlertTriangle aria-hidden="true" />}
            {memoryPct.toFixed(0)}% mem
          </button>
        )}
        {storageDetail && (
          <button
            type="button"
            data-system-readout
            className={`ui-readout ${storageSev}`}
            title={storageDetail}
            aria-label={storageDetail}
            onClick={onStorage}
          >
            {storageSev !== "ok" && <FiAlertTriangle aria-hidden="true" />}
            {formatBytes(system!.disk_free_bytes)} free
          </button>
        )}
      </div>
    </footer>
  );
}
