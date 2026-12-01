import "@testing-library/jest-dom/vitest";
import { afterEach } from "vitest";
import { cleanup } from "@testing-library/react";

// Vitest globals are off, so Testing Library cannot register its own hook.
afterEach(() => cleanup());

// jsdom has no PointerEvent; MouseEvent carries the same coordinates and lets
// pointer-driven controls be exercised in tests.
if (typeof window.PointerEvent === "undefined") {
  window.PointerEvent = window.MouseEvent as unknown as typeof PointerEvent;
}
