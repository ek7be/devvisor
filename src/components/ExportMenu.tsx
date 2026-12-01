import { Button } from "./ui";
import type { ExportFormat } from "../utils/export";

const FORMATS: Array<{ format: ExportFormat; label: string }> = [
  { format: "json", label: "JSON" },
  { format: "csv", label: "CSV" },
  { format: "markdown", label: "Markdown" },
];

/** One shared entry point for exports, used in Disk health, Dev environment
 *  and Settings → General. Downloads stay in the browser; nothing is uploaded. */
export function ExportMenu({
  onExport,
  onCopySummary,
}: {
  onExport: (format: ExportFormat) => void;
  onCopySummary: () => void;
}) {
  return (
    <div className="ui-export-menu">
      <span className="ui-export-label">Export</span>
      {FORMATS.map(({ format, label }) => (
        <Button key={format} size="sm" variant="ghost" onClick={() => onExport(format)}>
          {label}
        </Button>
      ))}
      <Button size="sm" variant="ghost" onClick={onCopySummary}>Copy summary</Button>
    </div>
  );
}
