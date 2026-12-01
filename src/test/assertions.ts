import { screen } from "@testing-library/react";
import { expect } from "vitest";

/** Settings save automatically and the footer is read-only. */
export function expectNoSaveActions(pattern: RegExp = /Save|Reset/) {
  expect(screen.queryByRole("button", { name: pattern })).not.toBeInTheDocument();
}
