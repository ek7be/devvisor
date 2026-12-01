import { describe, expect, it } from "vitest";
import { applyPresetPolicy, applyTheme, resolveTheme } from "./theme";
import type { UiEnvironment } from "./types";

describe("resolveTheme", () => {
  const linux: UiEnvironment = { os: "linux", theme: "system" };

  it("follows the OS preset when the choice is auto", () => {
    expect(resolveTheme({ preset: "auto", mode: "system" }, linux, "dark")).toEqual({
      preset: "linux",
      mode: "dark",
    });
  });

  it("honours an explicit preset and forced mode on any OS", () => {
    expect(resolveTheme({ preset: "windows", mode: "light" }, linux, "dark")).toEqual({
      preset: "windows",
      mode: "light",
    });
  });

  it("follows the native hint when matchMedia is unavailable", () => {
    expect(resolveTheme({ preset: "auto", mode: "system" }, { os: "macos", theme: "dark" })).toEqual({
      preset: "macos",
      mode: "dark",
    });
  });

  it("falls back to the macOS preset outside the webview", () => {
    expect(resolveTheme(null, null, "light")).toEqual({ preset: "macos", mode: "light" });
  });
});

describe("applyTheme", () => {
  it("writes preset and mode to the root element", () => {
    applyTheme({ preset: "linux", mode: "dark" });
    expect(document.documentElement.dataset.theme).toBe("linux-dark");
    document.documentElement.removeAttribute("data-theme");
  });
});

describe("applyPresetPolicy", () => {
  const windowsDark = { preset: "windows" as const, mode: "dark" as const };

  it("keeps an explicit preset when overrides are allowed", () => {
    expect(applyPresetPolicy(windowsDark, true)).toEqual(windowsDark);
  });

  it("falls back to auto when overrides are disabled", () => {
    expect(applyPresetPolicy(windowsDark, false)).toEqual({ preset: "auto", mode: "dark" });
  });

  it("leaves brightness alone and tolerates no settings", () => {
    expect(applyPresetPolicy({ preset: "linux", mode: "light" }, false)).toEqual({
      preset: "auto",
      mode: "light",
    });
    expect(applyPresetPolicy(null, false)).toBeNull();
  });
});
