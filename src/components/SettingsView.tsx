import type {
  CleanupConfig,
  CleanupSavePayload,
  CustomAction,
  GeneralSettings,
  IntegrationsSettings,
  MonitoringSettings,
  MenuBarApp,
  MenuBarSettings,
  MenuBarStatus,
  ProjectMeta,
  Settings,
  UiEnvironment,
  UiSettings,
  WellnessSettings,
  WellnessState,
} from "../types";
import { applyPresetPolicy, resolveTheme, type ResolvedTheme } from "../theme";
import { useSettingsDraft } from "../hooks/useSettingsDraft";
import { AppearanceSection } from "./settings/AppearanceSection";
import { CleanupConfigSection } from "./settings/CleanupConfigSection";
import { ConfigurationSection } from "./settings/ConfigurationSection";
import { GeneralSection } from "./settings/GeneralSection";
import { ProjectMetaSection } from "./settings/ProjectMetaSection";
import { MenuBarSection } from "./settings/MenuBarSection";
import { WellnessSection } from "./settings/WellnessSection";
import { Empty } from "./ui";

interface Props {
  /** Section selected in the strip below the main nav. */
  activeSection: string;
  settings: Settings | null;
  config: CleanupConfig | null;
  /** OS and native theme hint, used to label the "Auto" choice. */
  environment: UiEnvironment | null;
  /** Live resolved theme, kept in sync with OS light/dark changes. */
  theme: ResolvedTheme | null;
  onSaveGeneral: (general: GeneralSettings) => void;
  onSaveMonitoring: (monitoring: MonitoringSettings) => void;
  onSaveIntegrations: (integrations: IntegrationsSettings) => void;
  onSaveCustomActions: (actions: CustomAction[]) => void;
  /** One write for both cleanup blocks — they share the same settings file. */
  onSaveCleanup: (payload: CleanupSavePayload) => void;
  onSaveUi: (ui: UiSettings) => void;
  /** Preview an unsaved appearance choice; null restores the saved theme. */
  onPreviewUi: (ui: UiSettings | null) => void;
  /** Dev builds only: show the visual-preset picker and honour explicit presets. */
  allowPresetOverride: boolean;
  /** Dev builds only: offer the sample-notification action. */
  showTestNotification: boolean;
  onSaveWellness: (wellness: WellnessSettings) => void;
  /** Live pause/snooze state from the reminder worker. */
  wellnessState: WellnessState | null;
  onPauseWellness: (paused: boolean) => void;
  onSnoozeWellness: () => void;
  onTestNotification: () => void;
  /** Audition one reminder chime without sending a notification. */
  onPreviewSound: (kind: "eye" | "move") => void;
  /** macOS-only: live engine state and the running-app catalog. */
  menuBarStatus: MenuBarStatus | null;
  menuBarApps: MenuBarApp[];
  onSaveMenuBar: (menuBar: MenuBarSettings) => void;
  onToggleMenuBar: (collapsed: boolean) => void;
  onRefreshMenuBarApps: () => void;
  /** UI-only project decoration and configuration bundles. Optional so
   *  focused tests can render a single section without the app shell. */
  projects?: Record<string, ProjectMeta>;
  onChangeProject?: (key: string, patch: Partial<ProjectMeta>) => void;
  onRemoveProject?: (key: string) => void;
  onShowOnboarding?: () => void;
  profiles?: string[];
  onSaveProfile?: (name: string) => void;
  onApplySettings?: (settings: Settings) => void;
  /** Incremented for envelopes saved by another window. */
  externalRevision?: number;
}

/** Composes one settings section at a time. All draft state, change detection
 *  and autosave lives in `useSettingsDraft`; sections are pure views over it. */
export function SettingsView({
  activeSection,
  settings,
  config,
  environment,
  theme,
  onSaveGeneral,
  onSaveMonitoring,
  onSaveIntegrations,
  onSaveCustomActions,
  onSaveCleanup,
  onSaveUi,
  onPreviewUi,
  allowPresetOverride,
  showTestNotification,
  onSaveWellness,
  wellnessState,
  onPauseWellness,
  onSnoozeWellness,
  onTestNotification,
  onPreviewSound,
  menuBarStatus,
  menuBarApps,
  onSaveMenuBar,
  onToggleMenuBar,
  onRefreshMenuBarApps,
  projects = {},
  onChangeProject = () => {},
  onRemoveProject = () => {},
  onShowOnboarding = () => {},
  profiles = [],
  onSaveProfile = () => {},
  onApplySettings = () => {},
  externalRevision = 0,
}: Props) {
  const draft = useSettingsDraft(
    settings,
    config,
    activeSection,
    onPreviewUi,
    {
      general: onSaveGeneral,
      monitoring: onSaveMonitoring,
      integrations: onSaveIntegrations,
      customActions: onSaveCustomActions,
      cleanup: onSaveCleanup,
      ui: onSaveUi,
      wellness: onSaveWellness,
      menuBar: onSaveMenuBar,
    },
    externalRevision,
  );
  if (!draft) return <Empty>Loading settings…</Empty>;

  const resolved =
    theme ?? resolveTheme(applyPresetPolicy(draft.ui, allowPresetOverride), environment);

  return (
    <>
      {activeSection === "general" && (
        <>
          <GeneralSection {...draft} />
          <ProjectMetaSection
            projects={projects}
            onChange={onChangeProject}
            onRemove={onRemoveProject}
            onShowOnboarding={onShowOnboarding}
          />
          {settings && (
            <ConfigurationSection
              settings={settings}
              profiles={profiles}
              onSaveProfile={onSaveProfile}
              onApply={onApplySettings}
            />
          )}
        </>
      )}
      {activeSection === "appearance" && (
        <AppearanceSection
          {...draft}
          environment={environment}
          allowPresetOverride={allowPresetOverride}
          resolved={resolved}
        />
      )}
      {activeSection === "cleanup-config" && (
        <CleanupConfigSection {...draft} environment={environment} />
      )}
      {activeSection === "wellness" && (
        <WellnessSection
          {...draft}
          wellnessState={wellnessState}
          showTestNotification={showTestNotification}
          onPauseWellness={onPauseWellness}
          onSnoozeWellness={onSnoozeWellness}
          onTestNotification={onTestNotification}
          onPreviewSound={onPreviewSound}
        />
      )}
      {activeSection === "menu-bar" && (
        <MenuBarSection
          {...draft}
          menuBarStatus={menuBarStatus}
          menuBarApps={menuBarApps}
          onToggleMenuBar={onToggleMenuBar}
          onRefreshMenuBarApps={onRefreshMenuBarApps}
        />
      )}
    </>
  );
}
