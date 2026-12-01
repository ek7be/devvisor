import {
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type FocusEventHandler,
  type MouseEventHandler,
  type ReactNode,
  type RefObject,
} from "react";
import { createPortal } from "react-dom";

/** Long enough that moving the pointer across a settings page does not
 *  trigger a trail of tooltips. Keyboard focus still reveals immediately. */
export const HOVER_DELAY_MS = 1500;
const VIEWPORT_MARGIN = 8;
const ANCHOR_GAP = 8;

/** Bind a longer explanation to an existing element: hover or keyboard focus
 *  on that element reveals a themed panel. Nothing new is rendered inline, so
 *  the settings rows keep their compact look. */
export function useHint<T extends HTMLElement = HTMLElement>({
  title,
  text,
}: {
  title: string;
  text?: string;
}): {
  /** Attach to the text being hovered; also anchors the panel. */
  ref: RefObject<T>;
  /** Hover bindings for the text only — not the whole row or its control. */
  hoverEvents: {
    onMouseEnter: MouseEventHandler<HTMLElement>;
    onMouseLeave: MouseEventHandler<HTMLElement>;
    "aria-describedby"?: string;
  };
  /** Focus bindings for the surrounding row, so keyboard users still get it. */
  focusEvents: {
    onFocus: FocusEventHandler<HTMLElement>;
    onBlur: FocusEventHandler<HTMLElement>;
  };
  tooltip: ReactNode;
} {
  const anchorRef = useRef<T>(null);
  const tooltipRef = useRef<HTMLDivElement>(null);
  const [visible, setVisible] = useState(false);
  const [position, setPosition] = useState<{ top: number; left: number } | null>(null);
  const tooltipId = useId();
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const hovered = useRef(false);
  const focused = useRef(false);

  const clearTimer = () => {
    if (timer.current !== null) {
      clearTimeout(timer.current);
      timer.current = null;
    }
  };

  const sync = () => setVisible(hovered.current || focused.current);

  const dismiss = () => {
    clearTimer();
    hovered.current = false;
    focused.current = false;
    setPosition(null);
    setVisible(false);
  };

  useEffect(() => {
    if (!text) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && visible) dismiss();
    };
    window.addEventListener("keydown", onKeyDown);
    // Scroll events do not bubble, so listen in the capture phase to catch
    // the popover's own scroll container as well as the window.
    window.addEventListener("scroll", dismiss, true);
    window.addEventListener("resize", dismiss);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("scroll", dismiss, true);
      window.removeEventListener("resize", dismiss);
      clearTimer();
    };
  }, [visible]);

  useLayoutEffect(() => {
    if (!visible) return;
    const anchor = anchorRef.current;
    const panel = tooltipRef.current;
    if (!anchor || !panel) return;
    const rect = anchor.getBoundingClientRect();
    const width = panel.offsetWidth;
    const height = panel.offsetHeight;
    let top = rect.top - height - ANCHOR_GAP;
    if (top < VIEWPORT_MARGIN) top = rect.bottom + ANCHOR_GAP;
    if (top + height > window.innerHeight - VIEWPORT_MARGIN) {
      top = Math.max(VIEWPORT_MARGIN, window.innerHeight - VIEWPORT_MARGIN - height);
    }
    const left = Math.max(
      VIEWPORT_MARGIN,
      Math.min(rect.left + rect.width / 2 - width / 2, window.innerWidth - width - VIEWPORT_MARGIN),
    );
    setPosition({ top, left });
  }, [visible]);

  const active = Boolean(text);
  const onMouseEnter: MouseEventHandler<HTMLElement> = () => {
    if (!active) return;
    hovered.current = true;
    clearTimer();
    timer.current = setTimeout(sync, HOVER_DELAY_MS);
  };
  const onMouseLeave: MouseEventHandler<HTMLElement> = () => {
    if (!active) return;
    hovered.current = false;
    clearTimer();
    sync();
  };
  const onFocus: FocusEventHandler<HTMLElement> = () => {
    if (!active) return;
    focused.current = true;
    clearTimer();
    sync();
  };
  const onBlur: FocusEventHandler<HTMLElement> = () => {
    if (!active) return;
    focused.current = false;
    sync();
  };

  return {
    ref: anchorRef,
    hoverEvents: {
      onMouseEnter,
      onMouseLeave,
      "aria-describedby": visible && active ? tooltipId : undefined,
    },
    focusEvents: { onFocus, onBlur },
    tooltip:
      visible && active
        ? createPortal(
            <div
              ref={tooltipRef}
              id={tooltipId}
              role="tooltip"
              className={`ui-tooltip${position ? "" : " ui-tooltip--measuring"}`}
              style={position ? { top: position.top, left: position.left } : undefined}
            >
              <strong>{title}</strong>
              <span className="ui-tooltip__text">{text}</span>
            </div>,
            document.body,
          )
        : null,
  };
}
