import type { ComponentProps } from "react";
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { CleanupView } from "./CleanupView";
import { formatBytes } from "../format";
import { cleanup, manualReport, plan, report, settings, snapshot, status } from "../test/fixtures";
import { propsFactory } from "../test/props";

// Tabs name the section, so panels no longer repeat the name as a heading.
const sectionFor = (text: string | RegExp) => screen.getByText(text).closest("section")!;

const buildProps = propsFactory<typeof CleanupView>({
  activeSection: "disk-health",
  plan,
  scan: null,
  config: cleanup,
  busy: false,
  sweep: null,
  lastSweep: null,
  refreshing: false,
  scanProgress: null,
  refreshedAt: 0,
  snapshot,
  autoStatus: status,
  autoConfig: settings.auto_cleanup,
  autoHistory: [report],
  autoBusy: false,
  manualHistory: [manualReport],
  onRefresh: vi.fn(),
  onExecute: vi.fn(),
  onOpenSettings: vi.fn(),
  onRunAuto: vi.fn(),
  onScanProjects: vi.fn(),
  onRevealPath: vi.fn(),
  onUndo: vi.fn(),
});

describe("CleanupView storage snapshot", () => {
  it("renders the compact summary and keeps the detailed sections", () => {
    render(<CleanupView {...buildProps()} />);
    const section = sectionFor("Auto cleanup");
    expect(within(section).getByText(formatBytes(snapshot.disk_free_bytes))).toBeInTheDocument();
    expect(within(section).getByText(/safe \(incl\. containers\)$/)).toBeInTheDocument();
    expect(within(section).getByText("Reclaimable by project")).toBeInTheDocument();
    expect(within(section).getByText(/Worktrees — review manually/)).toBeInTheDocument();
    expect(within(section).getByText("agent-task")).toBeInTheDocument();
  });

  it("summarises categories in one bar and one legend line", () => {
    render(<CleanupView {...buildProps()} />);
    expect(screen.getByRole("group", { name: "Reclaimable by category" })).toBeInTheDocument();
    expect(
      screen.getByText(
        `Build output ${formatBytes(1_500_000_000)} · medium · Tool caches ${formatBytes(500_000_000)} · safe`,
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("progressbar")).not.toBeInTheDocument();
  });

  it("shows a clear message when no snapshot has been captured", () => {
    render(<CleanupView {...buildProps({ snapshot: null })} />);
    expect(screen.getByText(/Loading storage snapshot/)).toBeInTheDocument();
    expect(screen.queryByText(/safe \(incl\. containers\)$/)).not.toBeInTheDocument();
    expect(screen.queryByText("Reclaimable by project")).not.toBeInTheDocument();
  });
});

describe("CleanupView project share", () => {
  const twoProjects = {
    ...snapshot,
    projects: [
      snapshot.projects[0]!,
      {
        ...snapshot.projects[0]!,
        name: "other",
        root: "/Users/eric/dev/other",
        bytes: 500_000_000,
        eligible_bytes: 250_000_000,
      },
    ],
  };

  it("sizes the bar by eligible bytes and labels it against found bytes", () => {
    const { rerender } = render(<CleanupView {...buildProps({ snapshot: twoProjects })} />);
    expect(screen.getByRole("group", { name: "Share of eligible bytes by project" })).toBeInTheDocument();
    expect(
      screen.getByRole("button", {
        name: `demo — ${formatBytes(500_000_000)} eligible · ${formatBytes(1_500_000_000)} found`,
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", {
        name: `other — ${formatBytes(250_000_000)} eligible · ${formatBytes(500_000_000)} found`,
      }),
    ).toBeInTheDocument();

    rerender(<CleanupView {...buildProps({ snapshot })} />);
    expect(screen.queryByRole("group", { name: "Share of eligible bytes by project" })).not.toBeInTheDocument();
    expect(screen.getByText(/found ·/)).toBeInTheDocument();
    expect(screen.getByText(/eligible$/)).toBeInTheDocument();
  });

  it("highlights a project when its bar chunk is selected", () => {
    render(<CleanupView {...buildProps({ snapshot: twoProjects })} />);
    const chunk = screen.getByRole("button", {
      name: `other — ${formatBytes(250_000_000)} eligible · ${formatBytes(500_000_000)} found`,
    });
    fireEvent.click(chunk);
    expect(chunk).toHaveAttribute("aria-pressed", "true");
  });
});

describe("CleanupView disk health", () => {
  it("shows storage and auto cleanup together on one screen", () => {
    render(<CleanupView {...buildProps()} />);
    expect(screen.getByText(formatBytes(snapshot.disk_free_bytes))).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Auto cleanup" })).toBeInTheDocument();
    expect(screen.getByText(/last pass/)).toBeInTheDocument();
  });
});

describe("CleanupView hosted engine panel", () => {
  it("shows the engine panel only in the container section", () => {
    const engine = <div data-testid="engine">engine panel</div>;
    const { rerender } = render(
      <CleanupView {...buildProps({ activeSection: "container-cleanup" })}>{engine}</CleanupView>,
    );
    expect(screen.getByTestId("engine")).toBeInTheDocument();
    expect(screen.queryByText(formatBytes(snapshot.disk_free_bytes))).not.toBeInTheDocument();

    rerender(<CleanupView {...buildProps()}>{engine}</CleanupView>);
    expect(screen.queryByTestId("engine")).not.toBeInTheDocument();
  });
});

describe("CleanupView dev environment", () => {
  const devProps = (overrides: Partial<ComponentProps<typeof CleanupView>> = {}) =>
    buildProps({ activeSection: "dev-environment", plan, ...overrides });

  it("uses the backend totals for the headline", () => {
    render(<CleanupView {...devProps()} />);
    expect(screen.getAllByText(formatBytes(plan.total_reclaimable_bytes)).length).toBeGreaterThan(0);
    expect(screen.getByTitle(`Including volumes: ${formatBytes(plan.total_including_volumes_bytes)}`)).toBeInTheDocument();
  });

  it("shows each target's path, source and action description", () => {
    render(<CleanupView {...devProps()} />);
    expect(screen.getAllByText(/\/Users\/eric\/dev\/demo\/node_modules/).length).toBeGreaterThan(0);
    expect(screen.getByText(/· cleanup$/)).toBeInTheDocument();
    expect(screen.getAllByText(/Move to Trash/).length).toBeGreaterThan(0);
  });

  it("lists every failure behind a disclosure instead of truncating to four", () => {
    const lastSweep = {
      ok: false,
      message: "6 failures",
      data: {
        failures: ["a", "b", "c", "d", "e", "f"],
      },
    };
    render(<CleanupView {...devProps({ lastSweep })} />);
    fireEvent.click(screen.getByText("6 failures", { selector: "summary" }));
    expect(screen.getByText("f")).toBeInTheDocument();
    expect(screen.getAllByRole("listitem")).toHaveLength(6);
  });

  it("runs a fresh project scan from the project report", () => {
    const onScanProjects = vi.fn();
    render(<CleanupView {...devProps({ onScanProjects })} />);
    fireEvent.click(screen.getByRole("button", { name: "Scan now" }));
    expect(onScanProjects).toHaveBeenCalledTimes(1);
  });

  it("lists protected projects and reveals their roots", () => {
    const onRevealPath = vi.fn();
    const scan = {
      scanned_at_unix: 1_700_000_000,
      errors: [],
      projects: [
        {
          root: "/Users/eric/dev/keepme",
          name: "keepme",
          stack: "Node.js",
          branch: "main",
          worktree: false,
          last_activity_unix: 1_699_000_000,
          idle_days: 2,
          artifacts: [],
          git_clean: true,
          excluded: true,
        },
      ],
    };
    render(<CleanupView {...devProps({ scan, onRevealPath })} />);
    fireEvent.click(screen.getByText("Project report (1)"));
    expect(screen.getByText("Protected projects (1)")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Reveal" }));
    expect(onRevealPath).toHaveBeenCalledWith("/Users/eric/dev/keepme");
  });
});

describe("CleanupView manual history", () => {
  it("offers undo only on restorable entries", () => {
    const onUndo = vi.fn();
    render(<CleanupView {...buildProps({ onUndo })} />);
    fireEvent.click(screen.getByText("Details"));
    expect(screen.getByText(/Manual runs \(1\)/)).toBeInTheDocument();
    fireEvent.click(screen.getByText("Full manifest (2)"));
    const undo = screen.getByRole("button", { name: "Undo" });
    fireEvent.click(undo);
    expect(onUndo).toHaveBeenCalledWith(manualReport.id, "entry-1");
    expect(screen.getByText(/not restorable/)).toBeInTheDocument();
  });
});

describe("CleanupView auto cleanup", () => {
  const autoProps = (overrides: Partial<ComponentProps<typeof CleanupView>> = {}) =>
    buildProps({ activeSection: "disk-health", ...overrides });

  it("shows the armed state, last pass and audit manifest", () => {
    render(<CleanupView {...autoProps()} />);
    const section = sectionFor("Trigger met");
    expect(within(section).getByText("Ready")).toBeInTheDocument();
    expect(within(section).getByText("Trigger met")).toBeInTheDocument();
    expect(within(section).getByText(/last pass/)).toBeInTheDocument();
    expect(within(section).getByText(/Auto run history/)).toBeInTheDocument();
    expect(within(section).getAllByText(/demo · dependencies/).length).toBeGreaterThan(0);
  });

  it("shows a simulated state while dry-run is on", () => {
    render(<CleanupView {...autoProps({ config: { ...cleanup, dry_run: true } })} />);
    const section = sectionFor("Simulated");
    expect(within(section).getByText("Dry-run is on in Cleanup settings")).toBeInTheDocument();
  });

  it("shows a disabled state when the saved policy is off", () => {
    render(
      <CleanupView
        {...autoProps({
          autoStatus: { ...status, enabled: false },
          autoConfig: { ...settings.auto_cleanup, enabled: false },
        })}
      />,
    );
    const section = sectionFor("Auto cleanup is off");
    expect(within(section).getByText("Disabled")).toBeInTheDocument();
    expect(within(section).getByText("Auto cleanup is off")).toBeInTheDocument();
  });

  it("reports cleanup as blocked while both monitoring areas are off", () => {
    render(
      <CleanupView {...autoProps({ autoStatus: { ...status, monitoring_off: true } })} />,
    );
    const section = sectionFor("Monitoring is off");
    expect(within(section).getByText("Blocked")).toBeInTheDocument();
    expect(within(section).getByText(/Turn on Monitoring in Settings/)).toBeInTheDocument();
  });

  it("runs a pass when the button is pressed and disables it while busy", () => {
    const onRunAuto = vi.fn();
    const { rerender } = render(<CleanupView {...autoProps({ onRunAuto })} />);
    fireEvent.click(screen.getByRole("button", { name: "Run now (safe targets)" }));
    expect(onRunAuto).toHaveBeenCalledTimes(1);

    rerender(<CleanupView {...autoProps({ onRunAuto, autoBusy: true })} />);
    expect(screen.getByRole("button", { name: "Working…" })).toBeDisabled();
  });

  it("opens Settings from the auto card", () => {
    const onOpenSettings = vi.fn();
    render(<CleanupView {...autoProps({ onOpenSettings })} />);
    const buttons = screen.getAllByRole("button", { name: "Settings" });
    fireEvent.click(buttons[0]!);
    expect(onOpenSettings).toHaveBeenCalledTimes(1);
    expect(onOpenSettings).toHaveBeenCalledWith("cleanup-config");
  });
});
