import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  executeAction,
  exportVolumeManifest,
  getCleanupConfig,
  getSettings,
  getUiEnvironment,
  listProfiles,
  onActionFinished,
  onActivity,
  onAutoCleanupFinished,
  onAutoCleanupStarted,
  onCleanupPlanUpdated,
  onCleanupProgress,
  onCleanupRefreshFinished,
  onCleanupScanProgress,
  onCleanupScanUpdated,
  onDeepLink,
  onManualCleanupFinished,
  onMenuBarNotice,
  onOpenPalette,
  onOpenSettings,
  onSettingsUpdated,
  inspectVolumes,
  saveProfile,
  revealPath,
  scanProjects,
  undoManualCleanup,
} from "./api";
import { ActivityView } from "./components/ActivityView";
import { CleanupView } from "./components/CleanupView";
import { ConfirmHost } from "./components/ConfirmHost";
import { DetachedDetail } from "./components/DetachedDetail";
import { DockerView } from "./components/DockerView";
import { Footer } from "./components/Footer";
import { Header, type View } from "./components/Header";
import { InventoryView } from "./components/InventoryView";
import { Legend } from "./components/Legend";
import { Onboarding } from "./components/Onboarding";
import { Palette, type PaletteCommand } from "./components/Palette";
import { SectionNav, firstSection, isSectionView, type SectionView } from "./components/SectionNav";
import { SettingsView } from "./components/SettingsView";
import type { StackTarget } from "./components/Stack";
import { WideFrame } from "./components/WideFrame";
import { Button, Select, TextField } from "./components/ui";
import { SORT_OPTIONS } from "./constants/settings";
import { errorMessage, formatAutoReportToast } from "./format";
import { useActivity } from "./hooks/useActivity";
import { useAutoCleanup } from "./hooks/useAutoCleanup";
import { useBusy } from "./hooks/useBusy";
import { useCleanupRefresh } from "./hooks/useCleanupRefresh";
import { useCustomScrollbar } from "./hooks/useCustomScrollbar";
import { useHotkeys } from "./hooks/useHotkeys";
import { useInventory } from "./hooks/useInventory";
import { useLogTail } from "./hooks/useLogTail";
import { useMenuBar } from "./hooks/useMenuBar";
import { useProjectMeta } from "./hooks/useProjectMeta";
import { useSettingsWriter } from "./hooks/useSettingsWriter";
import { useTauriEvents } from "./hooks/useTauriEvents";
import { useThemeSync } from "./hooks/useThemeSync";
import { useToast } from "./hooks/useToast";
import { useWellness } from "./hooks/useWellness";
import { detectSurface } from "./surface";
import { PRESET_OVERRIDE_ENABLED, TEST_NOTIFICATION_ENABLED } from "./theme";
import {
  buildExportData,
  copySummary,
  downloadExport,
  EMPTY_CLEANUP_PLAN,
  EMPTY_INVENTORY,
  EMPTY_PROJECT_SCAN,
  type ExportFormat,
} from "./utils/export";
import { itemProjectKey } from "./utils/projectMeta";
import { dependencyEdges as dependencyEdgesFor, portTitles, relatedTitles } from "./utils/relations";
import type {
  ActionResult,
  ActionSpec,
  CleanupConfig,
  CommandOutput,
  ConfirmRequest,
  Item,
  ProjectMeta,
  Settings,
  SortPreference,
  UiEnvironment,
  VolumeInfo,
} from "./types";
import { STACK_ACTIONS, stackAction, type StackActionId } from "./utils/actions";

interface ContextMenuState {
  target: { kind: "item"; item: Item } | { kind: "stack"; stack: StackTarget };
  x: number;
  y: number;
}
interface BulkPending {
  stack: StackTarget;
  actionId: StackActionId;
}

/** In the wide surface the right pane owns details; the list never expands. */
const EMPTY_EXPANDED: Record<string, boolean> = {};

/** Sections named by `devvisor://view/<section>` map back to their view. */
function viewForSection(section: string): View {
  if (["activity", "ports", "timeline"].includes(section)) return "activity";
  if (["cleanup", "disk-health", "container-cleanup", "dev-environment"].includes(section)) return "cleanup";
  if (["settings", "general", "appearance", "wellness", "menu-bar", "cleanup-config"].includes(section)) return "settings";
  return "inventory";
}

/** Shell and orchestration only: each responsibility lives in its own hook or
 *  view, and this component wires their props together. */
export default function App() {
  const [view, setView] = useState<View>("inventory");
  const [sections, setSections] = useState<Record<SectionView, string>>(() => ({
    activity: firstSection("activity"),
    cleanup: firstSection("cleanup"),
    settings: firstSection("settings"),
  }));
  // Expanded rows survive refreshes: keyed by item id, not by list position.
  const [expandedById, setExpandedById] = useState<Record<string, boolean>>({});
  const [sort, setSort] = useState<SortPreference>("port");
  const [pending, setPending] = useState<ConfirmRequest | null>(null);
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null);
  const [pendingBulk, setPendingBulk] = useState<BulkPending | null>(null);
  const [lastResult, setLastResult] = useState<ActionResult | null>(null);
  const [commandOutput, setCommandOutput] = useState<Record<string, CommandOutput>>({});
  const [settings, setSettings] = useState<Settings | null>(null);
  const [environment, setEnvironment] = useState<UiEnvironment | null>(null);
  const [cleanupConfig, setCleanupConfig] = useState<CleanupConfig | null>(null);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [volumes, setVolumes] = useState<VolumeInfo[]>([]);
  // The same bundle is loaded in the popover and the wide window.
  const surface = useMemo(() => detectSurface(window.location.search), []);
  const [settingsRevision, setSettingsRevision] = useState(0);
  const localWrite = useRef<string | null>(null);
  const [legendOpen, setLegendOpen] = useState(false);
  const [profiles, setProfiles] = useState<string[]>([]);
  const [selectedItemId, setSelectedItemId] = useState<string | null>(null);

  // Entering a view (or a section within it) always starts from its first
  // section, unless a caller names the section it wants to land on.
  const navigate = useCallback((next: View, section?: string) => {
    setView(next);
    if (isSectionView(next)) {
      setSections((current) => ({ ...current, [next]: section ?? firstSection(next) }));
    }
  }, []);
  const activeSection = isSectionView(view) ? sections[view] : null;
  const selectSection = useCallback(
    (id: string) => {
      if (isSectionView(view)) setSections((current) => ({ ...current, [view]: id }));
    },
    [view],
  );

  const monitoringEnabled = settings?.general.monitoring_enabled ?? true;
  const { toast, show, showError, showResult, setToast } = useToast();
  const { busy, run } = useBusy();
  const cleanup = useCleanupRefresh(monitoringEnabled);
  const projects = settings?.projects ?? {};
  const inventory = useInventory(sort, monitoringEnabled, projects);
  const auto = useAutoCleanup({
    refresh: inventory.refresh,
    refreshFull: () => cleanup.requestRefresh("full"),
    show,
    showError,
    run,
  });
  const menuBar = useMenuBar({ show, showError });
  const wellness = useWellness({ show, showError });
  const activity = useActivity({
    show,
    showError,
    run,
    refreshInventory: inventory.refresh,
  });
  const { theme, setThemePreview } = useThemeSync(settings, environment, view, activeSection);
  const { contentRef, syncScrollbar, contentProps, trackProps, thumbProps } = useCustomScrollbar(
    view,
    activeSection,
  );
  const writer = useSettingsWriter({
    settings,
    setSettings,
    setSort,
    setCleanupConfig,
    show,
    showError,
    reloadAuto: () => void auto.loadAutoData(),
    reloadMenuBar: () => void menuBar.loadMenuBarData(),
    refreshFull: () => cleanup.requestRefresh("full"),
    clearThemePreview: () => setThemePreview(null),
    onLocalWrite: (encoded) => {
      localWrite.current = encoded;
    },
  });
  const projectMeta = useProjectMeta(settings, writer.saveProjects);
  const logTail = useLogTail();

  const loadInitial = useCallback(() => {
    void Promise.allSettled([
      getCleanupConfig().then(setCleanupConfig),
      getSettings().then((loaded) => {
        setSettings(loaded);
        setSort(loaded.general.default_sort as SortPreference);
      }),
      // The OS hint is only available inside the webview; a plain browser falls
      // back to the macOS preset.
      getUiEnvironment().then(setEnvironment),
    ]).then((results) => {
      const failed = results.find((result) => result.status === "rejected");
      setLoadError(
        failed?.status === "rejected" ? errorMessage(failed.reason) : null,
      );
    });
  }, []);

  useEffect(() => {
    loadInitial();
  }, [loadInitial]);

  // The Containers segment disappears with the switch, so never leave the
  // Cleanup view parked on a section the user can no longer see.
  useEffect(() => {
    if (!monitoringEnabled && view === "cleanup" && sections.cleanup === "container-cleanup") {
      setSections((current) => ({ ...current, cleanup: firstSection("cleanup") }));
    }
  }, [monitoringEnabled, view, sections.cleanup]);

  // A native panel has no browser context menu on its chrome. Suppress the
  // WebView's menu across the popover, but keep native Cut/Copy/Paste inside
  // text fields. Row and stack handlers still open their own menu.
  useEffect(() => {
    const onContextMenu = (event: MouseEvent) => {
      const target = event.target;
      if (
        target instanceof Element &&
        target.closest("input, textarea, [contenteditable='true']")
      ) {
        return;
      }
      event.preventDefault();
    };
    window.addEventListener("contextmenu", onContextMenu, true);
    return () => window.removeEventListener("contextmenu", onContextMenu, true);
  }, []);

  const loadVolumes = useCallback(() => {
    void inspectVolumes()
      .then(setVolumes)
      .catch((error: unknown) => showError(errorMessage(error)));
  }, [showError]);

  const handleExportManifest = useCallback(() => {
    void exportVolumeManifest()
      .then((result) => showResult(result))
      .catch((error: unknown) => showError(errorMessage(error)));
  }, [showError, showResult]);

  // Entering a view is instant: show cached data, then ask for a background
  // refresh. The event listeners below deliver the result when it is ready.
  useEffect(() => {
    if (view !== "cleanup") return;
    loadVolumes();
    void cleanup.loadSnapshot();
    void auto.loadAutoData();
    // The full plan covers dev-environment targets; the cheap engine-only scan
    // keeps the container section responsive while its options are edited.
    cleanup.refreshCleanupForView(view);
  }, [view, loadVolumes, cleanup.loadSnapshot, auto.loadAutoData, cleanup.refreshCleanupForView]);

  // Activity reads are cached in memory; entering the view loads a fresh copy
  // and the socket table, then the event listener keeps it current.
  useEffect(() => {
    if (view !== "activity") return;
    void activity.load();
    void activity.refreshPorts();
  }, [view, activity.load, activity.refreshPorts]);

  // Settings renders the same live armed/blocked preview, so refresh the cheap
  // auto-cleanup reads when that view opens too (they do not scan the disk).
  useEffect(() => {
    if (view === "settings") {
      void auto.loadAutoData();
      void wellness.loadWellness();
      void menuBar.loadMenuBarData();
    }
  }, [view, auto.loadAutoData, wellness.loadWellness, menuBar.loadMenuBarData]);

  useEffect(() => {
    if (view === "cleanup" && monitoringEnabled) cleanup.requestRefresh("docker", 250);
  }, [cleanup.cleanupOptions, monitoringEnabled, cleanup.requestRefresh]);

  // The feature does not exist on Linux or Windows: never leave the webview
  // stranded on a section that has no content there.
  useEffect(() => {
    if (environment && environment.os !== "macos" && activeSection === "menu-bar") {
      selectSection("general");
    }
  }, [environment, activeSection, selectSection]);

  const subscribeEvents = useCallback(
    () => [
      onActivity(activity.append),
      onActionFinished((result) => {
        showResult(result);
        if (typeof result.data?.manifest_path === "string") loadVolumes();
      }),
      onCleanupProgress(auto.setSweep),
      onCleanupPlanUpdated(({ scope, plan }) => {
        if (scope === "full") cleanup.setFullPlan(plan);
        else cleanup.setDockerPlan(plan);
        cleanup.setRefreshing(false);
      }),
      onCleanupScanUpdated(cleanup.setProjectScan),
      onCleanupScanProgress(cleanup.setScanProgress),
      onCleanupRefreshFinished(() => {
        cleanup.setRefreshing(false);
        cleanup.setScanProgress(null);
      }),
      onAutoCleanupStarted(() => auto.setAutoBusy(true)),
      onManualCleanupFinished(() => void auto.loadManualHistory()),
      onAutoCleanupFinished((report) => {
        auto.setAutoBusy(false);
        auto.setSweep(null);
        show(formatAutoReportToast(report));
        void auto.loadAutoData();
        void inventory.refresh();
        cleanup.requestRefresh("full");
      }),
      onOpenSettings(() => navigate("settings")),
      onMenuBarNotice(setToast),
      onSettingsUpdated((next) => {
        setSettings(next);
        // Our own writes already updated the live draft; only a different
        // envelope (another window) must force Settings to re-seed.
        if (localWrite.current !== JSON.stringify(next)) {
          setSettingsRevision((revision) => revision + 1);
        }
      }),
      onOpenPalette(() => setPaletteOpen(true)),
      onDeepLink((link) => {
        if (link.kind === "view" && link.value) {
          const view = viewForSection(link.value);
          navigate(view, link.value);
        } else if (link.kind === "item" && link.value) {
          setExpandedById((current) => ({ ...current, [link.value!]: true }));
          setSelectedItemId(link.value);
          navigate("inventory");
        }
      }),
    ],
    [
      activity.append,
      showResult,
      loadVolumes,
      auto.setSweep,
      auto.setAutoBusy,
      auto.loadAutoData,
      auto.loadManualHistory,
      cleanup.setFullPlan,
      cleanup.setDockerPlan,
      cleanup.setRefreshing,
      cleanup.setProjectScan,
      cleanup.setScanProgress,
      cleanup.requestRefresh,
      inventory.refresh,
      show,
      setToast,
      navigate,
    ],
  );
  useTauriEvents(subscribeEvents);

  const openContextMenu = useCallback((item: Item, x: number, y: number) => {
    if (item.actions.length === 0) return;
    setContextMenu({ target: { kind: "item", item }, x, y });
  }, []);
  const openStackContextMenu = useCallback((stack: StackTarget, x: number, y: number) => {
    const actionable = stack.items.some((item) =>
      item.actions.some((action) => action.id === "stop" || action.id === "restart"),
    );
    if (!actionable) return;
    setContextMenu({ target: { kind: "stack", stack }, x, y });
  }, []);
  const closeContextMenu = useCallback(() => setContextMenu(null), []);

  // A view swap takes the row/header the menu belonged to out of the DOM.
  useEffect(() => {
    setContextMenu(null);
    setPendingBulk(null);
  }, [view]);

  // Both cleanup panels live on one page now: a prune changes the engine
  // estimates and the disk headline, while stopping a server changes dev
  // eligibility, so the cleanup view needs both scopes refreshed.
  const refreshAfterAction = useCallback(
    () => cleanup.refreshCleanupForView(view),
    [view, cleanup.refreshCleanupForView],
  );

  const runAction = async (item: Item, actionId: string, params: Record<string, string> = {}) => {
    await run(async () => {
      const result = await executeAction(item.id, actionId, params);
      setLastResult(result);
      showResult(result);
      if (!result.ok) setPending(null);
      const data = result.data;
      if (actionId === "copy-restore-command" && typeof data?.command === "string") {
        void navigator.clipboard?.writeText(data.command);
        show(`Restore command: ${data.command}`);
      }
      if (data && data.kind === "command_output") {
        const label = actionId === "logs" ? "Logs" : actionId === "status" ? "Status" : "Output";
        const output: CommandOutput = {
          title: `${label} · ${item.title}`,
          command: typeof data.command === "string" ? data.command : "",
          lines: Array.isArray(data.lines) ? (data.lines as string[]) : [],
          timed_out: data.timed_out === true,
        };
        setCommandOutput((previous) => ({ ...previous, [item.id]: output }));
        // A live stream keeps its own lines; the snapshot is only the fallback.
        logTail.adoptSnapshot(item.id, output);
      }
      await inventory.refresh();
      refreshAfterAction();
    }, (message) => {
      showError(message);
      setPending(null);
    });
  };

  const requestAction = (item: Item, action: ActionSpec) => {
    if (action.needs_confirm) {
      setPending({ item, action });
      return;
    }
    void runAction(item, action.id);
  };

  const requestBulkAction = (stack: StackTarget, actionId: string) => {
    if (actionId !== "restart" && actionId !== "stop") return;
    setPendingBulk({ stack, actionId });
  };

  const runBulkAction = async (stack: StackTarget, actionId: StackActionId) => {
    // Stop takes the server down first so its children release the port before
    // containers go; restart brings containers back before the server reconnects.
    const servers = stack.items.filter((item) => item.kind === "server");
    const containers = stack.items.filter((item) => item.kind === "container");
    const other = stack.items.filter((item) => item.kind !== "server" && item.kind !== "container");
    const ordered =
      actionId === "stop"
        ? [...servers, ...containers, ...other]
        : [...containers, ...other, ...servers];
    const targets = ordered.filter((item) => item.actions.some((action) => action.id === actionId));
    if (targets.length === 0) {
      show(`Nothing to ${actionId} in this stack.`);
      return;
    }

    await run(async () => {
      const failures: string[] = [];
      let succeeded = 0;
      for (const item of targets) {
        try {
          const result = await executeAction(item.id, actionId);
          if (result.ok) succeeded += 1;
          else failures.push(`${item.title}: ${result.message}`);
        } catch (error) {
          failures.push(`${item.title}: ${errorMessage(error)}`);
        }
      }
      const verb = actionId === "stop" ? "Stopped" : "Restarted";
      const summary = `${verb} ${succeeded} ${succeeded === 1 ? "service" : "services"}${
        failures.length > 0 ? ` · ${failures.length} failed: ${failures.join("; ")}` : ""
      }`;
      show(summary);
      await inventory.refresh();
      refreshAfterAction();
    }, showError);
  };

  const handlePrune = (
    item: Item,
    action: ActionSpec,
    includeVolumes: boolean,
    params: Record<string, string>,
  ) => {
    const actionId = action.id === "prune-volumes" && !includeVolumes ? "prune" : action.id;
    void runAction(item, actionId, params);
  };

  const bulkSheet = useMemo(() => {
    if (!pendingBulk) return null;
    const { stack, actionId } = pendingBulk;
    const first = stack.items[0];
    if (!first) return null;
    return {
      item: { ...first, title: stack.label, subtitle: `${stack.items.length} services` },
      action: stackAction(actionId, stack),
    };
  }, [pendingBulk]);

  const contextMenuView = useMemo(() => {
    if (!contextMenu) return null;
    if (contextMenu.target.kind === "item") {
      return { title: contextMenu.target.item.title, actions: contextMenu.target.item.actions };
    }
    return { title: contextMenu.target.stack.label, actions: STACK_ACTIONS };
  }, [contextMenu]);

  // Stable callbacks keep views' memoized footer actions from re-registering
  // on every parent render.
  const handleRefresh = useCallback(() => cleanup.requestRefresh("full"), [cleanup.requestRefresh]);
  const handleExecute = useCallback(
    (ids: string[], dryRun: boolean) => void auto.executeSweep(ids, dryRun),
    [auto.executeSweep],
  );
  const handleOpenSettings = useCallback(
    (section?: string) => navigate("settings", section),
    [navigate],
  );
  const handleRunAuto = useCallback(() => void auto.runAutoNow(), [auto.runAutoNow]);
  const handleScanProjects = useCallback(() => {
    void scanProjects()
      .then((result) => cleanup.setProjectScan(result))
      .catch((error: unknown) => showError(errorMessage(error)));
  }, [cleanup.setProjectScan, showError]);
  const handleRevealPath = useCallback(
    (path: string) => {
      void revealPath(path)
        .then((result) => {
          if (!result.ok) showError(result.message);
        })
        .catch((error: unknown) => showError(errorMessage(error)));
    },
    [showError],
  );
  const handleUndo = useCallback(
    (reportId: string, entryId: string) => {
      void undoManualCleanup(reportId, entryId)
        .then((result) => {
          showResult(result);
          if (result.ok) {
            void auto.loadManualHistory();
            cleanup.requestRefresh("full");
          }
        })
        .catch((error: unknown) => showError(errorMessage(error)));
    },
    [auto.loadManualHistory, cleanup.requestRefresh, showError, showResult],
  );
  const handleMemory = useCallback(() => {
    if (monitoringEnabled) navigate("cleanup", "container-cleanup");
    else navigate("cleanup", "disk-health");
  }, [monitoringEnabled, navigate]);
  const handleStorage = useCallback(() => navigate("cleanup", "disk-health"), [navigate]);

  // UI-only context entries stay separate from the backend ActionSpec list.
  const contextExtras = useMemo(() => {
    if (!contextMenu || contextMenu.target.kind !== "item") return [];
    const item = contextMenu.target.item;
    const key = itemProjectKey(item);
    if (!key) return [];
    const meta = projects[key];
    return [
      {
        id: "pin",
        label: meta?.pinned ? "Unpin" : "Pin",
        onSelect: () => projectMeta.togglePin(key),
      },
      {
        id: "edit",
        label: "Edit label and note",
        onSelect: () => navigate("settings", "general"),
      },
    ];
  }, [contextMenu, projects, projectMeta, navigate]);

  const buildExport = useCallback(async () => {
    const current = settings ?? (await getSettings());
    return buildExportData({
      inventory: inventory.inventory ?? EMPTY_INVENTORY,
      cleanup_plan: cleanup.fullPlan ?? EMPTY_CLEANUP_PLAN,
      project_scan: cleanup.projectScan ?? EMPTY_PROJECT_SCAN,
      auto_cleanup_history: auto.autoHistory,
      settings: current,
    });
  }, [settings, inventory.inventory, cleanup.fullPlan, cleanup.projectScan, auto.autoHistory]);

  const handleExport = useCallback(
    (format: ExportFormat) => {
      void buildExport()
        .then((data) => downloadExport(data, format))
        .catch((error: unknown) => showError(errorMessage(error)));
    },
    [buildExport, showError],
  );
  const handleCopySummary = useCallback(() => {
    void buildExport()
      .then(copySummary)
      .then(() => show("Summary copied"))
      .catch((error: unknown) => showError(errorMessage(error)));
  }, [buildExport, show, showError]);

  const refreshProfiles = useCallback(() => {
    void listProfiles().then(setProfiles).catch(() => setProfiles([]));
  }, []);
  const handleSaveProfile = useCallback(
    (name: string) => {
      void saveProfile(name)
        .then((result) => {
          showResult(result);
          refreshProfiles();
        })
        .catch((error: unknown) => showError(errorMessage(error)));
    },
    [showResult, showError, refreshProfiles],
  );

  const setOnboarding = useCallback(
    (seen: boolean) => {
      if (!settings) return;
      void writer.saveUx({ ...settings.ux, onboarding_seen: seen });
    },
    [settings, writer.saveUx],
  );

  const finishOnboarding = useCallback(() => setOnboarding(true), [setOnboarding]);

  useEffect(() => {
    refreshProfiles();
  }, [refreshProfiles]);

  const paletteCommands = useMemo<PaletteCommand[]>(
    () => [
      { id: "home", label: "Go to Home", hint: "⌘1", run: () => navigate("inventory") },
      { id: "activity", label: "Go to Activity", hint: "⌘2", run: () => navigate("activity", "timeline") },
      { id: "ports", label: "Go to Ports", run: () => navigate("activity", "ports") },
      { id: "cleanup", label: "Go to Cleanup", hint: "⌘3", run: () => navigate("cleanup", "disk-health") },
      { id: "settings", label: "Go to Settings", hint: "⌘4", run: () => navigate("settings", "general") },
      { id: "refresh", label: "Refresh inventory", run: () => void inventory.refresh() },
    ],
    [navigate, inventory.refresh],
  );

  const openSearch = useCallback(() => {
    if (view !== "inventory") navigate("inventory");
    requestAnimationFrame(() => document.getElementById("home-search")?.focus());
  }, [navigate, view]);
  const closeOverlays = useCallback(() => {
    setPaletteOpen(false);
    setPending(null);
    setPendingBulk(null);
    setContextMenu(null);
    setLegendOpen(false);
  }, []);
  const togglePalette = useCallback(() => setPaletteOpen((open) => !open), []);
  useHotkeys({
    onView: navigate,
    onSearch: openSearch,
    onPalette: togglePalette,
    onEscape: closeOverlays,
  });

  // The same view tree is used in both surfaces; only its frame changes.
  const viewContent = (
    <>
      {view === "activity" ? (
        <ActivityView
          activeSection={activeSection ?? "timeline"}
          activity={activity.activity}
          sockets={activity.sockets}
          portsBusy={activity.portsBusy}
          onClear={activity.clear}
          onRefreshPorts={activity.refreshPorts}
          onStopPid={activity.stopByPid}
          items={inventory.inventory?.items ?? []}
          onItemAction={requestAction}
          show={show}
        />
      ) : view === "cleanup" ? (
        <CleanupView
          activeSection={activeSection ?? "disk-health"}
          plan={cleanup.fullPlan}
          scan={cleanup.projectScan}
          config={cleanupConfig}
          busy={busy}
          sweep={auto.sweep}
          lastSweep={auto.lastSweep}
          refreshing={cleanup.refreshing}
          scanProgress={cleanup.scanProgress}
          refreshedAt={cleanup.refreshedAt}
          snapshot={auto.snapshot}
          autoStatus={auto.autoStatus}
          autoConfig={settings?.auto_cleanup ?? null}
          autoHistory={auto.autoHistory}
          autoBusy={auto.autoBusy}
          manualHistory={auto.manualHistory}
          onRefresh={handleRefresh}
          onExecute={handleExecute}
          onOpenSettings={handleOpenSettings}
          onRunAuto={handleRunAuto}
          onScanProjects={handleScanProjects}
          onRevealPath={handleRevealPath}
          onUndo={handleUndo}
          onExport={handleExport}
          onCopySummary={handleCopySummary}
        >
          <DockerView
            disk={inventory.disk}
            systems={inventory.systems}
            busy={busy}
            plan={cleanup.dockerPlan}
            planLoading={cleanup.refreshing}
            refreshedAt={cleanup.refreshedAt}
            options={cleanup.cleanupOptions}
            volumes={volumes}
            onDownloadManifest={handleExportManifest}
            lastResult={lastResult}
            onOptionsChange={cleanup.setCleanupOptions}
            onRefreshPlan={() => cleanup.requestRefresh("docker")}
            onPrune={handlePrune}
          />
        </CleanupView>
      ) : view === "settings" ? (
        <SettingsView
          activeSection={activeSection ?? "general"}
          settings={settings}
          config={cleanupConfig}
          environment={environment}
          theme={theme}
          onSaveGeneral={writer.saveGeneral}
          onSaveMonitoring={writer.saveMonitoring}
          onSaveIntegrations={writer.saveIntegrations}
          onSaveCustomActions={writer.saveCustomActions}
          onSaveCleanup={writer.saveCleanup}
          onSaveUi={writer.saveUi}
          onPreviewUi={setThemePreview}
          allowPresetOverride={PRESET_OVERRIDE_ENABLED}
          showTestNotification={TEST_NOTIFICATION_ENABLED}
          onSaveWellness={writer.saveWellness}
          wellnessState={wellness.wellnessState}
          onPauseWellness={wellness.pauseWellness}
          onSnoozeWellness={wellness.snoozeNow}
          onTestNotification={wellness.testNotification}
          onPreviewSound={wellness.previewSound}
          menuBarStatus={menuBar.menuBarStatus}
          menuBarApps={menuBar.menuBarApps}
          onSaveMenuBar={writer.saveMenuBar}
          onToggleMenuBar={menuBar.toggleMenuBar}
          onRefreshMenuBarApps={menuBar.refreshMenuBarApps}
          projects={projects}
          onChangeProject={projectMeta.setMeta}
          onRemoveProject={projectMeta.removeMeta}
          onShowOnboarding={() => setOnboarding(false)}
          profiles={profiles}
          onSaveProfile={handleSaveProfile}
          onApplySettings={writer.applySettings}
          externalRevision={settingsRevision}
        />
      ) : (
        <InventoryView
          stacks={inventory.stacks}
          ungroupedServers={inventory.ungroupedServers}
          ungroupedContainers={inventory.ungroupedContainers}
          inventory={inventory.inventory}
          monitoringEnabled={monitoringEnabled}
          titleById={inventory.titleById}
          outputById={commandOutput}
          historyById={inventory.inventory?.metrics_history ?? {}}
          expandedById={surface === "detached" ? EMPTY_EXPANDED : expandedById}
          onToggleExpanded={surface === "detached" ? undefined : (id) => {
            setExpandedById((current) => ({ ...current, [id]: !current[id] }));
          }}
          selectedId={surface === "detached" ? selectedItemId : null}
          onSelectItem={surface === "detached" ? setSelectedItemId : undefined}
          recentActivity={activity.activity}
          onAction={requestAction}
          onContextMenu={openContextMenu}
          onStackContextMenu={openStackContextMenu}
          projects={projects}
          tails={logTail.tails}
          onClearLog={logTail.clear}
          onStopLog={(id) => void logTail.stop(id)}
        />
      )}
    </>
  );

  // Relations are resolved once per render for the wide detail pane, using the
  // same helpers as the list so both surfaces label edges identically.
  const selectedItem = inventory.inventory?.items.find((item) => item.id === selectedItemId) ?? null;
  const selectedPortTitles = portTitles(inventory.inventory?.items ?? []);
  const selectedRelated = selectedItem ? relatedTitles(selectedItem, inventory.titleById) : [];
  const selectedEdges = selectedItem ? dependencyEdgesFor(selectedItem, selectedPortTitles) : [];

  return (
    <div className="ui-app" data-surface={surface}>
      <Header
        view={view}
        onView={navigate}
        counts={inventory.counts}
        showContainers={monitoringEnabled}
        surface={surface}
        onDetach={() => show("Wide window opened")}
      />
      {isSectionView(view) && activeSection && (
        <SectionNav
          view={view}
          active={activeSection}
          onChange={selectSection}
          showMenuBar={environment?.os === "macos"}
          showContainers={monitoringEnabled}
        />
      )}

      {(loadError || cleanup.error) && (
        <div className="ui-note ui-note--warning" role="alert">
          {loadError ?? cleanup.error} ·{" "}
          <Button
            size="sm"
            variant="ghost"
            onClick={() => {
              if (loadError) loadInitial();
              if (cleanup.error) cleanup.retry();
            }}
          >
            Retry
          </Button>
        </div>
      )}

      {view === "inventory" && (
        <div className="ui-toolbar">
          <TextField
            id="home-search"
            className="ui-search"
            placeholder="Filter by name, project or port…"
            aria-label="Filter servers and containers"
            value={inventory.query}
            onChange={(event) => inventory.setQuery(event.target.value)}
          />
          <Select
            id="home-sort"
            className="ui-sort"
            aria-label="Sort order"
            options={SORT_OPTIONS}
            value={sort}
            onChange={(event) => writer.changeSort(event.target.value as SortPreference)}
          />
          <button
            type="button"
            className="ui-chrome-icon"
            aria-label="Status legend"
            title="Status legend"
            onClick={() => setLegendOpen(true)}
          >
            ?
          </button>
        </div>
      )}

      <div className="ui-scroll-area">
        <main
          className="ui-content"
          ref={contentRef}
          onScroll={syncScrollbar}
          aria-busy={view === "cleanup" && cleanup.refreshing}
          {...contentProps}
        >
          <WideFrame
            surface={surface}
            view={view}
            list={viewContent}
            detail={
              <DetachedDetail
                item={selectedItem}
                output={selectedItemId ? commandOutput[selectedItemId] ?? null : null}
                history={
                  selectedItemId ? inventory.inventory?.metrics_history[selectedItemId] ?? [] : []
                }
                projects={projects}
                related={selectedRelated}
                dependencyEdges={selectedEdges}
                activity={activity.activity}
                onAction={requestAction}
              />
            }
          />
        </main>
        <div className="ui-scrollbar-track" {...trackProps}>
          <div className="ui-scrollbar-thumb" {...thumbProps} />
        </div>
      </div>

      <Footer
        system={inventory.system}
        onMemory={handleMemory}
        onStorage={handleStorage}
        memoryTarget={monitoringEnabled ? "container cleanup" : "disk health"}
      />

      <ConfirmHost
        contextMenu={
          contextMenuView && contextMenu
            ? { ...contextMenuView, x: contextMenu.x, y: contextMenu.y }
            : null
        }
        pending={pending}
        bulk={bulkSheet}
        busy={busy}
        contextExtra={contextExtras}
        onContextAction={(action) => {
          if (!contextMenu) return;
          if (contextMenu.target.kind === "item") requestAction(contextMenu.target.item, action);
          else requestBulkAction(contextMenu.target.stack, action.id);
        }}
        onCloseContext={closeContextMenu}
        onConfirmItem={(includeVolumes) => {
          if (!pending) return;
          const actionId =
            pending.action.id === "prune-volumes" && !includeVolumes ? "prune" : pending.action.id;
          void runAction(pending.item, actionId).then(() => setPending(null));
        }}
        onCancelItem={() => setPending(null)}
        onConfirmBulk={() => {
          if (!pendingBulk) return;
          const { stack, actionId } = pendingBulk;
          setPendingBulk(null);
          void runBulkAction(stack, actionId);
        }}
        onCancelBulk={() => setPendingBulk(null)}
      />
      {toast && <div className="ui-toast" role="status" aria-live="polite">{toast}</div>}
      {legendOpen && <Legend onClose={() => setLegendOpen(false)} />}
      {settings && !settings.ux.onboarding_seen && (
        <Onboarding onDone={finishOnboarding} />
      )}
      {paletteOpen && (
        <Palette
          commands={paletteCommands}
          items={inventory.inventory?.items ?? []}
          projects={projects}
          onClose={() => setPaletteOpen(false)}
          onAction={(item, action) => requestAction(item, action)}
        />
      )}
    </div>
  );
}
