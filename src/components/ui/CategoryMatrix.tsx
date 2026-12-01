import { useHint } from "./Hint";

/** One state per cell: a live switch, a fixed "always included" marker, or a
 *  high-risk cell the automatic sweeper is never allowed to touch. */
export type MatrixState = boolean | "always" | "blocked";

export interface CategoryMatrixRow {
  id: string;
  label: string;
  note?: string;
  /** Longer explanation revealed by hovering the row. */
  hintText?: string;
  manual: MatrixState;
  auto: MatrixState;
}

type MatrixChange = (rowId: string, mode: "manual" | "auto", checked: boolean) => void;

function MatrixCell({
  label,
  state,
  onToggle,
}: {
  label: string;
  state: MatrixState;
  onToggle?: (checked: boolean) => void;
}) {
  if (state === "blocked") {
    return (
      <span
        className="ui-matrix__blocked"
        role="img"
        aria-label={`${label} — never removed automatically`}
      >
        —
      </span>
    );
  }
  if (state === "always") {
    return (
      <span
        className="ui-matrix__fixed"
        role="img"
        aria-label={`${label} — always included`}
      >
        ✓
      </span>
    );
  }
  return (
    <button
      type="button"
      className="ui-matrix__check"
      aria-label={label}
      aria-pressed={state}
      onClick={() => onToggle?.(!state)}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d="m3.5 8.5 3 3 6-6.5" />
      </svg>
    </button>
  );
}

function MatrixRow({ row, onChange }: { row: CategoryMatrixRow; onChange: MatrixChange }) {
  const tip = useHint<HTMLElement>({ title: row.label, text: row.hintText });
  return (
    <tr {...tip.focusEvents}>
      <th scope="row">
        <strong className="ui-hint-title" ref={tip.ref} {...tip.hoverEvents}>
          {row.label}
          {tip.tooltip}
        </strong>
        {row.note && <small className="ui-matrix__note">{row.note}</small>}
      </th>
      <td>
        <MatrixCell
          label={`${row.label} — manual sweep`}
          state={row.manual}
          onToggle={(checked) => onChange(row.id, "manual", checked)}
        />
      </td>
      <td>
        <MatrixCell
          label={`${row.label} — automatic cleanup`}
          state={row.auto}
          onToggle={(checked) => onChange(row.id, "auto", checked)}
        />
      </td>
    </tr>
  );
}

/** What each cleanup mode may remove, side by side. The manual column maps to
 *  `CleanupConfig.enabled`, the auto column to `AutoCleanupConfig.allowed_categories`;
 *  high-risk categories are shown as blocked for unattended cleanup. */
export function CategoryMatrix({ rows, onChange }: { rows: CategoryMatrixRow[]; onChange: MatrixChange }) {
  return (
    <table className="ui-matrix">
      <thead>
        <tr>
          <th scope="col">Category</th>
          <th scope="col">Manual</th>
          <th scope="col">Auto</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => (
          <MatrixRow key={row.id} row={row} onChange={onChange} />
        ))}
      </tbody>
    </table>
  );
}
