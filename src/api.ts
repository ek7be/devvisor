import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  ActivityEvent,
  ActionResult,
  AutoCleanupReport,
  AutoCleanupStatus,
  CleanupConfig,
  CleanupPlan,
  CleanupProgress,
  CleanupSnapshot,
  DeepLinkEvent,
  DiskUsage,
  Inventory,
  LogChunk,
  ManualCleanupReport,
  MenuBarApp,
  MenuBarStatus,
  ProjectScan,
  Settings,
  SettingsImportPreview,
  SocketView,
  StorageSnapshot,
  SystemMetrics,
  UiEnvironment,
  VolumeInfo,
  WellnessState,
} from "./types";

/** Commands and events share two helpers so argument shapes and payload
 *  unwrapping are defined once; every export below stays named and typed. */
function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return args === undefined ? invoke<T>(command) : invoke<T>(command, args);
}

function subscribe<T>(event: string, handler: (payload: T) => void) {
  return listen<T>(event, (emitted) => handler(emitted.payload));
}

/** OS and native theme hint used to pick the default appearance once. */
export async function getUiEnvironment(): Promise<UiEnvironment> {
  return call<UiEnvironment>("get_ui_environment");
}

export async function listInventory(): Promise<Inventory> {
  return call<Inventory>("list_inventory");
}

export async function getActivity(
  limit?: number,
  kind?: string,
): Promise<ActivityEvent[]> {
  return call<ActivityEvent[]>("get_activity", { limit, kind });
}

export async function clearActivity(): Promise<ActionResult> {
  return call<ActionResult>("clear_activity");
}

export async function listSockets(): Promise<SocketView[]> {
  return call<SocketView[]>("list_sockets");
}

export async function stopPid(pid: number): Promise<ActionResult> {
  return call<ActionResult>("stop_pid", { pid });
}

export async function getDiskUsage(): Promise<DiskUsage> {
  return call<DiskUsage>("get_disk_usage");
}

export async function getSystemMetrics(): Promise<SystemMetrics> {
  return call<SystemMetrics>("get_system_metrics");
}

export async function previewCleanup(
  params: Record<string, string> = {},
): Promise<CleanupPlan> {
  return call<CleanupPlan>("preview_cleanup", { params });
}

export async function executeAction(
  itemId: string,
  actionId: string,
  params: Record<string, string> = {},
  force = false,
): Promise<ActionResult> {
  return call<ActionResult>("execute_action", { itemId, actionId, params, force });
}

export async function getCleanupSnapshot(): Promise<CleanupSnapshot> {
  return call<CleanupSnapshot>("get_cleanup_snapshot");
}

export async function refreshCleanup(
  params: Record<string, string> = {},
): Promise<void> {
  await call("refresh_cleanup", { params });
}

export async function getSettings(): Promise<Settings> {
  return call<Settings>("get_settings");
}

export async function updateSettings(settings: Settings): Promise<ActionResult> {
  return call<ActionResult>("update_settings", { settings });
}

export async function getCleanupConfig(): Promise<CleanupConfig> {
  return call<CleanupConfig>("get_cleanup_config");
}

export async function updateCleanupConfig(config: CleanupConfig): Promise<ActionResult> {
  return call<ActionResult>("update_cleanup_config", { config });
}

export async function scanProjects(force = false): Promise<ProjectScan> {
  return call<ProjectScan>("scan_projects", { force });
}

export async function executeCleanup(
  targetIds: string[],
  dryRun: boolean,
): Promise<ActionResult> {
  return call<ActionResult>("execute_cleanup", { targetIds, dryRun });
}

export async function getStorageSnapshot(): Promise<StorageSnapshot> {
  return call<StorageSnapshot>("get_storage_snapshot");
}

export async function getAutoCleanupStatus(): Promise<AutoCleanupStatus> {
  return call<AutoCleanupStatus>("get_auto_cleanup_status");
}

export async function getAutoCleanupHistory(): Promise<AutoCleanupReport[]> {
  return call<AutoCleanupReport[]>("get_auto_cleanup_history");
}

export async function runAutoCleanup(): Promise<AutoCleanupReport> {
  return call<AutoCleanupReport>("run_auto_cleanup");
}

export async function getManualCleanupHistory(): Promise<ManualCleanupReport[]> {
  return call<ManualCleanupReport[]>("get_manual_cleanup_history");
}

/** Undo one restorable entry, or every restorable entry when no id is given. */
export async function undoManualCleanup(
  reportId: string,
  entryId?: string,
): Promise<ActionResult> {
  return call<ActionResult>("undo_manual_cleanup", { reportId, entryId: entryId ?? null });
}

/** Open a protected or excluded root in the OS file manager. */
export async function revealPath(path: string): Promise<ActionResult> {
  return call<ActionResult>("reveal_path", { path });
}

/** Read-only volume listing for the pre-prune manifest. */
export async function inspectVolumes(): Promise<VolumeInfo[]> {
  return call<VolumeInfo[]>("inspect_volumes");
}

/** Write the current volume list to a timestamped JSON file in app-data. */
export async function exportVolumeManifest(): Promise<ActionResult> {
  return call<ActionResult>("export_volume_manifest");
}

export async function getWellnessState(): Promise<WellnessState> {
  return call<WellnessState>("get_wellness_state");
}

export async function sendTestNotification(): Promise<ActionResult> {
  return call<ActionResult>("send_test_notification");
}

/** Audition one of the two reminder chimes from Settings. */
export async function previewReminderSound(kind: "eye" | "move"): Promise<ActionResult> {
  return call<ActionResult>("preview_reminder_sound", { kind });
}

export async function setWellnessPaused(paused: boolean): Promise<ActionResult> {
  return call<ActionResult>("set_wellness_paused", { paused });
}

export async function snoozeWellness(): Promise<ActionResult> {
  return call<ActionResult>("snooze_wellness");
}

export async function getMenuBarState(): Promise<MenuBarStatus> {
  return call<MenuBarStatus>("get_menu_bar_state");
}

export async function listMenuBarApps(): Promise<MenuBarApp[]> {
  return call<MenuBarApp[]>("list_menu_bar_apps");
}

export async function setMenuBarCollapsed(collapsed: boolean): Promise<ActionResult> {
  return call<ActionResult>("set_menu_bar_collapsed", { collapsed });
}

export async function hideWindow(): Promise<void> {
  await call("hide_window");
}

/** Reveal (or create) the wide companion surface. */
export async function openDetachedWindow(): Promise<ActionResult> {
  return call<ActionResult>("open_detached_window");
}

/** Collapse the wide surface back to the menu-bar popover (hidden, not closed). */
export async function collapseDetachedWindow(): Promise<ActionResult> {
  return call<ActionResult>("collapse_detached_window");
}

/** Ask the current lifecycle stream for one item to stop. */
export async function stopLogStream(itemId: string): Promise<ActionResult> {
  return call<ActionResult>("stop_log_stream", { itemId });
}

export async function exportSettingsBundle(): Promise<string> {
  return call<string>("export_settings_bundle");
}

export async function importSettingsBundle(text: string): Promise<SettingsImportPreview> {
  return call<SettingsImportPreview>("import_settings_bundle", { text });
}

export async function listProfiles(): Promise<string[]> {
  return call<string[]>("list_profiles");
}

export async function saveProfile(name: string): Promise<ActionResult> {
  return call<ActionResult>("save_profile", { name });
}

export async function loadProfile(name: string): Promise<SettingsImportPreview> {
  return call<SettingsImportPreview>("load_profile", { name });
}

export function onInventory(handler: (inventory: Inventory) => void) {
  return subscribe<Inventory>("inventory_updated", handler);
}

export function onActivity(handler: (event: ActivityEvent) => void) {
  return subscribe<ActivityEvent>("activity_updated", handler);
}

export function onActionFinished(handler: (result: ActionResult) => void) {
  return subscribe<ActionResult>("action_finished", handler);
}

export function onSystemMetrics(handler: (metrics: SystemMetrics) => void) {
  return subscribe<SystemMetrics>("system_metrics_updated", handler);
}

export function onCleanupProgress(handler: (progress: CleanupProgress) => void) {
  return subscribe<CleanupProgress>("cleanup_progress", handler);
}

export function onOpenSettings(handler: () => void) {
  return listen("open_settings", () => handler());
}

/** Safety notices from the menu-bar hiding engine (e.g. a refused collapse). */
export function onMenuBarNotice(handler: (message: string) => void) {
  return subscribe<string>("menu_bar_notice", handler);
}

export function onCleanupPlanUpdated(
  handler: (payload: { scope: string; plan: CleanupPlan }) => void,
) {
  return subscribe<{ scope: string; plan: CleanupPlan }>("cleanup_plan_updated", handler);
}

export function onCleanupScanUpdated(handler: (scan: ProjectScan) => void) {
  return subscribe<ProjectScan>("cleanup_scan_updated", handler);
}

export function onCleanupScanProgress(handler: (progress: CleanupProgress) => void) {
  return subscribe<CleanupProgress>("cleanup_scan_progress", handler);
}

export function onCleanupRefreshFinished(handler: () => void) {
  return listen("cleanup_refresh_finished", () => handler());
}

export function onAutoCleanupStarted(handler: (payload: { triggered_by: string }) => void) {
  return subscribe<{ triggered_by: string }>("auto_cleanup_started", handler);
}

export function onAutoCleanupFinished(handler: (report: AutoCleanupReport) => void) {
  return subscribe<AutoCleanupReport>("auto_cleanup_finished", handler);
}

export function onManualCleanupFinished(handler: (report: ManualCleanupReport) => void) {
  return subscribe<ManualCleanupReport>("manual_cleanup_finished", handler);
}

/** Saved envelope broadcast after every settings write (all open windows). */
export function onSettingsUpdated(handler: (settings: Settings) => void) {
  return subscribe<Settings>("settings_updated", handler);
}

export function onLogChunk(handler: (chunk: LogChunk) => void) {
  return subscribe<LogChunk>("log_chunk", handler);
}

/** Global ⌘/Ctrl+K and the tray palette item. */
export function onOpenPalette(handler: () => void) {
  return listen("open_palette", () => handler());
}

/** Validated `devvisor://` navigation request. */
export function onDeepLink(handler: (link: DeepLinkEvent) => void) {
  return subscribe<DeepLinkEvent>("deep_link", handler);
}
