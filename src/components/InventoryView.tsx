import type {
  ActionSpec,
  ActivityEvent,
  CommandOutput,
  Inventory,
  Item,
  MetricSample,
  ProjectMeta,
} from "../types";
import type { LogTailState } from "../hooks/useLogTail";
import { itemProjectKey } from "../utils/projectMeta";
import { relatedTitles } from "../utils/relations";
import { ItemRow } from "./ItemRow";
import { Empty, Panel, relativeTime, SectionHeader, TimelineRow } from "./ui";
import { Stack, type StackTarget } from "./Stack";
import type { StackView } from "../hooks/useInventory";

interface Props {
  stacks: StackView[];
  ungroupedServers: Item[];
  ungroupedContainers: Item[];
  inventory: Inventory | null;
  monitoringEnabled: boolean;
  titleById: Map<string, string>;
  outputById: Record<string, CommandOutput>;
  historyById: Record<string, MetricSample[]>;
  expandedById: Record<string, boolean>;
  onToggleExpanded?: (id: string) => void;
  /** Wide surface only: the selected row and its select callback. */
  selectedId?: string | null;
  onSelectItem?: (id: string) => void;
  recentActivity: ActivityEvent[];
  onAction: (item: Item, action: ActionSpec) => void;
  onContextMenu: (item: Item, x: number, y: number) => void;
  onStackContextMenu: (stack: StackTarget, x: number, y: number) => void;
  projects?: Record<string, ProjectMeta>;
  tails?: Record<string, LogTailState>;
  onClearLog?: (id: string) => void;
  onStopLog?: (id: string) => void;
}

/** The Home column: stacks, dev servers, containers and pods, each in its
 *  own flat panel. All rows share ItemRow; only their grouping differs. */
export function InventoryView({
  stacks,
  ungroupedServers,
  ungroupedContainers,
  inventory,
  monitoringEnabled,
  titleById,
  outputById,
  historyById,
  expandedById,
  onToggleExpanded,
  selectedId = null,
  onSelectItem,
  recentActivity,
  onAction,
  onContextMenu,
  onStackContextMenu,
  projects = {},
  tails = {},
  onClearLog,
  onStopLog,
}: Props) {
  const pods = (inventory?.items ?? []).filter((item) => item.kind === "pod");
  const pinned = (inventory?.items ?? []).filter((item) => {
    const key = itemProjectKey(item);
    return Boolean(key && projects[key]?.pinned);
  });
  const row = (item: Item) => {
    const key = itemProjectKey(item);
    return (
      <ItemRow
        key={item.id}
        item={item}
        onAction={onAction}
        onContextMenu={onContextMenu}
        output={outputById[item.id]}
        history={historyById[item.id]}
        expanded={expandedById[item.id]}
        onToggleExpanded={onToggleExpanded ? () => onToggleExpanded(item.id) : undefined}
        onSelect={onSelectItem ? () => onSelectItem(item.id) : undefined}
        selected={selectedId === item.id}
        related={relatedTitles(item, titleById)}
        meta={(key && projects[key]) || null}
        tail={tails[item.id]}
        onClearLog={onClearLog ? () => onClearLog(item.id) : undefined}
        onStopLog={onStopLog ? () => onStopLog(item.id) : undefined}
      />
    );
  };

  return (
    <>
      {pinned.length > 0 && (
        <Panel>
          <SectionHeader title="Pinned" />
          {pinned.map(row)}
        </Panel>
      )}

      {stacks.length > 0 && (
        <Panel>
          <SectionHeader title="Stacks" />
          {stacks.map((stack) => (
            <Stack
              key={stack.id}
              label={stack.label}
              items={stack.items}
              titleById={titleById}
              historyById={historyById}
              expandedById={expandedById}
              onToggleExpanded={onToggleExpanded}
              selectedId={selectedId}
              onSelectItem={onSelectItem}
              onAction={onAction}
              onContextMenu={onContextMenu}
              onStackContextMenu={onStackContextMenu}
              outputById={outputById}
              projects={projects}
              tails={tails}
              onClearLog={onClearLog}
              onStopLog={onStopLog}
            />
          ))}
        </Panel>
      )}

      {ungroupedServers.length > 0 && (
        <Panel>
          <SectionHeader title="Dev servers" />
          {ungroupedServers.map(row)}
        </Panel>
      )}

      {monitoringEnabled && pods.length > 0 && (
        <Panel>
          <SectionHeader title="Pods" />
          {pods.map(row)}
        </Panel>
      )}

      {monitoringEnabled &&
      ((inventory && !inventory.docker_available) || ungroupedContainers.length > 0) ? (
        <Panel>
          <SectionHeader title="Containers" />
          {inventory && !inventory.docker_available ? (
            <Empty>{inventory.docker_message ?? "No container engine available"}</Empty>
          ) : (
            ungroupedContainers.map(row)
          )}
        </Panel>
      ) : null}

      {recentActivity.length > 0 && (
        <details className="ui-recent-activity">
          <summary>Recent activity</summary>
          {recentActivity.slice(-5).map((event) => (
            <TimelineRow
              key={event.id}
              event={event}
              time={relativeTime(event.at_unix, Math.floor(Date.now() / 1000))}
              detail={event.detail}
            />
          ))}
        </details>
      )}
    </>
  );
}
