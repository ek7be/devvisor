import { useCallback } from "react";
import { DEFAULT_PROJECT_META } from "../constants/settings";
import type { ProjectMeta, Settings } from "../types";
import {
  clampProjectMap,
  normalizeProjectKey,
  sanitizeProjectMeta,
} from "../utils/projectMeta";

/** Project labels/pins live in the settings envelope and are written through
 *  the same autosave queue as every other section. No new IPC is involved. */
export function useProjectMeta(
  settings: Settings | null,
  save: (projects: Record<string, ProjectMeta>) => void,
) {
  const projects = settings?.projects ?? {};

  const setMeta = useCallback(
    (rawKey: string, patch: Partial<ProjectMeta>) => {
      const key = normalizeProjectKey(rawKey);
      if (!key) return;
      const current = projects[key] ?? DEFAULT_PROJECT_META;
      save(clampProjectMap({ ...projects, [key]: sanitizeProjectMeta({ ...current, ...patch }) }));
    },
    [projects, save],
  );

  const togglePin = useCallback(
    (rawKey: string) => {
      const key = normalizeProjectKey(rawKey);
      if (!key) return;
      const current = projects[key] ?? DEFAULT_PROJECT_META;
      setMeta(key, { pinned: !current.pinned });
    },
    [projects, setMeta],
  );

  const removeMeta = useCallback(
    (rawKey: string) => {
      const key = normalizeProjectKey(rawKey);
      if (!key || !projects[key]) return;
      const next = { ...projects };
      delete next[key];
      save(clampProjectMap(next));
    },
    [projects, save],
  );

  return { projects, setMeta, togglePin, removeMeta };
}
