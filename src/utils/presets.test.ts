import { describe, expect, it } from "vitest";
import { derivePreset, presetOptions } from "./presets";

type Choice = "gentle" | "balanced" | "custom";
type Values = { a: number; b: number; other?: boolean };
const presets: Record<Exclude<Choice, "custom">, Values> = {
  gentle: { a: 1, b: 2 },
  balanced: { a: 2, b: 3 },
};

describe("derivePreset", () => {
  it("matches a named preset by every owned value", () => {
    expect(derivePreset<Choice, Values>({ a: 2, b: 3, other: true }, presets, "custom")).toBe(
      "balanced",
    );
  });

  it("reads hand-tuned values as custom without persisting a marker", () => {
    expect(derivePreset<Choice, Values>({ a: 2, b: 4 }, presets, "custom")).toBe("custom");
  });
});

describe("presetOptions", () => {
  it("adds the current value when it is outside the named choices", () => {
    expect(presetOptions([1, 2, 4], 3, String)).toEqual([
      { value: "1", label: "1" },
      { value: "2", label: "2" },
      { value: "3", label: "3" },
      { value: "4", label: "4" },
    ]);
  });

  it("keeps the declared order for a named value", () => {
    expect(presetOptions([4, 2, 1], 2, String).map((option) => option.value)).toEqual([
      "4",
      "2",
      "1",
    ]);
  });
});
