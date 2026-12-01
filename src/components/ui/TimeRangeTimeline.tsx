import { useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { clamp, formatMinute } from "../../format";

const DAY_MINUTES = 24 * 60;
const clampMinute = (minute: number) => clamp(minute, 0, DAY_MINUTES - 1);
const HOUR_TICKS = [0, 3, 6, 9, 12, 15, 18, 21, 24];
const DRAG_SNAP = 15;
const KEY_STEP = 15;

type Handle = "start" | "end";
type DragMode = Handle | "move";

/** Keep a minute inside the day by wrapping past midnight in either direction. */
function wrapMinute(minute: number): number {
  return ((Math.round(minute) % DAY_MINUTES) + DAY_MINUTES) % DAY_MINUTES;
}

function circularDistance(a: number, b: number): number {
  const gap = Math.abs(a - b);
  return Math.min(gap, DAY_MINUTES - gap);
}

/** The popover is 440px with 12px of padding; this is roughly the usable track. */
const TRACK_WIDTH_PX = 414;
type LabelSide = "inside" | "right" | "left";

/** Put a label inside its span when it fits, otherwise in the free space on the
 *  side with room to spare. A late start leaves only a sliver of solid span, so
 *  its label hangs to the left of the handle instead of being clipped. */
function labelSide(text: string, leftPercent: number, rightPercent: number): LabelSide {
  const needed = ((text.length * 5 + 12) / TRACK_WIDTH_PX) * 100;
  if (rightPercent - leftPercent >= needed + 2) return "inside";
  if (rightPercent + needed + 2 <= 100) return "right";
  return "left";
}

function labelClass(side: LabelSide): string {
  return side === "inside"
    ? "ui-time-range__segment-label"
    : `ui-time-range__segment-label ui-time-range__segment-label--${side}`;
}

/** A 24-hour timeline for a minute-of-day window that may cross midnight.
 *  The main window is solid; the part after midnight is hatched so the wrap is
 *  obvious at a glance. Drag an edge to resize, or grab either shaded span to
 *  slide the whole window; both edges are keyboard-operable too. */
export function TimeRangeTimeline({
  startMinute,
  endMinute,
  onChange,
  label = "Time range",
  startLabel = "Range start",
  endLabel = "Range end",
  emptyLabel = "No window — drag a handle to set one",
}: {
  startMinute: number;
  endMinute: number;
  /** Called with both edges; the window may wrap past midnight. */
  onChange: (startMinute: number, endMinute: number) => void;
  label?: string;
  startLabel?: string;
  endLabel?: string;
  emptyLabel?: string;
}) {
  const trackRef = useRef<HTMLDivElement>(null);
  const [dragging, setDragging] = useState<DragMode | null>(null);
  const dragOrigin = useRef<{ minute: number; start: number; end: number } | null>(null);

  const start = clampMinute(startMinute);
  const end = clampMinute(endMinute);
  const wraps = start > end;
  const empty = start === end;
  const percent = (minute: number) => (minute / DAY_MINUTES) * 100;

  const solidText = `${formatMinute(start)} – ${formatMinute(end)}`;
  const solidLeft = percent(start);
  const solidRight = percent(wraps ? DAY_MINUTES : end);
  const solidSide = labelSide(solidText, solidLeft, solidRight);
  const wrapText = `until ${formatMinute(end)} next day`;
  const wrapSide = labelSide(wrapText, 0, percent(end));

  const commit = (handle: Handle, minute: number, snap: boolean) => {
    const next = clampMinute(snap ? Math.round(minute / DRAG_SNAP) * DRAG_SNAP : minute);
    if (handle === "start") {
      if (next !== start) onChange(next, end);
    } else if (next !== end) {
      onChange(start, next);
    }
  };

  const minuteAt = (clientX: number): number => {
    const rect = trackRef.current?.getBoundingClientRect();
    if (!rect || rect.width === 0) return 0;
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    return ratio * DAY_MINUTES;
  };

  const nearest = (minute: number): Handle =>
    circularDistance(minute, start) <= circularDistance(minute, end) ? "start" : "end";

  /** A disabled policy fieldset cannot stop handlers on plain divs, so check
   *  the ancestor explicitly before accepting any interaction. */
  const isDisabled = (element: HTMLElement): boolean =>
    Boolean(element.closest("fieldset")?.disabled);

  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    if (isDisabled(event.currentTarget)) return;
    const target = event.target as HTMLElement;
    const fromHandle = target.closest<HTMLElement>("[data-handle]")?.dataset.handle as
      | Handle
      | undefined;
    const fromSpan = Boolean(target.closest<HTMLElement>("[data-span]"));
    const minute = minuteAt(event.clientX);
    const mode: DragMode = fromSpan && !fromHandle ? "move" : fromHandle ?? nearest(minute);
    setDragging(mode);
    dragOrigin.current = mode === "move" ? { minute, start, end } : null;
    try {
      event.currentTarget.setPointerCapture(event.pointerId);
    } catch {
      // A WebView without pointer capture still receives bubbled move events.
    }
    if (mode !== "move" && !fromHandle) commit(mode, minute, true);
  };

  const onPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    if (!dragging || isDisabled(event.currentTarget)) return;
    if (dragging === "move") {
      const origin = dragOrigin.current;
      if (origin) {
        const delta = Math.round((minuteAt(event.clientX) - origin.minute) / DRAG_SNAP) * DRAG_SNAP;
        onChange(wrapMinute(origin.start + delta), wrapMinute(origin.end + delta));
      }
      return;
    }
    commit(dragging, minuteAt(event.clientX), true);
  };

  const onPointerEnd = (event: PointerEvent<HTMLDivElement>) => {
    setDragging(null);
    dragOrigin.current = null;
    try {
      if (event.currentTarget.hasPointerCapture?.(event.pointerId)) {
        event.currentTarget.releasePointerCapture(event.pointerId);
      }
    } catch {
      // Nothing to release when capture is unsupported.
    }
  };

  const onKeyDown = (event: KeyboardEvent<HTMLButtonElement>, handle: Handle) => {
    if (isDisabled(event.currentTarget)) return;
    const current = handle === "start" ? start : end;
    const step = event.shiftKey ? 1 : KEY_STEP;
    let next: number;
    switch (event.key) {
      case "ArrowLeft":
      case "ArrowDown":
        next = current - step;
        break;
      case "ArrowRight":
      case "ArrowUp":
        next = current + step;
        break;
      case "PageDown":
        next = current - 60;
        break;
      case "PageUp":
        next = current + 60;
        break;
      case "Home":
        next = 0;
        break;
      case "End":
        next = DAY_MINUTES - 1;
        break;
      default:
        return;
    }
    event.preventDefault();
    commit(handle, next, false);
  };

  const handleProps = (handle: Handle) => {
    const value = handle === "start" ? start : end;
    const name = handle === "start" ? startLabel : endLabel;
    return {
      type: "button" as const,
      role: "slider" as const,
      "data-handle": handle,
      "aria-label": name,
      "aria-valuemin": 0,
      "aria-valuemax": DAY_MINUTES - 1,
      "aria-valuenow": value,
      "aria-valuetext": formatMinute(value),
      "aria-orientation": "horizontal" as const,
      title: `${name}: ${formatMinute(value)}`,
      style: { left: `${percent(value)}%` },
      onKeyDown: (event: KeyboardEvent<HTMLButtonElement>) => onKeyDown(event, handle),
    };
  };

  return (
    <div
      className={`ui-time-range${dragging === "move" ? " ui-time-range--moving" : ""}`}
      role="group"
      aria-label={label}
    >
      <div className="ui-time-range__ticks" aria-hidden="true">
        {HOUR_TICKS.map((hour) => (
          <span
            key={hour}
            className="ui-time-range__tick"
            data-edge={hour === 0 ? "start" : hour === 24 ? "end" : undefined}
            style={{ left: `${percent(hour * 60)}%` }}
          >
            {hour}
          </span>
        ))}
      </div>
      <div
        ref={trackRef}
        className="ui-time-range__track"
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerEnd}
        onPointerCancel={onPointerEnd}
      >
        {empty ? (
          <span className="ui-time-range__empty">{emptyLabel}</span>
        ) : (
          <>
            <div
              data-span="true"
              data-label-side={solidSide}
              className="ui-time-range__segment ui-time-range__segment--solid"
              style={{ left: `${solidLeft}%`, width: `${solidRight - solidLeft}%` }}
            >
              <span data-span="true" className={labelClass(solidSide)}>
                {solidText}
              </span>
            </div>
            {wraps && end > 0 && (
              <div
                data-span="true"
                data-label-side={wrapSide}
                className="ui-time-range__segment ui-time-range__segment--wrap"
                style={{ left: 0, width: `${percent(end)}%` }}
              >
                <span data-span="true" className={labelClass(wrapSide)}>
                  {wrapText}
                </span>
              </div>
            )}
          </>
        )}
        <button {...handleProps("start")} className="ui-time-range__handle" />
        <button {...handleProps("end")} className="ui-time-range__handle" />
      </div>
    </div>
  );
}
