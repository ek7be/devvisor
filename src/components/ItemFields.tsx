import type { Item, MetricSample } from "../types";
import { Sparkline } from "./ui";

interface Props {
  item: Item;
  /** Titles of linked items. */
  related?: string[];
  /** Labelled dependency edges resolved from ports. */
  dependencyEdges?: string[];
  /** UI-only project note, when one is configured in Settings. */
  metaNote?: string | null;
  /** Recent metric samples; a sparkline appears once there are two or more. */
  history?: MetricSample[];
}

/** The labelled field list shared by an expanded row and the wide detail pane.
 *  One source of truth keeps the two surfaces from drifting apart. */
export function ItemFields({
  item,
  related = [],
  dependencyEdges = [],
  metaNote,
  history = [],
}: Props) {
  const dependencies = item.relations?.dependencies ?? [];
  return (
    <dl className="ui-field-list">
      {item.fields.map((field) => (
        <div className="ui-field-row" key={`${field.label}-${field.value}`}>
          <dt>{field.label}</dt>
          <dd className={`value-${field.kind}`}>{field.value}</dd>
        </div>
      ))}
      {related.length > 0 && (
        <div className="ui-field-row">
          <dt>Linked to</dt>
          <dd>{related.join(", ")}</dd>
        </div>
      )}
      {dependencies.length > 0 && (
        <div className="ui-field-row">
          <dt>Depends on</dt>
          <dd>
            {dependencies
              .map((dependency) => dependency.label ?? `Port ${dependency.port}`)
              .join(", ")}
          </dd>
        </div>
      )}
      {dependencyEdges.length > 0 && (
        <div className="ui-field-row">
          <dt>Stack edges</dt>
          <dd className="ui-dependency-edge">{dependencyEdges.join(", ")}</dd>
        </div>
      )}
      {(item.child_pids ?? []).length > 0 && (
        <div className="ui-field-row">
          <dt>Child PIDs</dt>
          <dd className="ui-pid-chips">
            {item.child_pids.map((pid) => (
              <button
                key={pid}
                type="button"
                className="ui-chip"
                title={`Copy PID ${pid}`}
                aria-label={`Copy child PID ${pid}`}
                onClick={() => void navigator.clipboard?.writeText(String(pid))}
              >
                {pid}
              </button>
            ))}
          </dd>
        </div>
      )}
      {metaNote && (
        <div className="ui-field-row">
          <dt>Note</dt>
          <dd>{metaNote}</dd>
        </div>
      )}
      {history.length >= 2 && (
        <div className="ui-field-row">
          <dt>Trend</dt>
          <dd><Sparkline samples={history} /></dd>
        </div>
      )}
    </dl>
  );
}
