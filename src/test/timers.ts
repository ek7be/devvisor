import { act } from "@testing-library/react";
import { vi } from "vitest";
import { HOVER_DELAY_MS } from "../components/ui/Hint";

/** Time-based UI uses two delays; advance them in one place so tests cannot
 *  drift from the component's constants. */
export function advanceAutosave() {
  act(() => vi.advanceTimersByTime(600));
}

export function advanceHint() {
  act(() => vi.advanceTimersByTime(HOVER_DELAY_MS + 50));
}
