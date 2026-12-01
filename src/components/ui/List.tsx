import type { ReactNode } from "react";
import { clamp, formatBytes } from "../../format";

export function List({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <div className={`ui-list ${className}`.trim()}>{children}</div>;
}

/** One row: a hairline separator above every row but the first. */
export function ListRow({
  children,
  className = "",
  title,
  selected = false,
}: {
  children: ReactNode;
  className?: string;
  title?: string;
  selected?: boolean;
}) {
  return (
    <div className={`ui-list-row ${className}${selected ? " is-selected" : ""}`.trim()} title={title}>
      {children}
    </div>
  );
}

/** A flat label/value line for detail readouts inside a disclosure. */
export function LineRow({
  label,
  value,
  title,
  active = false,
  className = "",
  onMouseEnter,
  onMouseLeave,
}: {
  label: ReactNode;
  value: ReactNode;
  title?: string;
  active?: boolean;
  className?: string;
  onMouseEnter?: () => void;
  onMouseLeave?: () => void;
}) {
  const classes = ["ui-line", active ? "is-active" : "", className].filter(Boolean).join(" ");
  return (
    <div className={classes} title={title} onMouseEnter={onMouseEnter} onMouseLeave={onMouseLeave}>
      <span className="ui-row-label">{label}</span>
      <span className="ui-row-value">{value}</span>
    </div>
  );
}

/** One flat label/value row with optional status icon and trailing controls.
 *  Used by both cleanup views so their summaries stay hairline-identical. */
export function SummaryRow({
  label,
  value,
  title,
  warning,
  trailing,
  strongLabel = false,
  valueStrong = false,
  className,
}: {
  label: ReactNode;
  value: ReactNode;
  title?: string;
  warning?: ReactNode;
  trailing?: ReactNode;
  strongLabel?: boolean;
  valueStrong?: boolean;
  className?: string;
}) {
  const Value = valueStrong ? "strong" : "span";
  return (
    <ListRow title={title} className={className}>
      <div className="ui-row-main ui-row-main--static">
        <span className={`ui-row-label${strongLabel ? " strong" : ""}`}>{label}</span>
        <span className="ui-row-trailing">
          {warning}
          <Value className="ui-row-value">{value}</Value>
          {trailing}
        </span>
      </div>
    </ListRow>
  );
}

/** `count · reclaimable bytes` — the value shared by both cleanup views. */
export function ReclaimValue({
  count,
  bytes,
  locale = false,
}: {
  count: number;
  bytes: number;
  locale?: boolean;
}) {
  return (
    <>
      {locale ? count.toLocaleString() : count} · <strong>{formatBytes(bytes)}</strong>
    </>
  );
}

export function Chip({ children, title }: { children: ReactNode; title?: string }) {
  return (
    <span className="ui-chip" title={title}>
      {children}
    </span>
  );
}

const STATUS_LABELS: Record<string, string> = {
  healthy: "Healthy",
  running: "Running",
  unhealthy: "Unhealthy",
  unknown: "Health unknown",
  unsupported: "Health not supported",
  unavailable: "Unavailable",
  exited: "Exited",
  dead: "Dead",
  created: "Created",
  removing: "Removing",
  paused: "Paused",
  restarting: "Restarting",
  system: "System",
};

/** Status dot; the `status-*` colour classes are shared with the original rows.
 *  The accessible name spells out the state instead of reading a raw id. */
export function StatusDot({ status }: { status: string }) {
  const label = STATUS_LABELS[status] ?? status;
  return (
    <span
      className={`ui-status status-${status}`}
      role="img"
      aria-label={label}
      title={label}
    />
  );
}

export function ProgressBar({
  value,
  max = 100,
  slim = false,
}: {
  value: number;
  max?: number;
  slim?: boolean;
}) {
  const pct = max > 0 ? clamp((value / max) * 100, 0, 100) : 0;
  return (
    <div
      className={`ui-progress${slim ? " ui-progress--slim" : ""}`}
      role="progressbar"
      aria-valuenow={Math.round(value)}
      aria-valuemin={0}
      aria-valuemax={Math.round(max)}
    >
      <div className="ui-progress__fill" style={{ width: `${pct}%` }} />
    </div>
  );
}
