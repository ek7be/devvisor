import { type MouseEvent as ReactMouseEvent } from "react";
import type { ActionSpec, CommandOutput, Item, ProjectMeta, StackTarget } from "../types";
import type { LogTailState } from "../hooks/useLogTail";
import { itemProjectKey } from "../utils/projectMeta";
import { dependencyEdges as dependencyEdgesFor, portTitles, relatedTitles } from "../utils/relations";
import { ItemRow } from "./ItemRow";

export type { StackTarget };

interface Props {
  label: string;
  items: Item[];
  titleById: Map<string, string>;
  onAction: (item: Item, action: ActionSpec) => void;
  onContextMenu?: (item: Item, x: number, y: number) => void;
  onStackContextMenu?: (stack: StackTarget, x: number, y: number) => void;
  outputById?: Record<string, CommandOutput>;
  historyById?: Record<string, import("../types").MetricSample[]>;
  expandedById?: Record<string, boolean>;
  onToggleExpanded?: (id: string) => void;
  selectedId?: string | null;
  onSelectItem?: (id: string) => void;
  projects?: Record<string, ProjectMeta>;
  tails?: Record<string, LogTailState>;
  onClearLog?: (id: string) => void;
  onStopLog?: (id: string) => void;
}

/** A detected stack: a server and its containers, with edges between them. */
export function Stack({
  label,
  items,
  titleById,
  onAction,
  onContextMenu,
  onStackContextMenu,
  outputById,
  historyById,
  expandedById,
  onToggleExpanded,
  selectedId = null,
  onSelectItem,
  projects = {},
  tails = {},
  onClearLog,
  onStopLog,
}: Props) {
  const services = items.filter((item) => item.kind !== "system").length;
  const isPinned = (item: Item) => {
    const key = itemProjectKey(item);
    return Boolean(key && projects[key]?.pinned);
  };
  // A dependency is only an edge when its port belongs to another row in this
  // same stack. No DNS or new socket lookup is involved.
  const portToTitle = portTitles(items);

  const handleStackContextMenu = (event: ReactMouseEvent<HTMLDivElement>) => {
    if (!onStackContextMenu) return;
    event.preventDefault();
    onStackContextMenu({ label, items }, event.clientX, event.clientY);
  };

  return (
    <div className="ui-stack">
      <div className="ui-stack-header" onContextMenu={handleStackContextMenu}>
        <span className="ui-stack-icon" role="img" aria-label="Stack" title="Stack">
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="m12.83 2.18 8.58 3.9a1 1 0 0 1 0 1.83l-8.58 3.9a2 2 0 0 1-1.66 0l-8.58-3.9a1 1 0 0 1 0-1.83l8.58-3.9a2 2 0 0 1 1.66 0Z" />
            <path d="m2.6 12 8.58 3.9a2 2 0 0 0 1.66 0L21.4 12" />
            <path d="m2.6 16.1 8.58 3.9a2 2 0 0 0 1.66 0l8.58-3.9" />
          </svg>
        </span>
        <span className="ui-stack-label">{label}</span>
        <span className="ui-stack-count">{services} services</span>
      </div>
      {[...items]
        .sort((a, b) => Number(isPinned(b)) - Number(isPinned(a)))
        .map((item) => {
        const related = relatedTitles(item, titleById);
        const dependencyEdges = dependencyEdgesFor(item, portToTitle);
        return (
          <ItemRow
            key={item.id}
            item={item}
            related={related}
            dependencyEdges={dependencyEdges}
            history={historyById?.[item.id]}
            expanded={expandedById?.[item.id]}
            onToggleExpanded={onToggleExpanded ? () => onToggleExpanded(item.id) : undefined}
            onSelect={onSelectItem ? () => onSelectItem(item.id) : undefined}
            selected={selectedId === item.id}
            onAction={onAction}
            onContextMenu={onContextMenu}
            output={outputById?.[item.id]}
            meta={(itemProjectKey(item) && projects[itemProjectKey(item)!]) || null}
            tail={tails[item.id]}
            onClearLog={onClearLog ? () => onClearLog(item.id) : undefined}
            onStopLog={onStopLog ? () => onStopLog(item.id) : undefined}
          />
        );
      })}
    </div>
  );
}
