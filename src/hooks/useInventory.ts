import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getDiskUsage, getSystemMetrics, listInventory, onInventory, onSystemMetrics } from "../api";
import type {
  Counts,
  DiskUsage,
  Inventory,
  Item,
  ProjectMeta,
  SortPreference,
  SystemMetrics,
} from "../types";
import { itemProjectKey } from "../utils/projectMeta";
import { useTauriEvents } from "./useTauriEvents";

export interface StackView {
  id: string;
  label: string;
  items: Item[];
}

function field(item: Item, label: string): string {
  return item.fields.find((entry) => entry.label === label)?.value ?? "";
}

function sortValue(item: Item, key: SortPreference): string | number {
  switch (key) {
    case "port":
      return Number(field(item, "URL").split(":").pop() ?? field(item, "Port")) || 0;
    case "cpu":
      return Number.parseFloat(field(item, "CPU")) || 0;
    case "memory":
      return Number.parseFloat(field(item, "Memory")) || 0;
    case "project":
    default:
      return item.subtitle.toLowerCase();
  }
}

/** Inventory reads, the transient Docker-unavailable hold, and all Home
 *  filtering/grouping in one place. Views only receive the arranged rows. */
export function useInventory(
  sort: SortPreference,
  monitoringEnabled: boolean,
  projects: Record<string, ProjectMeta> = {},
) {
  const [inventory, setInventory] = useState<Inventory | null>(null);
  const [disk, setDisk] = useState<DiskUsage | null>(null);
  const [system, setSystem] = useState<SystemMetrics | null>(null);
  const [query, setQuery] = useState("");

  // A single transient "Docker unavailable" inventory must not blank the
  // container rows. Hold the last good inventory briefly and discard the bad
  // update if the next poll (or a manual refresh) already recovered.
  const lastGoodInventory = useRef<Inventory | null>(null);
  const unavailableTimer = useRef<number | null>(null);
  const applyInventory = useCallback((next: Inventory) => {
    if (!next.docker_available && lastGoodInventory.current?.docker_available) {
      if (unavailableTimer.current) window.clearTimeout(unavailableTimer.current);
      unavailableTimer.current = window.setTimeout(() => {
        unavailableTimer.current = null;
        lastGoodInventory.current = next;
        setInventory(next);
      }, 700);
      return;
    }
    if (unavailableTimer.current) {
      window.clearTimeout(unavailableTimer.current);
      unavailableTimer.current = null;
    }
    if (next.docker_available) lastGoodInventory.current = next;
    setInventory(next);
  }, []);

  const refresh = useCallback(async () => {
    const [nextInventory, nextDisk, nextSystem] = await Promise.all([
      listInventory(),
      getDiskUsage(),
      getSystemMetrics(),
    ]);
    applyInventory(nextInventory);
    setDisk(nextDisk);
    setSystem(nextSystem);
  }, [applyInventory]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const subscribe = useCallback(
    () => [onInventory(applyInventory), onSystemMetrics(setSystem)],
    [applyInventory],
  );
  useTauriEvents(subscribe);

  useEffect(
    () => () => {
      if (unavailableTimer.current) window.clearTimeout(unavailableTimer.current);
    },
    [],
  );

  const arranged = useMemo(() => {
    // A stale snapshot must never keep rows on Home once monitoring is off.
    const items = monitoringEnabled ? (inventory?.items ?? []) : [];
    const needle = query.trim().toLowerCase();
    const metaFor = (item: Item) => {
      const key = itemProjectKey(item);
      return (key && projects[key]) || null;
    };
    // A user's own words are searchable too — labels and notes are UI-only,
    // so this never widens what the backend can act on.
    const matches = (item: Item) => {
      if (!needle) return true;
      const meta = metaFor(item);
      return [item.title, item.subtitle, meta?.label ?? "", meta?.note ?? "", ...item.fields.map((entry) => entry.value)]
        .join(" ")
        .toLowerCase()
        .includes(needle);
    };
    const bySort = (a: Item, b: Item) => {
      const pinA = metaFor(a)?.pinned ? 1 : 0;
      const pinB = metaFor(b)?.pinned ? 1 : 0;
      if (pinA !== pinB) return pinB - pinA;
      const left = sortValue(a, sort);
      const right = sortValue(b, sort);
      return typeof left === "number" && typeof right === "number"
        ? left - right
        : String(left).localeCompare(String(right));
    };

    const titleById = new Map(items.map((item) => [item.id, item.title]));

    // Items that share a group id form a stack. The Rust side computes the
    // group and edges; the frontend only arranges and renders them.
    const groups = new Map<string, { label: string; items: Item[] }>();
    const groupedIds = new Set<string>();
    for (const item of items) {
      const group = item.relations?.group;
      if (!group) continue;
      const entry = groups.get(group) ?? {
        label: item.relations?.group_label || group,
        items: [],
      };
      entry.items.push(item);
      groups.set(group, entry);
      groupedIds.add(item.id);
    }

    const stacks: StackView[] = [...groups.entries()]
      .map(([id, entry]) => ({
        id,
        label: entry.label,
        // Keep the server at the top of its stack, containers below.
        items: [...entry.items].sort((a, b) => {
          if (a.kind !== b.kind) return a.kind === "server" ? -1 : 1;
          return bySort(a, b);
        }),
      }))
      .filter((stack) => stack.items.some(matches))
      .sort((a, b) => a.label.localeCompare(b.label));

    const rest = items.filter((item) => !groupedIds.has(item.id));
    return {
      stacks,
      ungroupedServers: rest.filter((item) => item.kind === "server" && matches(item)).sort(bySort),
      ungroupedContainers: rest
        .filter((item) => item.kind === "container" && matches(item))
        .sort(bySort),
      systems: items.filter((item) => item.kind === "system"),
      titleById,
    };
  }, [inventory, monitoringEnabled, projects, query, sort]);

  const counts: Counts = monitoringEnabled
    ? (inventory?.counts ?? { servers: 0, containers: 0, attention: false })
    : { servers: 0, containers: 0, attention: false };

  return {
    inventory,
    disk,
    system,
    setSystem,
    query,
    setQuery,
    counts,
    refresh,
    ...arranged,
  };
}
