import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, renderHook, waitFor } from "@testing-library/react";
import { item, inventory as makeInventory } from "../test/fixtures";
import type { ProjectMeta } from "../types";

const mocks = vi.hoisted(() => ({
  listInventory: vi.fn(),
  onInventory: vi.fn(() => Promise.resolve(() => {})),
}));

vi.mock("../api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../api")>();
  return {
    ...actual,
    listInventory: mocks.listInventory,
    onInventory: mocks.onInventory,
    onSystemMetrics: () => Promise.resolve(() => {}),
    getDiskUsage: () => Promise.resolve({}),
    getSystemMetrics: () => Promise.resolve({}),
  };
});

import { useInventory } from "./useInventory";

const projectField = (path: string) => [{ label: "Project", value: path, kind: "path" }];

describe("project metadata in Home", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.listInventory.mockResolvedValue(
      makeInventory({
        items: [
          item({
            id: "server:1:3000",
            title: "Dashboard",
            subtitle: "web",
            fields: projectField("/work/dashboard"),
          }),
          item({
            id: "server:2:3001",
            title: "API",
            subtitle: "api",
            fields: projectField("/work/api"),
          }),
        ],
      }),
    );
  });

  it("orders pinned projects first regardless of the chosen sort", async () => {
    const projects: Record<string, ProjectMeta> = {
      "/work/api": { pinned: true, label: "", color: "", note: "" },
    };
    const { result } = renderHook(() => useInventory("port", true, projects));
    await waitFor(() => expect(result.current.ungroupedServers).toHaveLength(2));
    expect(result.current.ungroupedServers.map((entry) => entry.id)).toEqual([
      "server:2:3001",
      "server:1:3000",
    ]);
  });

  it("matches a note that is not present in the inventory text", async () => {
    const projects: Record<string, ProjectMeta> = {
      "/work/dashboard": {
        pinned: false,
        label: "Metrics board",
        color: "teal",
        note: "staging replica",
      },
    };
    const { result } = renderHook(() => useInventory("port", true, projects));
    await waitFor(() => expect(result.current.ungroupedServers).toHaveLength(2));
    act(() => result.current.setQuery("staging replica"));
    expect(result.current.ungroupedServers.map((entry) => entry.id)).toEqual(["server:1:3000"]);
    act(() => result.current.setQuery("metrics board"));
    expect(result.current.ungroupedServers.map((entry) => entry.title)).toEqual(["Dashboard"]);
  });
});
