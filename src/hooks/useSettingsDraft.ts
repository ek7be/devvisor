import { useCallback, useEffect, useRef, useState } from "react";
import {
  PACE_INTERVALS,
  PROFILE_VALUES,
  type AutoProfile,
  type WellnessProfile,
} from "../constants/settings";
import type {
  AutoCleanupConfig,
  CleanupConfig,
  CleanupSavePayload,
  CustomAction,
  GeneralSettings,
  IntegrationsSettings,
  MenuBarSettings,
  MonitoringSettings,
  Settings,
  UiSettings,
  WellnessSettings,
} from "../types";
import { derivePreset } from "../utils/presets";
import { parseLines, parsePorts, parseRuntimes } from "../utils/textLists";
import { useAutosave } from "./useAutosave";

/** Drafts are seeded once from props and are the source of truth while the
 *  view is mounted. Autosave reloads settings in the parent; re-syncing from
 *  that reload would overwrite values the user is still typing. */
interface Draft {
  cleanup: CleanupConfig;
  general: GeneralSettings;
  monitoring: MonitoringSettings;
  integrations: IntegrationsSettings;
  customActions: CustomAction[];
  auto: AutoCleanupConfig;
  ui: UiSettings;
  wellness: WellnessSettings;
  menuBar: MenuBarSettings;
  portsText: string;
  runtimesText: string;
  rootsText: string;
  exclusionsText: string;
  autoProfile: AutoProfile;
  wellnessProfile: WellnessProfile;
}

/** The values actually written to the backend, grouped by write. Cleanup and
 *  auto share one write because they live in the same settings file. */
type SaveValues = {
  general: GeneralSettings;
  monitoring: MonitoringSettings;
  integrations: IntegrationsSettings;
  customActions: CustomAction[];
  cleanup: CleanupSavePayload;
  ui: UiSettings;
  wellness: WellnessSettings;
  menuBar: MenuBarSettings;
};
type SaveGroup = keyof SaveValues;

function seed(settings: Settings, config: CleanupConfig): Draft {
  return {
    cleanup: config,
    general: settings.general,
    monitoring: settings.monitoring,
    integrations: settings.integrations,
    customActions: settings.custom_actions,
    auto: settings.auto_cleanup,
    ui: settings.ui,
    wellness: settings.wellness,
    menuBar: settings.menu_bar,
    portsText: settings.general.port_whitelist.join("\n"),
    runtimesText: settings.general.allowed_runtimes.join("\n"),
    rootsText: config.roots.join("\n"),
    exclusionsText: config.exclusions.join("\n"),
    autoProfile: derivePreset<AutoProfile, AutoCleanupConfig>(
      settings.auto_cleanup,
      PROFILE_VALUES,
      "custom",
    ),
    wellnessProfile: derivePreset<WellnessProfile, WellnessSettings>(
      settings.wellness,
      PACE_INTERVALS,
      "custom",
    ),
  };
}

function savedValuesFrom(settings: Settings, config: CleanupConfig): SaveValues {
  return {
    general: {
      ...settings.general,
      port_whitelist: [...settings.general.port_whitelist],
      allowed_runtimes: [...settings.general.allowed_runtimes],
    },
    monitoring: settings.monitoring,
    integrations: settings.integrations,
    customActions: settings.custom_actions.map((action) => ({ ...action, args: [...action.args] })),
    cleanup: {
      config: { ...config, roots: [...config.roots], exclusions: [...config.exclusions] },
      auto: settings.auto_cleanup,
    },
    ui: settings.ui,
    wellness: settings.wellness,
    menuBar: { ...settings.menu_bar, hidden_bundles: [...settings.menu_bar.hidden_bundles] },
  };
}

/** Schedule a write only for blocks whose value differs from the last one. */
function syncSave<K extends SaveGroup>(
  previous: SaveValues,
  key: K,
  value: SaveValues[K],
  schedule: (value: SaveValues[K]) => void,
) {
  if (JSON.stringify(value) === JSON.stringify(previous[key])) return;
  schedule(value);
  previous[key] = value;
}

type BlockKey =
  | "cleanup"
  | "general"
  | "monitoring"
  | "integrations"
  | "customActions"
  | "auto"
  | "ui"
  | "wellness"
  | "menuBar";
type TextFieldKey = "portsText" | "runtimesText" | "rootsText" | "exclusionsText";

export interface SettingsDraft extends Draft {
  patch: (changes: Partial<CleanupConfig>) => void;
  patchGeneral: (changes: Partial<GeneralSettings>) => void;
  patchMonitoring: (changes: Partial<MonitoringSettings>) => void;
  patchIntegrations: (changes: Partial<IntegrationsSettings>) => void;
  patchCustomActions: (changes: CustomAction[]) => void;
  patchAuto: (changes: Partial<AutoCleanupConfig>) => void;
  patchUi: (changes: Partial<UiSettings>) => void;
  patchWellness: (changes: Partial<WellnessSettings>) => void;
  patchMenuBar: (changes: Partial<MenuBarSettings>) => void;
  setPortsText: (text: string) => void;
  setRuntimesText: (text: string) => void;
  setRootsText: (text: string) => void;
  setExclusionsText: (text: string) => void;
  selectProfile: (profile: AutoProfile) => void;
  selectWellnessProfile: (profile: WellnessProfile) => void;
}

interface Saves {
  general: (value: GeneralSettings) => void;
  monitoring: (value: MonitoringSettings) => void;
  integrations: (value: IntegrationsSettings) => void;
  customActions: (value: CustomAction[]) => void;
  cleanup: (value: CleanupSavePayload) => void;
  ui: (value: UiSettings) => void;
  wellness: (value: WellnessSettings) => void;
  menuBar: (value: MenuBarSettings) => void;
}

/** One owner for every settings draft and its autosave lifecycle. Sections
 *  only receive patches, never the scheduling or comparison machinery. */
export function useSettingsDraft(
  settings: Settings | null,
  config: CleanupConfig | null,
  activeSection: string,
  onPreviewUi: (ui: UiSettings | null) => void,
  saves: Saves,
  /** Bumped only for envelopes written by another window. Local autosaves
   *  intentionally do not re-seed while the user is still typing. */
  externalRevision = 0,
): SettingsDraft | null {
  const [state, setState] = useState<Draft | null>(() =>
    settings && config ? seed(settings, config) : null,
  );
  const saved = useRef<SaveValues | null>(
    settings && config ? savedValuesFrom(settings, config) : null,
  );

  useEffect(() => {
    if (!settings || !config || state) return;
    setState(seed(settings, config));
    saved.current = savedValuesFrom(settings, config);
  }, [settings, config, state]);

  // Another window saved settings: adopt that envelope instead of holding a
  // draft that no longer matches the persisted file.
  const previousRevision = useRef(externalRevision);
  useEffect(() => {
    if (!settings || !config || externalRevision === previousRevision.current) return;
    previousRevision.current = externalRevision;
    setState(seed(settings, config));
    saved.current = savedValuesFrom(settings, config);
    onPreviewUi(null);
  }, [externalRevision, settings, config, onPreviewUi]);

  const { schedule: scheduleGeneral, flush: flushGeneral } = useAutosave(saves.general);
  const { schedule: scheduleMonitoring, flush: flushMonitoring } = useAutosave(saves.monitoring);
  const { schedule: scheduleIntegrations, flush: flushIntegrations } = useAutosave(saves.integrations);
  const { schedule: scheduleCustomActions, flush: flushCustomActions } = useAutosave(saves.customActions);
  const { schedule: scheduleCleanup, flush: flushCleanup } = useAutosave(saves.cleanup);
  const { schedule: scheduleUi, flush: flushUi } = useAutosave(saves.ui);
  const { schedule: scheduleWellness, flush: flushWellness } = useAutosave(saves.wellness);
  const { schedule: scheduleMenuBar, flush: flushMenuBar } = useAutosave(saves.menuBar);

  // A changed draft is written once the user pauses. Comparing against the
  // last scheduled value keeps re-renders from producing duplicate writes.
  useEffect(() => {
    if (!state || !saved.current) return;
    const current: SaveValues = {
      general: {
        ...state.general,
        port_whitelist: parsePorts(state.portsText),
        allowed_runtimes: parseRuntimes(state.runtimesText),
      },
      monitoring: state.monitoring,
      integrations: state.integrations,
      customActions: state.customActions,
      cleanup: {
        config: {
          ...state.cleanup,
          roots: parseLines(state.rootsText),
          exclusions: parseLines(state.exclusionsText),
        },
        auto: state.auto,
      },
      ui: state.ui,
      wellness: state.wellness,
      menuBar: state.menuBar,
    };
    const previous = saved.current;
    syncSave(previous, "general", current.general, scheduleGeneral);
    syncSave(previous, "monitoring", current.monitoring, scheduleMonitoring);
    syncSave(previous, "integrations", current.integrations, scheduleIntegrations);
    syncSave(previous, "customActions", current.customActions, scheduleCustomActions);
    syncSave(previous, "cleanup", current.cleanup, scheduleCleanup);
    syncSave(previous, "ui", current.ui, scheduleUi);
    syncSave(previous, "wellness", current.wellness, scheduleWellness);
    syncSave(previous, "menuBar", current.menuBar, scheduleMenuBar);
  }, [
    state,
    scheduleGeneral,
    scheduleMonitoring,
    scheduleIntegrations,
    scheduleCustomActions,
    scheduleCleanup,
    scheduleUi,
    scheduleWellness,
    scheduleMenuBar,
  ]);

  // Switching sections (or closing Settings) commits anything still pending.
  const flushAll = useCallback(() => {
    flushGeneral();
    flushMonitoring();
    flushIntegrations();
    flushCustomActions();
    flushCleanup();
    flushUi();
    flushWellness();
    flushMenuBar();
  }, [
    flushGeneral,
    flushMonitoring,
    flushIntegrations,
    flushCustomActions,
    flushCleanup,
    flushUi,
    flushWellness,
    flushMenuBar,
  ]);
  const previousSection = useRef(activeSection);
  useEffect(() => {
    if (previousSection.current === activeSection) return;
    previousSection.current = activeSection;
    flushAll();
  }, [activeSection, flushAll]);

  if (!state) return null;

  // Every block and text draft is patched the same way; only the key differs.
  const patchBlock =
    <K extends BlockKey>(key: K) =>
    (changes: Partial<Draft[K]>) =>
      setState((current) =>
        current ? ({ ...current, [key]: { ...current[key], ...changes } } as Draft) : current,
      );
  const setTextField =
    <K extends TextFieldKey>(key: K) =>
    (text: string) =>
      setState((current) => (current ? ({ ...current, [key]: text } as Draft) : current));

  const patch = patchBlock("cleanup");
  const patchGeneral = patchBlock("general");
  const patchMonitoring = patchBlock("monitoring");
  const patchIntegrations = patchBlock("integrations");
  const patchCustomActions = (changes: CustomAction[]) =>
    setState((current) => (current ? { ...current, customActions: changes } : current));
  const patchAuto = patchBlock("auto");
  const patchUi = (changes: Partial<UiSettings>) => {
    const next = { ...state.ui, ...changes };
    setState((current) => (current ? { ...current, ui: next } : current));
    onPreviewUi(next);
  };
  const patchWellness = patchBlock("wellness");
  const patchMenuBar = patchBlock("menuBar");

  const selectProfile = (profile: AutoProfile) =>
    setState((current) => {
      if (!current) return current;
      return {
        ...current,
        autoProfile: profile,
        auto: profile === "custom" ? current.auto : { ...current.auto, ...PROFILE_VALUES[profile] },
      };
    });
  const selectWellnessProfile = (profile: WellnessProfile) =>
    setState((current) => {
      if (!current) return current;
      return {
        ...current,
        wellnessProfile: profile,
        wellness:
          profile === "custom" ? current.wellness : { ...current.wellness, ...PACE_INTERVALS[profile] },
      };
    });

  return {
    ...state,
    patch,
    patchGeneral,
    patchMonitoring,
    patchIntegrations,
    patchCustomActions,
    patchAuto,
    patchUi,
    patchWellness,
    patchMenuBar,
    setPortsText: setTextField("portsText"),
    setRuntimesText: setTextField("runtimesText"),
    setRootsText: setTextField("rootsText"),
    setExclusionsText: setTextField("exclusionsText"),
    selectProfile,
    selectWellnessProfile,
  };
}
