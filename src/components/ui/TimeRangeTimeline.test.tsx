import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { TimeRangeTimeline } from "./TimeRangeTimeline";

const START = 14 * 60 + 15;
const END = 4 * 60 + 15;

describe("TimeRangeTimeline", () => {
  it("exposes both edges as sliders and draws a window that wraps past midnight", () => {
    render(<TimeRangeTimeline startMinute={START} endMinute={END} onChange={() => {}} label="Quiet hours" startLabel="Quiet from" endLabel="Quiet until" />);

    const group = screen.getByRole("group", { name: "Quiet hours" });
    expect(within(group).getByRole("slider", { name: "Quiet from" })).toHaveAttribute("aria-valuenow", String(START));
    expect(within(group).getByRole("slider", { name: "Quiet until" })).toHaveAttribute("aria-valuenow", String(END));
    expect(within(group).getByRole("slider", { name: "Quiet from" })).toHaveAttribute("aria-valuetext", "14:15");
    expect(within(group).getByRole("slider", { name: "Quiet until" })).toHaveAttribute("aria-valuetext", "04:15");

    expect(screen.getByText("14:15 – 04:15")).toBeInTheDocument();
    expect(screen.getByText("until 04:15 next day")).toBeInTheDocument();
    expect(document.querySelector(".ui-time-range__segment--wrap")).toBeInTheDocument();
  });

  it("shows hour ticks from 0 to 24", () => {
    render(<TimeRangeTimeline startMinute={START} endMinute={END} onChange={() => {}} />);
    const ticks = document.querySelectorAll(".ui-time-range__tick");
    expect(Array.from(ticks).map((tick) => tick.textContent)).toEqual([
      "0", "3", "6", "9", "12", "15", "18", "21", "24",
    ]);
  });

  it("draws one solid segment when the window does not cross midnight", () => {
    render(<TimeRangeTimeline startMinute={540} endMinute={1020} onChange={() => {}} />);
    expect(screen.getByText("09:00 – 17:00")).toBeInTheDocument();
    expect(screen.queryByText(/next day/)).not.toBeInTheDocument();
    expect(document.querySelector(".ui-time-range__segment--wrap")).not.toBeInTheDocument();
  });

  it("shows an empty message when both edges are equal", () => {
    render(<TimeRangeTimeline startMinute={600} endMinute={600} onChange={() => {}} emptyLabel="No quiet window" />);
    expect(screen.getByText("No quiet window")).toBeInTheDocument();
    expect(document.querySelector(".ui-time-range__segment")).not.toBeInTheDocument();
  });

  it("hangs the solid label beside the handle when a late start leaves a sliver", () => {
    const { container } = render(
      <TimeRangeTimeline startMinute={22 * 60} endMinute={7 * 60} onChange={() => {}} />,
    );
    const solid = container.querySelector<HTMLElement>(".ui-time-range__segment--solid")!;
    const wrap = container.querySelector<HTMLElement>(".ui-time-range__segment--wrap")!;
    expect(solid).toHaveAttribute("data-label-side", "left");
    expect(solid.querySelector(".ui-time-range__segment-label")).toHaveClass(
      "ui-time-range__segment-label--left",
    );
    expect(screen.getByText("22:00 – 07:00")).toBeInTheDocument();
    expect(wrap).toHaveAttribute("data-label-side", "inside");
  });

  it("places a wrap label in the free space when the after-midnight part is short", () => {
    const { container } = render(
      <TimeRangeTimeline startMinute={23 * 60} endMinute={60} onChange={() => {}} />,
    );
    const wrap = container.querySelector<HTMLElement>(".ui-time-range__segment--wrap")!;
    expect(wrap).toHaveAttribute("data-label-side", "right");
    expect(screen.getByText("until 01:00 next day")).toHaveClass(
      "ui-time-range__segment-label--right",
    );
  });

  it("keeps the label inside a wide same-day span", () => {
    const { container } = render(
      <TimeRangeTimeline startMinute={540} endMinute={1020} onChange={() => {}} />,
    );
    expect(container.querySelector(".ui-time-range__segment--solid")).toHaveAttribute(
      "data-label-side",
      "inside",
    );
  });

  it("starts a whole-window drag from an overflowed label", () => {
    const onChange = vi.fn();
    const { container } = render(
      <TimeRangeTimeline startMinute={22 * 60} endMinute={7 * 60} onChange={onChange} />,
    );
    const track = container.querySelector<HTMLElement>(".ui-time-range__track")!;
    const label = screen.getByText("22:00 – 07:00");
    track.getBoundingClientRect = () => ({
      left: 0, width: 480, top: 0, bottom: 26, right: 480, height: 26, x: 0, y: 0, toJSON: () => ({}),
    });

    fireEvent.pointerDown(label, { clientX: 380, pointerId: 1 });
    expect(container.querySelector(".ui-time-range")).toHaveClass("ui-time-range--moving");
    fireEvent.pointerMove(track, { clientX: 400, pointerId: 1 });
    expect(onChange).toHaveBeenLastCalledWith(22 * 60 + 60, 7 * 60 + 60);
  });

  it("ignores drag and keyboard input inside a disabled fieldset", () => {
    const onChange = vi.fn();
    const { container } = render(
      <fieldset disabled>
        <TimeRangeTimeline startMinute={22 * 60} endMinute={7 * 60} onChange={onChange} />
      </fieldset>,
    );
    const track = container.querySelector<HTMLElement>(".ui-time-range__track")!;
    const handle = container.querySelector<HTMLElement>('[data-handle="start"]')!;
    track.getBoundingClientRect = () => ({
      left: 0, width: 480, top: 0, bottom: 26, right: 480, height: 26, x: 0, y: 0, toJSON: () => ({}),
    });

    // The overflowed label is exactly the element that opts back into
    // pointer-events, so it must not be able to start a drag either.
    fireEvent.pointerDown(screen.getByText("22:00 – 07:00"), { clientX: 380, pointerId: 1 });
    fireEvent.pointerMove(track, { clientX: 400, pointerId: 1 });
    expect(container.querySelector(".ui-time-range")).not.toHaveClass("ui-time-range--moving");
    expect(onChange).not.toHaveBeenCalled();

    fireEvent.keyDown(handle, { key: "ArrowRight" });
    expect(onChange).not.toHaveBeenCalled();
  });

  it("moves the focused edge with arrow keys, Shift for single minutes, and Home/End", () => {
    const onChange = vi.fn();
    render(<TimeRangeTimeline startMinute={START} endMinute={END} onChange={onChange} startLabel="Quiet from" endLabel="Quiet until" />);
    const from = screen.getByRole("slider", { name: "Quiet from" });

    fireEvent.keyDown(from, { key: "ArrowRight" });
    expect(onChange).toHaveBeenLastCalledWith(START + 15, END);
    fireEvent.keyDown(from, { key: "ArrowLeft", shiftKey: true });
    expect(onChange).toHaveBeenLastCalledWith(START - 1, END);
    fireEvent.keyDown(from, { key: "PageUp" });
    expect(onChange).toHaveBeenLastCalledWith(START + 60, END);
    fireEvent.keyDown(from, { key: "Home" });
    expect(onChange).toHaveBeenLastCalledWith(0, END);
    fireEvent.keyDown(from, { key: "End" });
    expect(onChange).toHaveBeenLastCalledWith(1439, END);
  });

  it("drags the nearest edge along the track and snaps it to a quarter hour", () => {
    const onChange = vi.fn();
    render(<TimeRangeTimeline startMinute={START} endMinute={END} onChange={onChange} />);
    const track = document.querySelector<HTMLElement>(".ui-time-range__track")!;
    track.getBoundingClientRect = () => ({
      left: 0, width: 480, top: 0, bottom: 26, right: 480, height: 26, x: 0, y: 0, toJSON: () => ({}),
    });

    fireEvent.pointerDown(track, { clientX: 120, pointerId: 1 });
    expect(onChange).toHaveBeenLastCalledWith(START, 360);
    fireEvent.pointerMove(track, { clientX: 180, pointerId: 1 });
    expect(onChange).toHaveBeenLastCalledWith(START, 540);
    fireEvent.pointerUp(track, { pointerId: 1 });
    fireEvent.pointerMove(track, { clientX: 240, pointerId: 1 });
    expect(onChange).toHaveBeenCalledTimes(2);
  });

  it("grabs a shaded span to slide the whole window without resizing it", () => {
    const onChange = vi.fn();
    const { container } = render(
      <TimeRangeTimeline startMinute={START} endMinute={END} onChange={onChange} />,
    );
    const track = container.querySelector<HTMLElement>(".ui-time-range__track")!;
    const solid = container.querySelector<HTMLElement>(".ui-time-range__segment--solid")!;
    const root = container.querySelector<HTMLElement>(".ui-time-range")!;
    track.getBoundingClientRect = () => ({
      left: 0, width: 480, top: 0, bottom: 26, right: 480, height: 26, x: 0, y: 0, toJSON: () => ({}),
    });

    fireEvent.pointerDown(solid, { clientX: 300, pointerId: 1 });
    expect(onChange).not.toHaveBeenCalled();
    expect(root).toHaveClass("ui-time-range--moving");
    fireEvent.pointerMove(track, { clientX: 360, pointerId: 1 });
    expect(onChange).toHaveBeenLastCalledWith(START + 180, END + 180);
    fireEvent.pointerUp(track, { pointerId: 1 });
    expect(root).not.toHaveClass("ui-time-range--moving");
    fireEvent.pointerMove(track, { clientX: 400, pointerId: 1 });
    expect(onChange).toHaveBeenCalledTimes(1);
  });

  it("slides the window from the hatched after-midnight span too", () => {
    const onChange = vi.fn();
    const { container } = render(
      <TimeRangeTimeline startMinute={START} endMinute={END} onChange={onChange} />,
    );
    const track = container.querySelector<HTMLElement>(".ui-time-range__track")!;
    const wrap = container.querySelector<HTMLElement>(".ui-time-range__segment--wrap")!;
    track.getBoundingClientRect = () => ({
      left: 0, width: 480, top: 0, bottom: 26, right: 480, height: 26, x: 0, y: 0, toJSON: () => ({}),
    });

    fireEvent.pointerDown(wrap, { clientX: 40, pointerId: 1 });
    fireEvent.pointerMove(track, { clientX: 20, pointerId: 1 });
    expect(onChange).toHaveBeenLastCalledWith(START - 60, END - 60);
  });

  it("wraps a dragged span past midnight while keeping its length", () => {
    const onChange = vi.fn();
    const { container } = render(
      <TimeRangeTimeline startMinute={60} endMinute={180} onChange={onChange} />,
    );
    const track = container.querySelector<HTMLElement>(".ui-time-range__track")!;
    const solid = container.querySelector<HTMLElement>(".ui-time-range__segment--solid")!;
    track.getBoundingClientRect = () => ({
      left: 0, width: 480, top: 0, bottom: 26, right: 480, height: 26, x: 0, y: 0, toJSON: () => ({}),
    });

    fireEvent.pointerDown(solid, { clientX: 40, pointerId: 1 });
    fireEvent.pointerMove(track, { clientX: 10, pointerId: 1 });
    expect(onChange).toHaveBeenLastCalledWith(1410, 90);
  });

  it("drags the edge under the pointer even when the other one is closer on the clock", () => {
    const onChange = vi.fn();
    render(<TimeRangeTimeline startMinute={START} endMinute={END} onChange={onChange} startLabel="Quiet from" />);
    const track = document.querySelector<HTMLElement>(".ui-time-range__track")!;
    track.getBoundingClientRect = () => ({
      left: 0, width: 480, top: 0, bottom: 26, right: 480, height: 26, x: 0, y: 0, toJSON: () => ({}),
    });

    fireEvent.pointerDown(screen.getByRole("slider", { name: "Quiet from" }), { clientX: 480, pointerId: 1 });
    fireEvent.pointerMove(track, { clientX: 320, pointerId: 1 });
    expect(onChange).toHaveBeenLastCalledWith(960, END);
  });
});
