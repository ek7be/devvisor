import { beforeEach, describe, expect, it, vi } from "vitest";
import { manualReport, report } from "./test/fixtures";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), listen: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: mocks.listen }));

function expectInvokeNames(mock: typeof mocks.invoke, names: string[]) {
  expect(mock.mock.calls.map((call: unknown[]) => call[0])).toEqual(names);
}

import {
  getAutoCleanupHistory,
  getAutoCleanupStatus,
  exportVolumeManifest,
  getManualCleanupHistory,
  getStorageSnapshot,
  getWellnessState,
  inspectVolumes,
  onManualCleanupFinished,
  revealPath,
  onAutoCleanupFinished,
  onAutoCleanupStarted,
  previewReminderSound,
  runAutoCleanup,
  onDeepLink,
  onLogChunk,
  onOpenPalette,
  onSettingsUpdated,
  exportSettingsBundle,
  importSettingsBundle,
  listProfiles,
  loadProfile,
  openDetachedWindow,
  saveProfile,
  stopLogStream,
  setWellnessPaused,
  snoozeWellness,
  undoManualCleanup,
} from "./api";

describe("auto-cleanup IPC", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.listen.mockResolvedValue(() => {});
  });

  it("calls the new commands with no payload", async () => {
    await getStorageSnapshot();
    await getAutoCleanupStatus();
    await getAutoCleanupHistory();
    await runAutoCleanup();

    expectInvokeNames(mocks.invoke, [
      "get_storage_snapshot",
      "get_auto_cleanup_status",
      "get_auto_cleanup_history",
      "run_auto_cleanup",
    ]);
    expect(mocks.invoke.mock.calls.every((call: unknown[]) => call.length === 1)).toBe(true);
  });

  it("registers listeners for both auto-cleanup events", () => {
    onAutoCleanupStarted(() => {});
    onAutoCleanupFinished(() => {});
    expectInvokeNames(mocks.listen, ["auto_cleanup_started", "auto_cleanup_finished"]);
  });

  it("passes the report payload to the finished handler", () => {
    const handler = vi.fn();
    onAutoCleanupFinished(handler);
    const listener = mocks.listen.mock.calls[0]?.[1] as (event: { payload: typeof report }) => void;
    listener({ payload: report });
    expect(handler).toHaveBeenCalledWith(report);
  });
});

describe("cleanup history and volume IPC", () => {
  it("calls the manual history, undo, reveal and volume commands with their payloads", async () => {
    await getManualCleanupHistory();
    await undoManualCleanup("manual-1", "entry-1");
    await undoManualCleanup("manual-2");
    await revealPath("/home/me/dev/keepme");
    await inspectVolumes();
    await exportVolumeManifest();

    expectInvokeNames(mocks.invoke, [
      "get_manual_cleanup_history",
      "undo_manual_cleanup",
      "undo_manual_cleanup",
      "reveal_path",
      "inspect_volumes",
      "export_volume_manifest",
    ]);
    expect(mocks.invoke.mock.calls[1]?.[1]).toEqual({ reportId: "manual-1", entryId: "entry-1" });
    expect(mocks.invoke.mock.calls[2]?.[1]).toEqual({ reportId: "manual-2", entryId: null });
    expect(mocks.invoke.mock.calls[3]?.[1]).toEqual({ path: "/home/me/dev/keepme" });
  });

  it("subscribes to manual cleanup finishes", () => {
    const handler = vi.fn();
    onManualCleanupFinished(handler);
    const listener = mocks.listen.mock.calls[0]?.[1] as (event: { payload: typeof manualReport }) => void;
    listener({ payload: manualReport });
    expect(handler).toHaveBeenCalledWith(manualReport);
    expect(mocks.listen.mock.calls[0]?.[0]).toBe("manual_cleanup_finished");
  });
});

describe("power-tool IPC", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.listen.mockResolvedValue(() => {});
  });

  it("calls the new commands with typed payloads", async () => {
    mocks.invoke.mockResolvedValue({ ok: true, message: "", data: null });
    await openDetachedWindow();
    await stopLogStream("server:1:3000");
    await exportSettingsBundle();
    await importSettingsBundle("{}");
    await listProfiles();
    await saveProfile("work");
    await loadProfile("work");

    expectInvokeNames(mocks.invoke, [
      "open_detached_window",
      "stop_log_stream",
      "export_settings_bundle",
      "import_settings_bundle",
      "list_profiles",
      "save_profile",
      "load_profile",
    ]);
    expect(mocks.invoke.mock.calls[1]?.[1]).toEqual({ itemId: "server:1:3000" });
    expect(mocks.invoke.mock.calls[3]?.[1]).toEqual({ text: "{}" });
    expect(mocks.invoke.mock.calls[5]?.[1]).toEqual({ name: "work" });
  });

  it("registers the new events and unwraps their payloads", () => {
    const settings = vi.fn();
    const log = vi.fn();
    const palette = vi.fn();
    const link = vi.fn();
    onSettingsUpdated(settings);
    onLogChunk(log);
    onOpenPalette(palette);
    onDeepLink(link);
    expect(mocks.listen.mock.calls.map((call: unknown[]) => call[0])).toEqual([
      "settings_updated",
      "log_chunk",
      "open_palette",
      "deep_link",
    ]);
    const emitted = { item_id: "server:1:3000", action_id: "logs", line: "x", seq: 1, done: false };
    (mocks.listen.mock.calls[1]?.[1] as (event: { payload: typeof emitted }) => void)({
      payload: emitted,
    });
    expect(log).toHaveBeenCalledWith(emitted);
    (mocks.listen.mock.calls[3]?.[1] as (event: { payload: { kind: string } }) => void)({
      payload: { kind: "open" },
    });
    expect(link).toHaveBeenCalledWith({ kind: "open" });
  });
});

describe("wellness IPC", () => {
  it("calls the reminder commands with their payloads", async () => {
    await getWellnessState();
    await setWellnessPaused(true);
    await snoozeWellness();
    await previewReminderSound("eye");

    expectInvokeNames(mocks.invoke, [
      "get_wellness_state",
      "set_wellness_paused",
      "snooze_wellness",
      "preview_reminder_sound",
    ]);
    expect(mocks.invoke.mock.calls[1]?.[1]).toEqual({ paused: true });
    expect(mocks.invoke.mock.calls[3]?.[1]).toEqual({ kind: "eye" });
  });
});
