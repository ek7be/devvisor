import { PROJECT_COLORS } from "../constants/settings";
import type { Item, ProjectMeta } from "../types";

const MAX_PROJECT_META = 200;
const MAX_LABEL_LEN = 80;
const MAX_NOTE_LEN = 2000;
const MAX_KEY_LEN = 1024;

/** Mirror of `Settings::normalize_project_key` in devvisor-core. Windows and
 *  Unix spellings of one folder must share a single metadata entry. */
export function normalizeProjectKey(raw: string): string | null {
  const normalized = raw.trim().replace(/\\/g, "/").replace(/\/+$/, "").trim();
  if (!normalized || normalized.length > MAX_KEY_LEN) return null;
  return normalized;
}

/** The metadata key for an inventory row, from its Project detail field. */
export function itemProjectKey(item: Item): string | null {
  const value = item.fields.find((field) => field.label === "Project")?.value;
  return value ? normalizeProjectKey(value) : null;
}

/** Front-end half of the settings sanitizer. The backend clamps again on save;
 *  this keeps drafts and search honest before a write is scheduled. */
export function sanitizeProjectMeta(meta: ProjectMeta): ProjectMeta {
  const label = meta.label.trim().slice(0, MAX_LABEL_LEN);
  const note = meta.note.trim().slice(0, MAX_NOTE_LEN);
  const color = PROJECT_COLORS.includes(meta.color.trim().toLowerCase() as (typeof PROJECT_COLORS)[number])
    ? meta.color.trim().toLowerCase()
    : "";
  return { pinned: Boolean(meta.pinned), label, color, note };
}

export function isEmptyProjectMeta(meta: ProjectMeta): boolean {
  return !meta.pinned && !meta.label && !meta.note && !meta.color;
}

export function clampProjectMap(map: Record<string, ProjectMeta>): Record<string, ProjectMeta> {
  const result: Record<string, ProjectMeta> = {};
  let count = 0;
  for (const [key, value] of Object.entries(map)) {
    if (count >= MAX_PROJECT_META) break;
    const normalized = normalizeProjectKey(key);
    if (!normalized) continue;
    const meta = sanitizeProjectMeta(value);
    if (isEmptyProjectMeta(meta)) continue;
    result[normalized] = meta;
    count += 1;
  }
  return result;
}
