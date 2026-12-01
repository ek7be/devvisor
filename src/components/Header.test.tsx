import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { Header } from "./Header";

const api = vi.hoisted(() => ({
  openDetachedWindow: vi.fn(),
  collapseDetachedWindow: vi.fn(),
}));

vi.mock("../api", () => api);

// `restoreMocks` in the vitest config wipes hoisted-time implementations
// between tests, so each test starts from a valid ActionResult.
beforeEach(() => {
  api.openDetachedWindow.mockResolvedValue({ ok: true, message: "", data: null });
  api.collapseDetachedWindow.mockResolvedValue({ ok: true, message: "", data: null });
});

const counts = { servers: 2, containers: 3, attention: false };

describe("Header", () => {
  it("shows both counts while monitoring is on", () => {
    render(<Header view="inventory" onView={vi.fn()} counts={counts} />);
    expect(screen.getByRole("img", { name: /2 servers · 3 containers/ })).toBeInTheDocument();
  });

  it("drops the container count when monitoring is off", () => {
    render(
      <Header view="inventory" onView={vi.fn()} counts={counts} showContainers={false} />,
    );
    const readout = screen.getByRole("img", { name: "2 servers" });
    expect(readout).toHaveTextContent("2");
    expect(readout).not.toHaveTextContent("3");
  });

  it("popover surface offers detach and has no close button", () => {
    render(<Header view="inventory" onView={vi.fn()} counts={counts} />);
    expect(screen.getByRole("button", { name: "Open wide window" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Close window" })).not.toBeInTheDocument();
  });

  it("detached surface offers 'Back to menu bar' instead of closing", () => {
    render(<Header view="inventory" onView={vi.fn()} counts={counts} surface="detached" />);
    expect(screen.getByRole("button", { name: "Back to menu bar" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Close window" })).not.toBeInTheDocument();
  });

  it("collapsing the detached surface calls collapseDetachedWindow", () => {
    render(<Header view="inventory" onView={vi.fn()} counts={counts} surface="detached" />);
    fireEvent.click(screen.getByRole("button", { name: "Back to menu bar" }));
    expect(api.collapseDetachedWindow).toHaveBeenCalledTimes(1);
  });

  it("detaching calls openDetachedWindow", () => {
    render(<Header view="inventory" onView={vi.fn()} counts={counts} />);
    fireEvent.click(screen.getByRole("button", { name: "Open wide window" }));
    expect(api.openDetachedWindow).toHaveBeenCalledTimes(1);
  });
});
