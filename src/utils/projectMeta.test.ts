import { describe, expect, it } from "vitest";
import { clampProjectMap, normalizeProjectKey, sanitizeProjectMeta } from "./projectMeta";
import type { ProjectMeta } from "../types";

describe("project metadata sanitisation", () => {
  it("normalises separators to match backend keys", () => {
    expect(normalizeProjectKey("C:\\Users\\me\\dev\\app\\")).toBe("C:/Users/me/dev/app");
    expect(normalizeProjectKey("  /work/app/  ")).toBe("/work/app");
    expect(normalizeProjectKey("   ")).toBeNull();
  });

  it("clamps text and drops non-palette colours", () => {
    const meta: ProjectMeta = {
      pinned: true,
      label: "x".repeat(120),
      color: "url(javascript:alert(1))",
      note: "n".repeat(2500),
    };
    const clean = sanitizeProjectMeta(meta);
    expect(clean.label).toHaveLength(80);
    expect(clean.note).toHaveLength(2000);
    expect(clean.color).toBe("");
    expect(clean.pinned).toBe(true);
  });

  it("bounds the map and forgets empty entries", () => {
    const map: Record<string, ProjectMeta> = {
      "/work/keep": { pinned: false, label: "Keep", color: "teal", note: "" },
      "   ": { pinned: true, label: "", color: "", note: "" },
    };
    for (let i = 0; i < 205; i += 1) {
      map[`/work/${i}`] = { pinned: true, label: "", color: "", note: "" };
    }
    const clamped = clampProjectMap(map);
    expect(Object.keys(clamped)).toHaveLength(200);
    expect(clamped["/work/keep"]?.color).toBe("teal");
    expect(clamped["   "]).toBeUndefined();
  });
});
