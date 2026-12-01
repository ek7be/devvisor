import { useCallback, useRef, type Dispatch, type SetStateAction } from "react";
import { getSettings, updateSettings } from "../api";
import { errorMessage } from "../format";
import { applyPresetPolicy } from "../theme";
import type {
  CleanupConfig,
  CleanupSavePayload,
  CustomAction,
  GeneralSettings,
  IntegrationsSettings,
  MenuBarSettings,
  MonitoringSettings,
  ProjectMeta,
  Settings,
  SortPreference,
  UiSettings,
  UxSettings,
  WellnessSettings,
} from "../types";
import { clampProjectMap } from "../utils/projectMeta";

interface Deps {
  settings: Settings | null;
  setSettings: Dispatch<SetStateAction<Settings | null>>;
  setSort: (sort: SortPreference) => void;
  setCleanupConfig: (config: CleanupConfig) => void;
  show: (message: string) => void;
  showError: (message: string) => void;
  reloadAuto: () => void;
  reloadMenuBar: () => void;
  refreshFull: () => void;
  clearThemePreview: () => void;
  /** Lets App recognise its own broadcast and avoid resetting a live draft. */
  onLocalWrite?: (encoded: string) => void;
}

/** All settings writes go through one queue. Reading the base from the
 *  backend at write time keeps a fast second edit from clobbering a section
 *  written by the in-flight first one. */
export function useSettingsWriter({
  settings,
  setSettings,
  setSort,
  setCleanupConfig,
  show,
  showError,
  reloadAuto,
  reloadMenuBar,
  refreshFull,
  clearThemePreview,
  onLocalWrite,
}: Deps) {
  const saveQueue = useRef<Promise<unknown>>(Promise.resolve());

  const enqueueSave = useCallback(
    (patch: Partial<Settings>, after?: () => void) => {
      saveQueue.current = saveQueue.current.then(async () => {
        try {
          const base = await getSettings();
          const result = await updateSettings({ ...base, ...patch });
          if (!result.ok) throw new Error(result.message);
          const saved = await getSettings();
          setSettings(saved);
          onLocalWrite?.(JSON.stringify(saved));
          after?.();
        } catch (error) {
          showError(`Could not save settings: ${errorMessage(error)}`);
        }
      });
    },
    [setSettings, showError, onLocalWrite],
  );

  const saveGeneral = useCallback(
    (general: GeneralSettings) => enqueueSave({ general }),
    [enqueueSave],
  );

  const saveMonitoring = useCallback(
    (monitoring: MonitoringSettings) => enqueueSave({ monitoring }),
    [enqueueSave],
  );

  const saveIntegrations = useCallback(
    (integrations: IntegrationsSettings) => enqueueSave({ integrations }),
    [enqueueSave],
  );

  const saveCustomActions = useCallback(
    (customActions: CustomAction[]) => enqueueSave({ custom_actions: customActions }),
    [enqueueSave],
  );

  // Both cleanup blocks live in the same file: write them in one envelope so
  // a second save cannot restore a stale copy of the first.
  const saveCleanup = useCallback(
    ({ config, auto }: CleanupSavePayload) =>
      enqueueSave(
        { cleanup: config, auto_cleanup: auto },
        () => {
          setCleanupConfig(config);
          reloadAuto();
          refreshFull();
        },
      ),
    [enqueueSave, setCleanupConfig, reloadAuto, refreshFull],
  );

  // Production cannot keep an explicit preset, even a stale one from a
  // development build: saving always pins it back to the platform.
  const saveUi = useCallback(
    (ui: UiSettings) => {
      const effective = applyPresetPolicy(ui) ?? ui;
      enqueueSave({ ui: effective }, clearThemePreview);
    },
    [enqueueSave, clearThemePreview],
  );

  const saveWellness = useCallback(
    (wellness: WellnessSettings) => enqueueSave({ wellness }),
    [enqueueSave],
  );

  const saveMenuBar = useCallback(
    (menu_bar: MenuBarSettings) => enqueueSave({ menu_bar }, reloadMenuBar),
    [enqueueSave, reloadMenuBar],
  );

  // Metadata and UX flags are additive sections of the same envelope. They go
  // through the same queue so a fast pin/unpin cannot clobber a settings edit.
  const saveProjects = useCallback(
    (projects: Record<string, ProjectMeta>) => enqueueSave({ projects: clampProjectMap(projects) }),
    [enqueueSave],
  );
  const saveUx = useCallback((ux: UxSettings) => enqueueSave({ ux }), [enqueueSave]);

  /** Apply a whole imported envelope. Still goes through the same queue, so
   *  sanitisation and live section application stay identical to normal saves. */
  const applySettings = useCallback((next: Settings) => enqueueSave(next), [enqueueSave]);

  // The sort control is on the inventory toolbar, so persist the choice as
  // soon as it changes instead of waiting for a Settings save.
  const changeSort = useCallback(
    (next: SortPreference) => {
      setSort(next);
      if (!settings) return;
      const general = { ...settings.general, default_sort: next };
      void updateSettings({ ...settings, general })
        .then(async (result) => {
          if (!result.ok) {
            show(result.message);
            return;
          }
          const saved = await getSettings().catch(() => null);
          if (saved) {
            setSettings(saved);
            onLocalWrite?.(JSON.stringify(saved));
          } else {
            setSettings((current) => (current ? { ...current, general } : current));
          }
        })
        .catch(() => {});
    },
    [settings, setSort, setSettings, show, onLocalWrite],
  );

  return {
    saveGeneral,
    saveMonitoring,
    saveIntegrations,
    saveCustomActions,
    saveCleanup,
    saveUi,
    saveWellness,
    saveMenuBar,
    saveProjects,
    saveUx,
    applySettings,
    changeSort,
  };
}
