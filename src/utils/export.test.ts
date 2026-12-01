import { describe, expect, it } from "vitest";
import { buildExportData, serialize, toCsv, toMarkdown } from "./export";
import { inventory, report, settings } from "../test/fixtures";
import { EMPTY_PROJECT_SCAN } from "./export";

const data = () =>
  buildExportData({
    inventory: inventory(),
    cleanup_plan: {
      available: true,
      message: null,
      categories: [],
      options: { until: null, all_images: false, keep_storage: null },
      total_reclaimable_bytes: 0,
      total_including_volumes_bytes: 0,
      targets: [],
    },
    project_scan: EMPTY_PROJECT_SCAN,
    auto_cleanup_history: [report],
    settings,
  });

describe("export builders", () => {
  it("builds a versioned JSON payload with all cached sections", () => {
    const payload = JSON.parse(serialize(data(), "json"));
    expect(Object.keys(payload).sort()).toEqual([
      "auto_cleanup_history",
      "cleanup_plan",
      "generated_at",
      "inventory",
      "project_scan",
      "settings",
    ]);
    expect(payload.settings.version).toBe(1);
  });

  it("writes CSV rows for inventory, targets and audit runs", () => {
    const csv = toCsv(data());
    expect(csv.split("\n")[0]).toBe("kind,id,title,project,status,bytes");
    expect(csv).toContain("auto-cleanup");
  });

  it("writes Markdown sections without inventing data", () => {
    const markdown = toMarkdown(data());
    expect(markdown).toContain("# Devvisor export");
    expect(markdown).toContain("## Inventory");
    expect(markdown).toContain("## Cleanup plan");
    expect(markdown).toContain("## Audit history");
  });
});
