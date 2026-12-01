import { Fragment, useState, type MouseEvent as ReactMouseEvent } from "react";
import type { ActionSpec, CommandOutput, Item, MetricSample, ProjectMeta } from "../types";
import type { LogTailState } from "../hooks/useLogTail";
import { partitionActions } from "../utils/actions";
import { ActionGlyph, glyphFor } from "./ActionGlyph";
import { ItemFields } from "./ItemFields";
import { ItemIcon } from "./ItemIcon";
import { Button, Chip, IconButton, ListRow, Output, StatusDot } from "./ui";

interface Props {
  item: Item;
  onAction: (item: Item, action: ActionSpec) => void;
  /** Titles of connected items, shown as edges when inside a stack. */
  related?: string[];
  /** Labelled dependency edges resolved inside a stack, e.g. "Postgres → db". */
  dependencyEdges?: string[];
  /** Right-click: open the quick-actions menu at the pointer. */
  onContextMenu?: (item: Item, x: number, y: number) => void;
  /** Last `status` / `logs` output for this item, when one was captured. */
  output?: CommandOutput | null;
  /** Recent metric samples; a sparkline appears once there are two or more. */
  history?: MetricSample[];
  /** Expanded state is owned by App so a refresh never collapses a row. */
  expanded?: boolean;
  onToggleExpanded?: () => void;
  /** In the wide surface a row click selects instead of expanding inline. */
  onSelect?: () => void;
  /** Highlights the row whose details are in the wide surface's right pane. */
  selected?: boolean;
  /** UI-only project decoration, keyed by normalised root in Settings. */
  meta?: ProjectMeta | null;
  /** Live tail from streamed `log_chunk` events, when one is active. */
  tail?: LogTailState | null;
  onClearLog?: () => void;
  onStopLog?: () => void;
}

// Chips are addresses only. PIDs and other data live in the expanded details,
// so a bare number chip can never be mistaken for a port.
const CHIP_FIELDS = new Set(["URL", "Port"]);

// Stopped containers stay in the inventory with a red status dot; dim their
// text so the live services still read first, but keep the dot at full color.
const STOPPED_STATUSES = new Set(["exited", "dead", "created", "removing"]);

/** Both `127.0.0.1:3001` and `5434` are local ports; show only `:3001`. */
function portChip(value: string): { label: string; title: string } {
  const address = value.includes(":") ? value : `127.0.0.1:${value}`;
  return { label: `:${address.split(":").pop() ?? value}`, title: `http://${address}` };
}

export function ItemRow({
  item,
  onAction,
  related = [],
  dependencyEdges = [],
  onContextMenu,
  output,
  history,
  expanded: controlledExpanded,
  onToggleExpanded,
  onSelect,
  selected = false,
  meta,
  tail,
  onClearLog,
  onStopLog,
}: Props) {
  const [localExpanded, setLocalExpanded] = useState(false);
  const expanded = controlledExpanded ?? localExpanded;
  const selects = Boolean(onSelect);
  const toggle = () => {
    if (onToggleExpanded) onToggleExpanded();
    else setLocalExpanded((value) => !value);
  };
  const handleContextMenu = (event: ReactMouseEvent<HTMLDivElement>) => {
    if (!onContextMenu || item.actions.length === 0) return;
    event.preventDefault();
    onContextMenu(item, event.clientX, event.clientY);
  };
  const primary = item.fields.filter((field) => CHIP_FIELDS.has(field.label));
  const { primary: primaryAction, others: otherActions, firstDestructive } = partitionActions(item.actions);
  const stopped = STOPPED_STATUSES.has(item.status);
  const rowClass = `${item.status === "unavailable" ? "is-muted " : ""}${stopped ? "is-stopped" : ""}`.trim();
  const detailsId = `item-details-${item.id.replace(/[^A-Za-z0-9_-]/g, "-")}`;

  return (
    <ListRow className={rowClass} selected={selected}>
      <div onContextMenu={handleContextMenu}>
        <button
          className="ui-row-main"
          onClick={selects ? onSelect : toggle}
          aria-expanded={selects ? undefined : expanded}
          aria-controls={selects ? undefined : detailsId}
          aria-current={selected ? "true" : undefined}
        >
          <ItemIcon item={item} />
          <span className="ui-row-identity">
            <span className="ui-row-title">
              {meta?.color && (
                <span
                  className={`ui-project-dot project-${meta.color}`}
                  role="img"
                  aria-label={`Project colour: ${meta.color}`}
                />
              )}
              {meta?.pinned && <span className="ui-pin-badge" aria-label="Pinned">★</span>}
              {meta?.label || item.title}
            </span>
            <span className="ui-row-subtitle">
              {meta?.label ? `${item.title} · ${item.subtitle}` : item.subtitle}
            </span>
          </span>
          <span className="ui-row-chips">
            {primary.slice(0, 2).map((field) => {
              const port = field.kind === "port" ? portChip(field.value) : null;
              return (
                <Chip key={field.label} title={port?.title}>
                  {port?.label ?? field.value}
                </Chip>
              );
            })}
          </span>
          <StatusDot status={item.status} />
          <span className="ui-row-chevron" aria-hidden="true">{!selects && expanded ? "⌄" : "›"}</span>
        </button>

        {expanded && !selects && (
          <div className="ui-details" id={detailsId}>
            <ItemFields
              item={item}
              related={related}
              dependencyEdges={dependencyEdges}
              metaNote={meta?.note}
              history={history}
            />
            {(output || tail) && (
              <Output
                title={tail ? `${output?.title ?? "Output"} · live` : output!.title}
                command={output?.command ?? ""}
                lines={tail?.lines.length ? tail.lines : output?.lines ?? []}
                timedOut={output?.timed_out}
                live={tail?.live}
                onCopy={() => void navigator.clipboard?.writeText(
                  (tail?.lines.length ? tail.lines : output?.lines ?? []).join("\n"),
                )}
                onClear={onClearLog}
                onStop={tail?.live ? onStopLog : undefined}
              />
            )}
            <div className="ui-actions ui-actions--start">
              {primaryAction && (
                <Button variant="primary" onClick={() => onAction(item, primaryAction)} icon={<ActionGlyph name={glyphFor(primaryAction)} />}>
                  {primaryAction.label}
                </Button>
              )}
              {otherActions.map((action, index) => (
                <Fragment key={action.id}>
                  {index === firstDestructive && firstDestructive > 0 && (
                    <span className="ui-divider-vertical" aria-hidden="true" />
                  )}
                  <IconButton
                    label={action.label}
                    variant={action.destructive ? "danger" : "default"}
                    onClick={() => onAction(item, action)}
                  >
                    <ActionGlyph name={glyphFor(action)} />
                  </IconButton>
                </Fragment>
              ))}
            </div>
          </div>
        )}
      </div>
    </ListRow>
  );
}
