import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { Palette, fuzzyScore } from "./Palette";
import { item } from "../test/fixtures";
import type { ActionSpec } from "../types";

const stop: ActionSpec = {
  id: "stop",
  label: "Stop",
  icon: null,
  destructive: true,
  needs_confirm: true,
  confirm_message: "Stop it?",
};
const open: ActionSpec = {
  id: "open",
  label: "Open",
  icon: null,
  destructive: false,
  needs_confirm: false,
  confirm_message: null,
};

describe("command palette", () => {
  it("scores exact, prefix and sparse matches in that order", () => {
    expect(fuzzyScore("Home", "home")!).toBeLessThan(fuzzyScore("Home", "ho")!);
    expect(fuzzyScore("Home", "ho")!).toBeLessThan(fuzzyScore("Home", "hm")!);
    expect(fuzzyScore("Home", "xyz")).toBeNull();
  });

  it("puts pinned item actions first and filters by fuzzy label", () => {
    const pinned = item({
      id: "server:1:3000",
      title: "Pinned API",
      actions: [open],
      fields: [{ label: "Project", value: "/work/pinned", kind: "path" }],
    });
    const other = item({
      id: "server:2:3001",
      title: "Dashboard",
      actions: [open],
      fields: [{ label: "Project", value: "/work/other", kind: "path" }],
    });
    render(
      <Palette
        commands={[{ id: "home", label: "Go to Home", run: () => {} }]}
        items={[other, pinned]}
        projects={{
          "/work/pinned": { pinned: true, label: "", color: "", note: "" },
        }}
        onClose={() => {}}
        onAction={() => {}}
      />,
    );
    const options = screen.getAllByRole("option");
    expect(options[0]).toHaveTextContent("Pinned API");
    expect(options[0]).toHaveTextContent("★");

    fireEvent.change(screen.getByRole("textbox", { name: "Search commands" }), {
      target: { value: "dash" },
    });
    const filtered = screen.getAllByRole("option");
    expect(filtered).toHaveLength(1);
    expect(filtered[0]).toHaveTextContent("Dashboard");
  });

  it("navigates with arrows, runs on Enter and closes on Escape", () => {
    const run = vi.fn();
    const onClose = vi.fn();
    render(
      <Palette
        commands={[
          { id: "a", label: "First", run },
          { id: "b", label: "Second", run: vi.fn() },
        ]}
        items={[]}
        projects={{}}
        onClose={onClose}
        onAction={() => {}}
      />,
    );
    const dialog = screen.getByRole("dialog", { name: "Command palette" });
    fireEvent.keyDown(dialog, { key: "ArrowDown" });
    fireEvent.keyDown(dialog, { key: "Enter" });
    expect(run).not.toHaveBeenCalled();
    fireEvent.keyDown(dialog, { key: "ArrowUp" });
    fireEvent.keyDown(dialog, { key: "Enter" });
    expect(run).toHaveBeenCalledTimes(1);
    expect(onClose).toHaveBeenCalled();

    fireEvent.keyDown(dialog, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(3);
  });

  it("hands destructive actions back for confirmation instead of running them", () => {
    const onAction = vi.fn();
    render(
      <Palette
        commands={[]}
        items={[item({ title: "API", actions: [stop, open] })]}
        projects={{}}
        onClose={() => {}}
        onAction={onAction}
      />,
    );
    const option = screen.getByRole("option", { name: /API · Stop/ });
    expect(option).toHaveTextContent("asks first");
    fireEvent.click(option);
    expect(onAction).toHaveBeenCalledWith(expect.objectContaining({ title: "API" }), stop);
  });
});
