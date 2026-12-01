import { useMemo, useState } from "react";
import {
  ACTIVITY_KINDS,
  type ActionResult,
  type ActivityEvent,
  type ActionSpec,
  type ConfirmRequest,
  type Item,
  type SocketView,
} from "../types";
import { ConfirmContent } from "./ConfirmContent";
import {
  ActivityTimeline,
  groupByDay,
  Badge,
  Button,
  Empty,
  Panel,
  relativeTime,
  SearchableList,
  SectionHeader,
  TimelineRow,
} from "./ui";

interface Props {
  activeSection: string;
  activity: ActivityEvent[];
  sockets: SocketView[];
  portsBusy: boolean;
  onClear: () => void;
  onRefreshPorts: () => void;
  onStopPid: (pid: number) => Promise<ActionResult | undefined>;
  /** When a port belongs to an inventory item, its own stop action is used. */
  items: Item[];
  onItemAction: (item: Item, action: ActionSpec) => void;
  show: (message: string) => void;
}

interface Confirmation extends ConfirmRequest {
  kind: "clear" | "stop";
  pid?: number;
  port?: number;
}

const KIND_LABELS: Record<string, string> = {
  [ACTIVITY_KINDS.HEALTH]: "Health",
  [ACTIVITY_KINDS.THRESHOLD]: "Thresholds",
  [ACTIVITY_KINDS.SERVER_STARTED]: "Started",
  [ACTIVITY_KINDS.SERVER_STOPPED]: "Stopped",
  [ACTIVITY_KINDS.ORPHAN]: "Orphans",
  [ACTIVITY_KINDS.CUSTOM_ACTION]: "Custom",
  [ACTIVITY_KINDS.START_FAILED]: "Start failed",
  [ACTIVITY_KINDS.ADAPTER_ERROR]: "Adapters",
};

function toneFor(event: ActivityEvent): "success" | "warning" | "danger" | "info" | "neutral" {
  if (event.kind === ACTIVITY_KINDS.ORPHAN || event.kind === ACTIVITY_KINDS.ADAPTER_ERROR) return "warning";
  if (event.kind === ACTIVITY_KINDS.START_FAILED) return "danger";
  if (event.kind === ACTIVITY_KINDS.SERVER_STARTED
    || (event.kind === ACTIVITY_KINDS.HEALTH && event.detail.includes("→ healthy"))) return "success";
  if (event.kind === ACTIVITY_KINDS.HEALTH && event.detail.includes("→ unhealthy")) return "danger";
  return "info";
}

function dayLabel(atUnix: number): string {
  return new Date(atUnix * 1000).toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
    year: "numeric",
  });
}

const syntheticItem = (title: string, subtitle: string): Item => ({
  id: "port-action",
  source: "port",
  kind: "system",
  title,
  subtitle,
  icon: "generic",
  icon_data: null,
  status: "system",
  fields: [],
  actions: [],
  relations: { group: null, group_label: null, ports: [], links: [], dependencies: [] },
  child_pids: [],
});

const destructive = (label: string, message: string): ActionSpec => ({
  id: "confirm",
  label,
  icon: null,
  destructive: true,
  needs_confirm: true,
  confirm_message: message,
});

/** The fourth view: a session timeline and a read-only port explorer with a
 *  safety-validated stop-by-port fallback. */
export function ActivityView({
  activeSection,
  activity,
  sockets,
  portsBusy,
  onClear,
  onRefreshPorts,
  onStopPid,
  items,
  onItemAction,
  show,
}: Props) {
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState("all");
  const [portQuery, setPortQuery] = useState("");
  const [portSort, setPortSort] = useState("port");
  const [confirmation, setConfirmation] = useState<Confirmation | null>(null);

  const kinds = useMemo(() => {
    const present = new Set(activity.map((event) => event.kind));
    return Object.values(ACTIVITY_KINDS)
      .filter((id) => present.has(id))
      .map((id) => ({ id, label: KIND_LABELS[id] ?? id }));
  }, [activity]);

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return activity.filter((event) => {
      if (kind !== "all" && event.kind !== kind) return false;
      if (!needle) return true;
      return `${event.title} ${event.detail} ${event.kind}`.toLowerCase().includes(needle);
    });
  }, [activity, query, kind]);

  const conflictPorts = useMemo(() => {
    const byPort = new Map<number, Set<number>>();
    for (const socket of sockets) {
      const pids = byPort.get(socket.port) ?? new Set<number>();
      pids.add(socket.pid);
      byPort.set(socket.port, pids);
    }
    return new Set([...byPort].filter(([, pids]) => pids.size > 1).map(([port]) => port));
  }, [sockets]);

  const sortedSockets = useMemo(() => {
    const needle = portQuery.trim().toLowerCase();
    const rows = sockets.filter((socket) =>
      !needle || `${socket.port} ${socket.addr} ${socket.owner} ${socket.kind}`.toLowerCase().includes(needle),
    );
    const by = (a: SocketView, b: SocketView) =>
      portSort === "pid" ? a.pid - b.pid : portSort === "owner" ? a.owner.localeCompare(b.owner) : a.port - b.port;
    return [...rows].sort((a, b) => by(a, b) || a.pid - b.pid);
  }, [sockets, portQuery, portSort]);

  const exportJson = () => {
    const blob = new Blob([JSON.stringify(activity, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.href = url;
    link.download = "devvisor-activity.json";
    link.click();
    URL.revokeObjectURL(url);
    show("Activity exported as JSON");
  };

  const confirm = () => {
    if (!confirmation) return;
    const pending = confirmation;
    setConfirmation(null);
    if (pending.kind === "clear") {
      onClear();
      return;
    }
    if (pending.pid === undefined) return;
    // Resolve a known item first so the normal row action (with its own
    // validation and activity trail) is preferred over the PID fallback.
    const match = items.find((item) =>
      item.fields.some((field) => {
        if (field.kind !== "port") return false;
        return Number(field.value.split(":").pop()) === pending.port;
      }),
    );
    const stopAction = match?.actions.find((action) => action.id === "stop" || action.id === "force-stop");
    if (match && stopAction) onItemAction(match, stopAction);
    else void onStopPid(pending.pid);
  };

  return (
    <>
      {activeSection === "timeline" ? (
        <Panel>
          <SectionHeader title="Session timeline" />
          <SearchableList
            items={filtered}
            query={query}
            onQueryChange={setQuery}
            categories={kinds}
            activeCategory={kind}
            onCategoryChange={setKind}
            searchPlaceholder="Filter activity…"
            empty="No entries match this filter."
          >
            {(events) => (
              <ActivityTimeline
                days={groupByDay(events, dayLabel)}
                renderEvent={(event) => (
                  <TimelineRow
                    event={event}
                    time={relativeTime(event.at_unix, Math.floor(Date.now() / 1000))}
                    detail={event.detail}
                    tone={toneFor(event)}
                  />
                )}
              />
            )}
          </SearchableList>
          <div className="ui-activity-actions">
            <Button onClick={exportJson} disabled={activity.length === 0}>Export JSON</Button>
            <Button
              variant="danger"
              onClick={() =>
                setConfirmation({
                  item: syntheticItem("Local activity history", "activity.jsonl"),
                  action: destructive("Clear local history", "Remove every activity entry stored on this computer? This cannot be undone."),
                  kind: "clear",
                })
              }
              disabled={activity.length === 0}
            >
              Clear local history…
            </Button>
          </div>
        </Panel>
      ) : (
        <Panel>
          <SectionHeader title="Listening ports" />
          <div className="ui-activity-actions">
            <Button onClick={onRefreshPorts} disabled={portsBusy}>
              {portsBusy ? "Refreshing…" : "Refresh ports"}
            </Button>
          </div>
          <div aria-busy={portsBusy}>
            <SearchableList
              items={sortedSockets}
              query={portQuery}
              onQueryChange={setPortQuery}
              sorts={[
                { id: "port", label: "Port" },
                { id: "pid", label: "PID" },
                { id: "owner", label: "Owner" },
              ]}
              activeSort={portSort}
              onSortChange={setPortSort}
              searchPlaceholder="Filter ports…"
              empty="No listening sockets are available."
            >
              {(rows) => (
                <table className="ui-ports-table">
                  <thead>
                    <tr>
                      <th>Port</th>
                      <th>Address</th>
                      <th>Owner</th>
                      <th>Framework</th>
                      <th aria-label="Action"> </th>
                    </tr>
                  </thead>
                  <tbody>
                    {rows.map((socket) => (
                      <tr key={`${socket.port}-${socket.pid}`}>
                        <td>
                          {socket.port}
                          {conflictPorts.has(socket.port) && (
                            <Badge tone="warning">conflict</Badge>
                          )}
                        </td>
                        <td>{socket.addr}</td>
                        <td>{socket.owner}</td>
                        <td>{socket.kind}</td>
                        <td>
                          <Button
                            size="sm"
                            variant="danger"
                            onClick={() =>
                              setConfirmation({
                                item: syntheticItem(`Port ${socket.port}`, `${socket.kind} · PID ${socket.pid}`),
                                action: destructive("Stop by port…", `Stop PID ${socket.pid}, revalidating its command line, start time, allowlist and owner before signalling?`),
                                kind: "stop",
                                pid: socket.pid,
                                port: socket.port,
                              })
                            }
                          >
                            Stop
                          </Button>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              )}
            </SearchableList>
          </div>
          {!portsBusy && sockets.length === 0 && (
            <Empty>Ports are hidden while Monitoring is off.</Empty>
          )}
        </Panel>
      )}

      {confirmation && (
        <div
          className="ui-confirm ui-confirm--inline"
          role="dialog"
          aria-modal="false"
          aria-label={confirmation.action.label}
        >
          <ConfirmContent
            {...confirmation}
            busy={portsBusy}
            onCancel={() => setConfirmation(null)}
            onConfirm={() => confirm()}
          />
        </div>
      )}
    </>
  );
}

