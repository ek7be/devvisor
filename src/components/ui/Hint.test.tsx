import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useHint } from "./Hint";
import { advanceHint } from "../../test/timers";

const SHORT = "A full scan re-enumerates servers and containers.";

function HoverZone({ text }: { text?: string }) {
  const tip = useHint<HTMLDivElement>({ title: "Refresh interval", text });
  return (
    <div data-testid="row">
      <span data-testid="zone" ref={tip.ref} {...tip.hoverEvents} {...tip.focusEvents}>
        Refresh interval
        {tip.tooltip}
      </span>
      <span data-testid="description">Short description</span>
      <button type="button" data-testid="control" {...tip.focusEvents}>
        Control
      </button>
    </div>
  );
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe("useHint", () => {
  it("shows a tooltip after a hover delay and describes the hovered element", () => {
    render(<HoverZone text={SHORT} />);
    const zone = screen.getByTestId("zone");
    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();

    fireEvent.mouseEnter(zone);
    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();
    advanceHint();

    const tooltip = screen.getByRole("tooltip");
    expect(tooltip).toHaveTextContent("Refresh interval");
    expect(tooltip).toHaveTextContent(SHORT);
    expect(zone).toHaveAttribute("aria-describedby", tooltip.id);
  });

  it("cancels a pending tooltip when the pointer leaves", () => {
    render(<HoverZone text={SHORT} />);
    const zone = screen.getByTestId("zone");

    fireEvent.mouseEnter(zone);
    fireEvent.mouseLeave(zone);
    advanceHint();

    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();
    expect(zone).not.toHaveAttribute("aria-describedby");
  });

  it("shows on keyboard focus and dismisses on Escape", () => {
    render(<HoverZone text={SHORT} />);
    const zone = screen.getByTestId("zone");

    fireEvent.focus(zone);
    expect(screen.getByRole("tooltip")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();
    expect(zone).not.toHaveAttribute("aria-describedby");
  });

  it("closes when the popover scrolls", () => {
    render(<HoverZone text={SHORT} />);
    fireEvent.focus(screen.getByTestId("zone"));
    expect(screen.getByRole("tooltip")).toBeInTheDocument();

    fireEvent.scroll(window);
    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();
  });

  it("does not open when the surrounding row is hovered", () => {
    render(<HoverZone text={SHORT} />);
    fireEvent.mouseEnter(screen.getByTestId("row"));
    advanceHint();
    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();
  });

  it("does not open when only the description is hovered", () => {
    render(<HoverZone text={SHORT} />);
    fireEvent.mouseEnter(screen.getByTestId("description"));
    advanceHint();
    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();
  });

  it("opens on control focus but not when the control alone is hovered", () => {
    render(<HoverZone text={SHORT} />);
    const control = screen.getByTestId("control");

    fireEvent.mouseEnter(control);
    advanceHint();
    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();

    fireEvent.focus(control);
    expect(screen.getByRole("tooltip")).toBeInTheDocument();
  });

  it("does nothing when no explanation is supplied", () => {
    render(<HoverZone />);
    const zone = screen.getByTestId("zone");
    fireEvent.mouseEnter(zone);
    advanceHint();
    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();
  });
});
