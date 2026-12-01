import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { SettingsView } from "./SettingsView";
import { auto, cleanup, general, settings, wellness } from "../test/fixtures";
import { expectNoSaveActions } from "../test/assertions";
import { propsFactory } from "../test/props";
import { advanceAutosave, advanceHint } from "../test/timers";

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

const buildProps = propsFactory<typeof SettingsView>({
  activeSection: "cleanup-config",
  settings,
  config: cleanup,
  environment: { os: "macos", theme: "system" },
  theme: null,
  onSaveGeneral: vi.fn(),
  onSaveMonitoring: vi.fn(),
  onSaveIntegrations: vi.fn(),
  onSaveCustomActions: vi.fn(),
  onSaveCleanup: vi.fn(),
  onSaveUi: vi.fn(),
  onPreviewUi: vi.fn(),
  allowPresetOverride: true,
  showTestNotification: true,
  onSaveWellness: vi.fn(),
  wellnessState: { paused: false, snoozed_until_unix: 0, snoozed: false },
  onPauseWellness: vi.fn(),
  onSnoozeWellness: vi.fn(),
  onTestNotification: vi.fn(),
  onPreviewSound: vi.fn(),
  menuBarStatus: null,
  menuBarApps: [],
  onSaveMenuBar: vi.fn(),
  onToggleMenuBar: vi.fn(),
  onRefreshMenuBarApps: vi.fn(),
});

// Hints open on hover after a delay; advance past it and check the panel.
function hoverHint(label: string, selector: string, text: string) {
  const target =
    screen.queryByText(label)?.closest(selector) ??
    screen.queryByRole("group", { name: label });
  expect(target).not.toBeNull();
  fireEvent.mouseEnter(target!);
  advanceHint();
  expect(screen.getByRole("tooltip")).toHaveTextContent(text);
  fireEvent.mouseLeave(target!);
}

describe("SettingsView sections", () => {
  it("renders only the selected section", () => {
    render(<SettingsView {...buildProps({ activeSection: "general" })} />);
    expect(screen.getByRole("checkbox", { name: "Monitoring" })).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: /Enable automatic cleanup/ })).not.toBeInTheDocument();
  });
});

describe("SettingsView general", () => {
  it("lays out scan intervals as described rows with typeable values", () => {
    const onSaveGeneral = vi.fn();
    render(<SettingsView {...buildProps({ activeSection: "general", onSaveGeneral })} />);
    expect(screen.getByText("Seconds between full inventory scans")).toBeInTheDocument();
    expect(screen.getByText("Seconds between loopback health probes")).toBeInTheDocument();

    fireEvent.change(screen.getByRole("spinbutton", { name: "Refresh interval" }), {
      target: { value: "3" },
    });
    fireEvent.change(screen.getByRole("spinbutton", { name: "Health interval" }), {
      target: { value: "9" },
    });
    advanceAutosave();

    const saved = onSaveGeneral.mock.calls[0]?.[0];
    expect(saved.scan_interval_ms).toBe(3000);
    expect(saved.health_interval_ms).toBe(9000);
  });

  it("reveals a detailed hint when hovering each general setting", () => {
    render(<SettingsView {...buildProps({ activeSection: "general" })} />);
    expect(screen.queryByRole("button", { name: /More about/ })).not.toBeInTheDocument();

    hoverHint("Scanning", ".ui-group-heading strong", "Monitoring is one switch");
    hoverHint("Refresh interval", ".ui-setting-text strong", "A full scan re-enumerates");
    hoverHint("Health interval", ".ui-setting-text strong", "Minimum age of a cached health result");
    hoverHint("Default sort", ".ui-field__label strong", "Order used for servers and containers");
    hoverHint("Monitoring", ".ui-setting-text strong", "every background scan");
    hoverHint("Startup", ".ui-group-heading strong", "menu-bar app");
    hoverHint("Launch at login", ".ui-setting-text strong", "Registers Devvisor");
    hoverHint("Safety", ".ui-group-heading strong", "safety net");
    hoverHint("Privileged port allowlist", ".ui-field__label strong", "Ports below 1024");
    hoverHint("Allowed runtimes", ".ui-field__label strong", "Only executables named here");
  });

  it("saves the launch-at-login choice with the general settings", () => {
    const onSaveGeneral = vi.fn();
    render(
      <SettingsView {...buildProps({ activeSection: "general", onSaveGeneral })} />,
    );
    const toggle = screen.getByRole("checkbox", { name: "Launch at login" });
    expect(toggle).not.toBeChecked();
    fireEvent.click(toggle);
    advanceAutosave();
    expect(onSaveGeneral).toHaveBeenCalledTimes(1);
    expect(onSaveGeneral.mock.calls[0]?.[0].launch_at_login).toBe(true);
  });

  it("saves the single monitoring switch with the general settings", () => {
    const onSaveGeneral = vi.fn();
    render(
      <SettingsView {...buildProps({ activeSection: "general", onSaveGeneral })} />,
    );
    fireEvent.click(screen.getByRole("checkbox", { name: "Monitoring" }));
    advanceAutosave();

    expect(onSaveGeneral).toHaveBeenCalledTimes(1);
    expect(onSaveGeneral.mock.calls[0]?.[0].monitoring_enabled).toBe(false);
  });

  it("disables the scan intervals while monitoring is off", () => {
    render(
      <SettingsView
        {...buildProps({
          activeSection: "general",
          settings: {
            ...settings,
            general: { ...general, monitoring_enabled: false },
          },
        })}
      />,
    );
    expect(screen.getByRole("group", { name: "Scanning policy" })).toBeDisabled();
  });

});

describe("SettingsView hints on remaining tabs", () => {
  it("hints the appearance controls", () => {
    render(<SettingsView {...buildProps({ activeSection: "appearance" })} />);
    hoverHint("Style", ".ui-group-heading strong", "platform-inspired looks");
    hoverHint("Visual preset", ".ui-field__label strong", "development builds");
    hoverHint("Brightness", ".ui-field__label strong", "System follows your OS");
  });

  it("hints cleanup scope, dry-run and the category matrix", () => {
    render(<SettingsView {...buildProps()} />);
    hoverHint("Scope & safety", ".ui-group-heading strong", "boundaries apply");
    hoverHint("Project roots", ".ui-field__label strong", "Only folders listed here");
    hoverHint("Exclusions", ".ui-field__label strong", "Substrings that disqualify");
    hoverHint("Dry-run mode", ".ui-setting-text strong", "Cleanup is simulated");
    hoverHint("What may be removed", ".ui-group-heading strong", "matrix compares");
    hoverHint("Manual sweep", ".ui-group-heading strong", "only offers artifacts");

    const row = screen.getByRole("rowheader", { name: "Tool caches" }).querySelector("strong")!;
    fireEvent.mouseEnter(row);
    advanceHint();
    expect(screen.getByRole("tooltip")).toHaveTextContent("Download caches kept by npm");
    fireEvent.mouseLeave(row);
  });

  it("hints the automatic sweeper once its custom policy is open", () => {
    render(<SettingsView {...buildProps()} />);
    hoverHint("Automatic cleanup", ".ui-setting-text strong", "background cleanup worker");
    hoverHint("Automatic sweeper", ".ui-group-heading strong", "policy below applies");
    hoverHint("Notify when a pass finishes", ".ui-setting-text strong", "desktop notification");
    hoverHint("Preset", ".ui-field__label strong", "Gentle waits longer");

    fireEvent.click(screen.getByRole("button", { name: "Custom" }));
    hoverHint("Free storage below", ".ui-field__label strong", "at or under this threshold");
    hoverHint("Confirm low storage for", ".ui-setting-text strong", "debounce");
    hoverHint("Reclaim per pass", ".ui-setting-text strong", "Maximum bytes");
    hoverHint("Cooldown between passes", ".ui-setting-text strong", "back-to-back");
    hoverHint("Skip files changed within", ".ui-setting-text strong", "left alone even when otherwise eligible");
  });

  it("hints the wellness controls", () => {
    render(<SettingsView {...buildProps({ activeSection: "wellness" })} />);
    hoverHint("Break reminders", ".ui-setting-text strong", "local desktop reminders");
    hoverHint("This session", ".ui-setting-text strong", "menu bar");
    hoverHint("Reminder pace", ".ui-group-heading strong", "both reminder intervals");
    hoverHint("Eye break", ".ui-setting-text strong", "20-20-20 rule");
    hoverHint("Move", ".ui-setting-text strong", "stand up, stretch");
    hoverHint("Quiet hours", ".ui-setting-text strong", "cross midnight");
    hoverHint("Break length", ".ui-group-heading strong", "each break lasts");
    hoverHint("Notification sound", ".ui-setting-text strong", "two-note bell");
    hoverHint("Test notification", ".ui-setting-text strong", "sample desktop notification");
  });
});

describe("SettingsView auto cleanup", () => {
  it("renders the auto policy controls", () => {
    render(<SettingsView {...buildProps()} />);
    expect(screen.getByText("Low-storage policy.")).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: /Enable automatic cleanup/ })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: /Notify when a pass finishes/ })).toBeChecked();
    expect(screen.getByRole("button", { name: "Tool caches — automatic cleanup" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "Balanced" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("group", { name: "Auto cleanup policy" })).not.toBeDisabled();
    expectNoSaveActions();
  });

  it("disables the whole policy when auto cleanup is off", () => {
    render(
      <SettingsView
        {...buildProps({
          settings: { ...settings, auto_cleanup: { ...auto, enabled: false } },
        })}
      />,
    );
    expect(screen.getByText("Off — turn on to edit the policy.")).toBeInTheDocument();
    expect(screen.getByRole("group", { name: "Auto cleanup policy" })).toBeDisabled();
  });

  it("saves the notification preference with the rest of the policy", () => {
    const onSaveCleanup = vi.fn();
    render(<SettingsView {...buildProps({ onSaveCleanup })} />);
    fireEvent.click(screen.getByRole("checkbox", { name: /Notify when a pass finishes/ }));
    advanceAutosave();

    expect(onSaveCleanup).toHaveBeenCalledTimes(1);
    const saved = onSaveCleanup.mock.calls[0]?.[0].auto;
    expect(saved.notify_on_complete).toBe(false);
    expect(saved.threshold_gb).toBe(1);
    expect(saved.reclaim_target_gb).toBe(5);
    expect(saved.allowed_categories.artifact).toBe(true);
  });

  it("warns when dry-run blocks real auto cleanup", () => {
    render(<SettingsView {...buildProps({ config: { ...cleanup, dry_run: true } })} />);
    expect(screen.getByText(/Dry-run is on — automatic passes are simulated too/)).toBeInTheDocument();
  });

  it("shows the current trigger and cap as plain number inputs in Custom", () => {
    render(<SettingsView {...buildProps()} />);
    fireEvent.click(screen.getByRole("button", { name: "Custom" }));
    expect(screen.getByRole("spinbutton", { name: "Free storage below value" })).toHaveValue(1);
    expect(screen.getByRole("spinbutton", { name: "Max reclaim per pass" })).toHaveValue(5);
  });

  it("schedules a daily pass at the chosen local hour", () => {
    const onSaveCleanup = vi.fn();
    render(<SettingsView {...buildProps({ onSaveCleanup })} />);
    const schedule = screen.getByRole("group", { name: "Auto cleanup schedule" });
    expect(within(schedule).getByRole("button", { name: "Trigger on low storage only" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.queryByLabelText("Run at")).not.toBeInTheDocument();

    fireEvent.click(within(schedule).getByRole("button", { name: "Run once a day at the chosen hour" }));
    expect(within(schedule).getByRole("button", { name: "Run once a day at the chosen hour" })).toHaveAttribute("aria-pressed", "true");
    const hour = screen.getByLabelText("Run at");
    fireEvent.change(hour, { target: { value: "07:30" } });
    advanceAutosave();
    expect(onSaveCleanup.mock.calls[0]?.[0].auto.schedule_mode).toBe("daily");
    expect(onSaveCleanup.mock.calls[0]?.[0].auto.schedule_hour).toBe(7);
  });

  it("keeps weekly as an explicit opt-in choice", () => {
    const onSaveCleanup = vi.fn();
    render(<SettingsView {...buildProps({ onSaveCleanup })} />);
    const schedule = screen.getByRole("group", { name: "Auto cleanup schedule" });
    fireEvent.click(within(schedule).getByRole("button", { name: "Run once a week at the chosen hour" }));
    advanceAutosave();
    expect(onSaveCleanup.mock.calls[0]?.[0].auto.schedule_mode).toBe("weekly");
  });

  it("expresses debounce as a duration and saves the tick count", () => {
    const onSaveCleanup = vi.fn();
    render(<SettingsView {...buildProps({ onSaveCleanup })} />);
    fireEvent.click(screen.getByRole("button", { name: "Custom" }));
    fireEvent.click(screen.getByRole("button", { name: "5 min" }));
    advanceAutosave();
    expect(onSaveCleanup.mock.calls[0]?.[0].auto.low_ticks_required).toBe(10);
  });

  it("saves the cooldown chosen from the segmented control", () => {
    const onSaveCleanup = vi.fn();
    render(<SettingsView {...buildProps({ onSaveCleanup })} />);
    fireEvent.click(screen.getByRole("button", { name: "Custom" }));
    fireEvent.click(screen.getByRole("button", { name: "24 h" }));
    advanceAutosave();
    expect(onSaveCleanup.mock.calls[0]?.[0].auto.cooldown_hours).toBe(24);
  });

  it("adjusts the recent-file guard with the stepper", () => {
    const onSaveCleanup = vi.fn();
    render(<SettingsView {...buildProps({ onSaveCleanup })} />);
    fireEvent.click(screen.getByRole("button", { name: "Custom" }));
    fireEvent.click(screen.getByRole("button", { name: "Increase Recent-file guard" }));
    advanceAutosave();
    expect(onSaveCleanup.mock.calls[0]?.[0].auto.recent_mtime_guard_minutes).toBe(35);
  });

  it("saves the per-pass cap from its number input", () => {
    const onSaveCleanup = vi.fn();
    render(<SettingsView {...buildProps({ onSaveCleanup })} />);
    fireEvent.click(screen.getByRole("button", { name: "Custom" }));
    fireEvent.change(screen.getByRole("spinbutton", { name: "Max reclaim per pass" }), {
      target: { value: "8" },
    });
    advanceAutosave();
    expect(onSaveCleanup.mock.calls[0]?.[0].auto.reclaim_target_gb).toBe(8);
  });

  it("reveals the fine-tuning controls only for Custom", () => {
    render(<SettingsView {...buildProps()} />);
    expect(
      screen.queryByRole("spinbutton", { name: "Free storage below value" }),
    ).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Custom" }));
    expect(
      screen.getByRole("spinbutton", { name: "Free storage below value" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Increase Recent-file guard" })).toBeInTheDocument();
  });

  it("applies a preset to every policy number in one choice", () => {
    const onSaveCleanup = vi.fn();
    render(
      <SettingsView
        {...buildProps({
          settings: {
            ...settings,
            auto_cleanup: {
              ...auto,
              threshold_gb: 3.5,
              reclaim_target_gb: 12,
              low_ticks_required: 4,
              cooldown_hours: 48,
              recent_mtime_guard_minutes: 45,
            },
          },
          onSaveCleanup,
        })}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Balanced" }));
    advanceAutosave();
    const saved = onSaveCleanup.mock.calls[0]?.[0].auto;
    expect(saved.threshold_gb).toBe(1);
    expect(saved.reclaim_target_gb).toBe(5);
    expect(saved.low_ticks_required).toBe(2);
    expect(saved.cooldown_hours).toBe(12);
    expect(saved.recent_mtime_guard_minutes).toBe(30);
  });

  it("leaves notifications and categories alone when a preset changes", () => {
    const onSaveCleanup = vi.fn();
    render(
      <SettingsView
        {...buildProps({
          settings: {
            ...settings,
            auto_cleanup: {
              ...auto,
              notify_on_complete: false,
              allowed_categories: { ...auto.allowed_categories, artifact: false },
            },
          },
          onSaveCleanup,
        })}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Aggressive" }));
    advanceAutosave();
    const saved = onSaveCleanup.mock.calls[0]?.[0].auto;
    expect(saved.threshold_gb).toBe(0.5);
    expect(saved.notify_on_complete).toBe(false);
    expect(saved.allowed_categories.artifact).toBe(false);
  });

});

describe("SettingsView merged cleanup section", () => {
  it("saves the sweeper and the auto policy from one footer action", () => {
    const onSaveCleanup = vi.fn();
    render(<SettingsView {...buildProps({ onSaveCleanup })} />);
    fireEvent.click(screen.getByRole("checkbox", { name: "Dry-run mode" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "Notify when a pass finishes" }));
    advanceAutosave();

    expect(onSaveCleanup).toHaveBeenCalledTimes(1);
    expect(onSaveCleanup.mock.calls[0]?.[0].config.dry_run).toBe(true);
    expect(onSaveCleanup.mock.calls[0]?.[0].auto.notify_on_complete).toBe(false);
  });

  it("toggles a coarse manual category and its auto counterpart independently", () => {
    const onSaveCleanup = vi.fn();
    render(<SettingsView {...buildProps({ onSaveCleanup })} />);
    fireEvent.click(screen.getByRole("button", { name: "Tool caches — manual sweep" }));
    fireEvent.click(screen.getByRole("button", { name: "Tool caches — automatic cleanup" }));
    advanceAutosave();

    const savedCleanup = onSaveCleanup.mock.calls[0]?.[0].config;
    expect(savedCleanup.enabled["cache:npm"]).toBe(false);
    expect(savedCleanup.enabled["cache:pnpm"]).toBe(false);
    const savedAuto = onSaveCleanup.mock.calls[0]?.[0].auto;
    expect(savedAuto.allowed_categories.cache).toBe(false);
    expect(savedAuto.allowed_categories.artifact).toBe(true);
  });

  it("keeps newlines and spaces while typing paths, parsing only on save", () => {
    const onSaveCleanup = vi.fn();
    render(<SettingsView {...buildProps({ onSaveCleanup })} />);
    const roots = screen.getByRole("textbox", { name: /Project roots/ });
    const typed = "/Users/me/My Dev\n/Users/me/work\n";
    fireEvent.change(roots, { target: { value: typed } });
    expect(roots).toHaveValue(typed);

    const exclusions = screen.getByRole("textbox", { name: /Exclusions/ });
    fireEvent.change(exclusions, { target: { value: "node_modules \r\n.DS_Store" } });
    advanceAutosave();

    const saved = onSaveCleanup.mock.calls[0]?.[0].config;
    expect(saved.roots).toEqual(["/Users/me/My Dev", "/Users/me/work"]);
    expect(saved.exclusions).toEqual(["node_modules", ".DS_Store"]);
  });

  it("shows OS-shaped path hints", () => {
    render(
      <SettingsView
        {...buildProps({ environment: { os: "windows", theme: "system" } })}
      />,
    );
    expect(screen.getByRole("textbox", { name: /Project roots/ })).toHaveAttribute(
      "placeholder",
      "C:\\Users\\me\\dev",
    );
    expect(
      screen.getByText("one substring per line — \\ and / both match folder separators"),
    ).toBeInTheDocument();
  });

  it("never offers high-risk categories to automatic cleanup", () => {
    render(<SettingsView {...buildProps()} />);
    expect(screen.queryByRole("button", { name: "Git worktrees — automatic cleanup" })).not.toBeInTheDocument();
    expect(
      screen.getByRole("img", {
        name: "Git worktrees — automatic cleanup — never removed automatically",
      }),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Git worktrees — manual sweep" })).toBeInTheDocument();
    expect(
      screen.getByRole("img", { name: "Build output — manual sweep — always included" }),
    ).toBeInTheDocument();
  });

  it("lays out idle thresholds as described rows with typeable values", () => {
    const onSaveCleanup = vi.fn();
    render(<SettingsView {...buildProps({ onSaveCleanup })} />);
    expect(screen.getByText("Days a project's build output must stay untouched")).toBeInTheDocument();
    expect(screen.getByText("Days a venv or Python cache must stay untouched")).toBeInTheDocument();

    fireEvent.change(screen.getByRole("spinbutton", { name: "Idle days" }), { target: { value: "30" } });
    fireEvent.change(screen.getByRole("spinbutton", { name: "Python idle days" }), {
      target: { value: "45" },
    });
    advanceAutosave();

    const saved = onSaveCleanup.mock.calls[0]?.[0].config;
    expect(saved.idle_days).toBe(30);
    expect(saved.python_idle_days).toBe(45);
  });

  it("puts one master switch above the Automatic sweeper policy", () => {
    render(<SettingsView {...buildProps()} />);
    const toggle = screen.getByRole("checkbox", { name: "Enable automatic cleanup" });
    expect(toggle.closest(".ui-setting-row")).not.toBeNull();
    expect(toggle.closest(".ui-group")).toBeNull();
    expect(screen.getByText("Low-storage policy.")).toBeInTheDocument();
  });
});

describe("SettingsView appearance", () => {
  it("shows which preset Auto resolves to without Save or Reset buttons", () => {
    render(<SettingsView {...buildProps({ activeSection: "appearance" })} />);
    expect(screen.getByText(/Following this computer's OS \(macos\)/)).toBeInTheDocument();
    expect(screen.getByText(/macOS · modern · (light|dark)/)).toBeInTheDocument();
    expectNoSaveActions();
  });

  it("saves an explicit preset and forced mode", () => {
    const onSaveUi = vi.fn();
    render(<SettingsView {...buildProps({ activeSection: "appearance", onSaveUi })} />);
    fireEvent.click(screen.getByRole("button", { name: "Linux" }));
    fireEvent.click(screen.getByRole("button", { name: "Dark" }));
    advanceAutosave();
    expect(onSaveUi).toHaveBeenCalledWith({ preset: "linux", mode: "dark" });
  });

  it("previews each preset and brightness change as it is clicked", () => {
    const onPreviewUi = vi.fn();
    render(
      <SettingsView {...buildProps({ activeSection: "appearance", onPreviewUi })} />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Linux" }));
    fireEvent.click(screen.getByRole("button", { name: "Dark" }));
    expect(onPreviewUi.mock.calls.map((call) => call[0])).toEqual([
      { preset: "linux", mode: "system" },
      { preset: "linux", mode: "dark" },
    ]);
  });

  it("commits a pending appearance change when leaving the tab", () => {
    const onSaveUi = vi.fn();
    const props = buildProps({ activeSection: "appearance", onSaveUi });
    const { rerender } = render(<SettingsView {...props} />);
    fireEvent.click(screen.getByRole("button", { name: "Windows" }));
    expect(onSaveUi).not.toHaveBeenCalled();

    rerender(<SettingsView {...props} activeSection="general" />);
    expect(onSaveUi).toHaveBeenCalledWith({ preset: "windows", mode: "system" });
  });

  it("hides the visual preset picker when overrides are disabled", () => {
    render(
      <SettingsView
        {...buildProps({ activeSection: "appearance", allowPresetOverride: false })}
      />,
    );
    expect(screen.queryByRole("group", { name: "Visual preset" })).not.toBeInTheDocument();
    expect(screen.getByRole("group", { name: "Brightness" })).toBeInTheDocument();
  });

  it("uses the platform preset even if a dev build saved an explicit one", () => {
    render(
      <SettingsView
        {...buildProps({
          activeSection: "appearance",
          allowPresetOverride: false,
          settings: { ...settings, ui: { preset: "windows", mode: "dark" } },
          environment: { os: "linux", theme: "system" },
        })}
      />,
    );
    expect(screen.getByText("Linux · Ubuntu / Omarchy · dark")).toBeInTheDocument();
  });
});

describe("SettingsView wellness", () => {
  it("renders both reminders and the session controls", () => {
    render(<SettingsView {...buildProps({ activeSection: "wellness" })} />);
    expect(screen.getByRole("checkbox", { name: "Enable break reminders" })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Enable eye break reminder" })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Enable move reminder" })).toBeChecked();
    expect(screen.getByRole("button", { name: "Standard" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByText("Eyes every 20 min · Move every 60 min")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Pause" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Snooze 1 hour" })).toBeInTheDocument();
    expectNoSaveActions();
  });

  it("derives the active pace from saved intervals", () => {
    render(
      <SettingsView
        {...buildProps({
          activeSection: "wellness",
          settings: {
            ...settings,
            wellness: { ...wellness, eye_interval_minutes: 30, move_interval_minutes: 90 },
          },
        })}
      />,
    );
    expect(screen.getByRole("button", { name: "Gentle" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByText("Eyes every 30 min · Move every 90 min")).toBeInTheDocument();
  });

  it("saves the intervals set by a preset", () => {
    const onSaveWellness = vi.fn();
    render(
      <SettingsView {...buildProps({ activeSection: "wellness", onSaveWellness })} />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Frequent" }));
    expect(screen.getByText("Eyes every 15 min · Move every 30 min")).toBeInTheDocument();
    advanceAutosave();
    expect(onSaveWellness).toHaveBeenCalledWith(
      expect.objectContaining({ eye_interval_minutes: 15, move_interval_minutes: 30 }),
    );
  });

  it("reads a hand-tuned config as Custom and reveals the interval steppers", () => {
    render(
      <SettingsView
        {...buildProps({
          activeSection: "wellness",
          settings: {
            ...settings,
            wellness: { ...wellness, eye_interval_minutes: 25 },
          },
        })}
      />,
    );
    expect(screen.getByRole("button", { name: "Custom" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "Increase Eye break interval" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Increase Move interval" })).toBeInTheDocument();
  });

  it("saves edited intervals and quiet hours together in Custom", () => {
    const onSaveWellness = vi.fn();
    render(
      <SettingsView {...buildProps({ activeSection: "wellness", onSaveWellness })} />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Custom" }));
    fireEvent.click(screen.getByRole("button", { name: "Increase Eye break interval" }));
    fireEvent.click(screen.getByRole("button", { name: "Decrease Move interval" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "Enable quiet hours" }));
    expect(screen.getByText("22:00 – 07:00")).toBeInTheDocument();
    expect(screen.getByText("until 07:00 next day")).toBeInTheDocument();
    fireEvent.keyDown(screen.getByRole("slider", { name: "Quiet from" }), { key: "ArrowLeft" });
    advanceAutosave();

    const saved = onSaveWellness.mock.calls[0]?.[0];
    expect(saved.eye_interval_minutes).toBe(21);
    expect(saved.move_interval_minutes).toBe(59);
    expect(saved.quiet_hours_enabled).toBe(true);
    expect(saved.quiet_start_minute).toBe(21 * 60 + 45);
    expect(saved.quiet_end_minute).toBe(7 * 60);
  });

  it("saves the break lengths used by the menu-bar countdown", () => {
    const onSaveWellness = vi.fn();
    render(
      <SettingsView {...buildProps({ activeSection: "wellness", onSaveWellness })} />,
    );
    expect(screen.getByText("Look about 20 feet away for 20 seconds")).toBeInTheDocument();
    expect(screen.getByText("Stand up, stretch, and walk it off for 5 min")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Increase Eye rest length" }));
    fireEvent.click(screen.getByRole("button", { name: "Increase Walk break length" }));
    expect(screen.getByText("Look about 20 feet away for 21 seconds")).toBeInTheDocument();
    expect(screen.getByText("Stand up, stretch, and walk it off for 6 min")).toBeInTheDocument();

    advanceAutosave();
    expect(onSaveWellness).toHaveBeenCalledWith(
      expect.objectContaining({ eye_break_seconds: 21, move_break_minutes: 6 }),
    );
  });

  it("forwards pause and snooze actions", () => {
    const onPauseWellness = vi.fn();
    const onSnoozeWellness = vi.fn();
    render(
      <SettingsView
        {...buildProps({
          activeSection: "wellness",
          wellnessState: { paused: false, snoozed_until_unix: 0, snoozed: false },
          onPauseWellness,
          onSnoozeWellness,
        })}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Pause" }));
    fireEvent.click(screen.getByRole("button", { name: "Snooze 1 hour" }));
    expect(onPauseWellness).toHaveBeenCalledWith(true);
    expect(onSnoozeWellness).toHaveBeenCalledTimes(1);
  });

  it("forwards the test notification action when enabled", () => {
    const onTestNotification = vi.fn();
    render(
      <SettingsView
        {...buildProps({ activeSection: "wellness", showTestNotification: true, onTestNotification })}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Send test" }));
    expect(onTestNotification).toHaveBeenCalledTimes(1);
  });

  it("hides the test notification action in production builds", () => {
    render(
      <SettingsView {...buildProps({ activeSection: "wellness", showTestNotification: false })} />,
    );
    expect(screen.queryByRole("button", { name: "Send test" })).not.toBeInTheDocument();
    expect(screen.queryByText("Test notification")).not.toBeInTheDocument();
  });

  it("saves the opt-in sound setting and enables previews with it", () => {
    const onSaveWellness = vi.fn();
    render(
      <SettingsView {...buildProps({ activeSection: "wellness", onSaveWellness })} />,
    );
    const sound = screen.getByRole("checkbox", { name: "Enable reminder sound" });
    expect(sound).not.toBeChecked();
    expect(screen.getByRole("button", { name: "Preview eye break sound" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Preview move sound" })).toBeDisabled();

    fireEvent.click(sound);
    expect(screen.getByRole("button", { name: "Preview eye break sound" })).not.toBeDisabled();
    advanceAutosave();
    expect(onSaveWellness.mock.calls[0]?.[0].sound_enabled).toBe(true);
  });

  it("forwards sound previews for both chimes", () => {
    const onPreviewSound = vi.fn();
    render(
      <SettingsView
        {...buildProps({
          activeSection: "wellness",
          settings: { ...settings, wellness: { ...wellness, sound_enabled: true } },
          onPreviewSound,
        })}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Preview eye break sound" }));
    fireEvent.click(screen.getByRole("button", { name: "Preview move sound" }));
    expect(onPreviewSound.mock.calls).toEqual([["eye"], ["move"]]);
  });
});

describe("SettingsView autosave", () => {
  it("does not write until the user changes something", () => {
    const onSaveGeneral = vi.fn();
    render(<SettingsView {...buildProps({ activeSection: "general", onSaveGeneral })} />);
    advanceAutosave();
    expect(onSaveGeneral).not.toHaveBeenCalled();
  });

  it("coalesces rapid edits into one write with the latest value", () => {
    const onSaveGeneral = vi.fn();
    render(<SettingsView {...buildProps({ activeSection: "general", onSaveGeneral })} />);
    const refresh = screen.getByRole("spinbutton", { name: "Refresh interval" });
    fireEvent.change(refresh, { target: { value: "3" } });
    fireEvent.change(refresh, { target: { value: "4" } });
    act(() => vi.advanceTimersByTime(300));
    fireEvent.change(refresh, { target: { value: "5" } });
    advanceAutosave();

    expect(onSaveGeneral).toHaveBeenCalledTimes(1);
    expect(onSaveGeneral.mock.calls[0]?.[0].scan_interval_ms).toBe(5000);
  });

  it("saves parsed free-text fields after the user pauses", () => {
    const onSaveCleanup = vi.fn();
    render(<SettingsView {...buildProps({ onSaveCleanup })} />);
    const roots = screen.getByRole("textbox", { name: /Project roots/ });
    fireEvent.change(roots, { target: { value: "/Users/me/dev\n/Users/me/work" } });
    expect(roots).toHaveValue("/Users/me/dev\n/Users/me/work");
    advanceAutosave();

    expect(onSaveCleanup).toHaveBeenCalledTimes(1);
    expect(onSaveCleanup.mock.calls[0]?.[0].config.roots).toEqual(["/Users/me/dev", "/Users/me/work"]);
  });

  it("commits pending changes when the settings view unmounts", () => {
    const onSaveWellness = vi.fn();
    const { unmount } = render(
      <SettingsView {...buildProps({ activeSection: "wellness", onSaveWellness })} />,
    );
    fireEvent.click(screen.getByRole("checkbox", { name: "Enable break reminders" }));
    expect(onSaveWellness).not.toHaveBeenCalled();
    unmount();
    expect(onSaveWellness).toHaveBeenCalledWith(expect.objectContaining({ enabled: false }));
  });

  it("renders the macOS menu bar engine and lets apps be selected for hiding", () => {
    const onSaveMenuBar = vi.fn();
    const onToggleMenuBar = vi.fn();
    render(
      <SettingsView
        {...buildProps({
          activeSection: "menu-bar",
          onSaveMenuBar,
          onToggleMenuBar,
          menuBarStatus: {
            supported: true,
            mode: "native",
            active: true,
            collapsed: false,
            detail: "native engine",
          },
          menuBarApps: [
            { bundle_id: "com.example.terminal", name: "Terminal" },
            { bundle_id: "com.example.notes", name: "Notes" },
          ],
        })}
      />,
    );

    expect(screen.getByText("native")).toBeTruthy();
    fireEvent.click(screen.getByRole("checkbox", { name: "Hide Notes" }));
    advanceAutosave();
    expect(onSaveMenuBar).toHaveBeenCalledWith(
      expect.objectContaining({ hidden_bundles: ["com.example.notes"] }),
    );

    // The switch is the persisted state: it hides immediately, is saved, and
    // has no separate "Right now" / "on launch" companion toggle.
    expect(
      screen.queryByRole("checkbox", { name: "Hide menu bar icons on launch" }),
    ).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("checkbox", { name: "Enable menu bar hiding" }));
    expect(onToggleMenuBar).toHaveBeenCalledWith(true);
    advanceAutosave();
    expect(onSaveMenuBar).toHaveBeenCalledWith(expect.objectContaining({ enabled: true }));
  });
});
