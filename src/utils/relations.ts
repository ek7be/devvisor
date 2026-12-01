import type { Item } from "../types";

/** Map every port an item exposes to its service name, so a dependency's port
 *  can be labelled with the service it points at. Shared by stacks and the
 *  wide detail pane so both resolve edges the same way. */
export function portTitles(items: Item[]): Map<number, string> {
  const titles = new Map<number, string>();
  for (const item of items) {
    const portField = item.fields.find((field) => field.kind === "port");
    const port = Number(portField?.value.split(":").pop());
    if (Number.isFinite(port)) titles.set(port, item.title);
    for (const field of item.fields) {
      if (field.label === "Port" || field.label === "URL") {
        const value = Number(field.value.split(":").pop());
        if (Number.isFinite(value)) titles.set(value, item.title);
      }
    }
  }
  return titles;
}

/** Labelled dependency edges, e.g. "Postgres → db". */
export function dependencyEdges(item: Item, portToTitle: Map<number, string>): string[] {
  return (item.relations?.dependencies ?? [])
    .map((dependency) => {
      const target = portToTitle.get(dependency.port);
      return target ? `${dependency.label ?? `Port ${dependency.port}`} → ${target}` : null;
    })
    .filter((edge): edge is string => Boolean(edge));
}

/** Titles of linked items, resolved through the inventory's id → title map. */
export function relatedTitles(item: Item, titleById: Map<string, string>): string[] {
  return (item.relations?.links ?? [])
    .map((id) => titleById.get(id))
    .filter((title): title is string => Boolean(title));
}
