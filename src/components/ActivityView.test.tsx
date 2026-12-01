import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { ActivityView } from "./ActivityView";
import { ACTIVITY_KINDS } from "../types";
import { activityEvent, item, socket } from "../test/fixtures";
import { propsFactory } from "../test/props";

const buildProps = propsFactory<typeof ActivityView>({
  activeSection: "timeline",
  activity: [
    activityEvent({ id: "a", at_unix: 1_700_000_000 }),
    activityEvent({
      id: "b",
      kind: ACTIVITY_KINDS.HEALTH,
      title: "Health change · http://127.0.0.1:3000",
      detail: "healthy → unhealthy",
      at_unix: 1_700_000_060,
    }),
  ],
  sockets: [socket(), socket({ port: 5432, pid: 6000, addr: "::1", kind: "Unknown" })],
  portsBusy: false,
  onClear: vi.fn(),
  onRefreshPorts: vi.fn(),
  onStopPid: vi.fn(async () => ({ ok: true, message: "Stopped", data: null })),
  items: [],
  onItemAction: vi.fn(),
  show: vi.fn(),
});

describe("ActivityView timeline", () => {
  it("groups entries by day and filters by kind chip", () => {
    render(<ActivityView {...buildProps()} />);
    expect(screen.getByText("Server started · Next.js")).toBeTruthy();
    expect(screen.getByText(/Health change/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Health" }));
    expect(screen.queryByText("Server started · Next.js")).toBeNull();
    expect(screen.getByText(/Health change/)).toBeTruthy();
  });

  it("requires confirmation before clearing local history", () => {
    const onClear = vi.fn();
    render(<ActivityView {...buildProps({ onClear })} />);
    fireEvent.click(screen.getByRole("button", { name: "Clear local history…" }));
    expect(screen.getByRole("dialog")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Confirm" }));
    expect(onClear).toHaveBeenCalledOnce();
  });
});

describe("ActivityView ports", () => {
  it("flags a port owned by more than one pid", () => {
    render(<ActivityView {...buildProps({ activeSection: "ports" })} />);
    expect(screen.getAllByText("conflict")).toHaveLength(2);
    expect(screen.getByText("Postgres")).toBeTruthy();
  });

  it("confirms a stop-by-port action", async () => {
    const onStopPid = vi.fn(async () => ({ ok: true, message: "Stopped", data: null }));
    render(<ActivityView {...buildProps({ activeSection: "ports", onStopPid })} />);
    const stops = screen.getAllByRole("button", { name: "Stop" });
    fireEvent.click(stops[0]!);
    expect(screen.getByRole("dialog")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Confirm" }));
    expect(onStopPid).toHaveBeenCalledWith(5000);
  });

  it("prefers an inventory item's stop action over the PID fallback", () => {
    const onStopPid = vi.fn(async () => ({ ok: true, message: "Stopped", data: null }));
    const onItemAction = vi.fn();
    const target = item({
      fields: [{ label: "URL", value: "127.0.0.1:5432", kind: "port" }],
      actions: [
        { id: "stop", label: "Stop…", icon: null, destructive: true, needs_confirm: true, confirm_message: "Stop?" },
      ],
    });
    render(
      <ActivityView
        {...buildProps({
          activeSection: "ports",
          onStopPid,
          onItemAction,
          items: [target],
        })}
      />,
    );
    fireEvent.click(screen.getAllByRole("button", { name: "Stop" })[0]!);
    fireEvent.click(screen.getByRole("button", { name: "Confirm" }));
    expect(onItemAction).toHaveBeenCalledWith(target, target.actions[0]);
    expect(onStopPid).not.toHaveBeenCalled();
  });

  it("marks the port list busy while refreshing", () => {
    render(<ActivityView {...buildProps({ activeSection: "ports", portsBusy: true })} />);
    expect(document.querySelector('[aria-busy="true"]')).toBeTruthy();
  });
});
