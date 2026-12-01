import { describe, expect, it } from "vitest";
import {
  clamp,
  errorMessage,
  formatAutoReportToast,
  formatBytes,
  formatMinute,
  memorySeverity,
  percent,
  severityLabel,
  storageSeverity,
} from "./format";
import { report, systemMetrics as metrics } from "./test/fixtures";

describe("formatBytes", () => {
  it("formats zero and unit boundaries", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(512)).toBe("512.0 B");
    expect(formatBytes(1024)).toBe("1.0 KB");
    expect(formatBytes(1024 ** 3)).toBe("1.0 GB");
    expect(formatBytes(1024 ** 4)).toBe("1.0 TB");
  });
});

describe("percent", () => {
  it("clamps to 0–100 and handles a zero total", () => {
    expect(percent(25, 100)).toBe(25);
    expect(percent(150, 100)).toBe(100);
    expect(percent(-5, 100)).toBe(0);
    expect(percent(1, 0)).toBe(0);
  });
});

describe("pressure helpers", () => {
  it("rates memory by used percentage", () => {
    expect(memorySeverity(metrics({ memory_used_bytes: 50 }))).toBe("ok");
    expect(memorySeverity(metrics({ memory_used_bytes: 90 }))).toBe("warning");
    expect(memorySeverity(metrics({ memory_used_bytes: 99 }))).toBe("critical");
  });

  it("rates storage by free percentage", () => {
    expect(storageSeverity(metrics({ disk_free_bytes: 50 }))).toBe("ok");
    expect(storageSeverity(metrics({ disk_free_bytes: 10 }))).toBe("warning");
    expect(storageSeverity(metrics({ disk_free_bytes: 4 }))).toBe("critical");
  });

  it("exposes human-readable labels", () => {
    expect(severityLabel.ok).toBe("Normal");
    expect(severityLabel.warning).toBe("Running low");
    expect(severityLabel.critical).toBe("Critically low");
  });
});

describe("shared formatting helpers", () => {
  it("clamps and pads minutes", () => {
    expect(clamp(12, 0, 10)).toBe(10);
    expect(formatMinute(9 * 60 + 5)).toBe("09:05");
    expect(formatMinute(1500)).toBe("23:59");
  });

  it("normalises errors and auto-run reports", () => {
    expect(errorMessage(new Error("boom"))).toBe("boom");
    expect(errorMessage("plain")).toBe("plain");
    expect(formatAutoReportToast(report)).toBe("Freed 1.9 GB across 2 targets");
    expect(formatAutoReportToast({ ...report, dry_run: true })).toBe(
      "Simulated 2 targets · about 1.9 GB",
    );
  });
});
