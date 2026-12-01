import { describe, expect, it } from "vitest";
import { refreshScopesForView } from "./cleanupRefresh";

describe("cleanup refresh scopes", () => {
  it("loads both the dev-environment and container plans on the Cleanup page", () => {
    // Regression guard: the view used to fire `full` and `docker` back-to-back
    // but a single global generation counter cancelled the `full` plan, so
    // dev-environment targets never loaded when the page opened.
    expect(refreshScopesForView("cleanup")).toEqual(["full", "docker"]);
  });

  it("only refreshes the cheap engine plan elsewhere", () => {
    expect(refreshScopesForView("inventory")).toEqual(["docker"]);
    expect(refreshScopesForView("settings")).toEqual(["docker"]);
  });

  it("never schedules an engine refresh while monitoring is off", () => {
    expect(refreshScopesForView("cleanup", false)).toEqual(["full"]);
    expect(refreshScopesForView("inventory", false)).toEqual([]);
    expect(refreshScopesForView("settings", false)).toEqual([]);
  });
});
