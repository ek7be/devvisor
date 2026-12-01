import type { ActionSpec, ActivityEvent, CommandOutput, Item, MetricSample } from "../types";
import {
  Button,
  Chip,
  Output,
  Panel,
  SectionHeader,
  StatusDot,
  TimelineRow,
  relativeTime,
} from "./ui";
import { ActionGlyph, glyphFor } from "./ActionGlyph";
import { ItemFields } from "./ItemFields";
import { itemProjectKey } from "../utils/projectMeta";
import type { ProjectMeta } from "../types";

/** Read-only detail pane for the wide window: the same inventory data and
 *  primitives as the expanded row, plus the recent session timeline. Actions
 *  still go through App's confirmation path. */
export function DetachedDetail({
  item,
  output,
  history,
  projects,
  related = [],
  dependencyEdges = [],
  activity,
  onAction,
}: {
  item: Item | null;
  output: CommandOutput | null;
  history: MetricSample[];
  projects: Record<string, ProjectMeta>;
  /** Resolved relation labels, so the pane shows everything an expanded row does. */
  related?: string[];
  dependencyEdges?: string[];
  activity: ActivityEvent[];
  onAction: (item: Item, action: ActionSpec) => void;
}) {
  if (!item) {
    return (
      <Panel>
        <SectionHeader title="Details" />
        <p className="ui-empty">Select a row to see its details here.</p>
      </Panel>
    );
  }
  const key = itemProjectKey(item);
  const meta = key ? projects[key] : undefined;
  return (
    <>
      <Panel>
        <div className="ui-detached-heading">
          <StatusDot status={item.status} />
          <div>
            <h2>{meta?.label || item.title}</h2>
            <p>{item.subtitle}</p>
          </div>
        </div>
        <ItemFields
          item={item}
          related={related}
          dependencyEdges={dependencyEdges}
          metaNote={meta?.note}
          history={history}
        />
        {output && (
          <Output title={output.title} command={output.command} lines={output.lines} timedOut={output.timed_out} />
        )}
        <div className="ui-actions ui-actions--start">
          {item.actions.map((action) => (
            <Button
              key={action.id}
              size="sm"
              variant={action.destructive ? "danger" : "primary"}
              icon={<ActionGlyph name={glyphFor(action)} />}
              onClick={() => onAction(item, action)}
            >
              {action.label}
            </Button>
          ))}
        </div>
      </Panel>
      {activity.length > 0 && (
        <Panel>
          <SectionHeader title="Recent activity" />
          {activity.slice(-8).map((event) => (
            <TimelineRow
              key={event.id}
              event={event}
              time={relativeTime(event.at_unix, Math.floor(Date.now() / 1000))}
              detail={event.detail}
            />
          ))}
        </Panel>
      )}
      <p className="ui-note ui-detached-hint">
        <Chip>⌘K</Chip> searches actions · <Chip>1/2/3</Chip> switch views
      </p>
    </>
  );
}
