import { Fragment, useEffect, useLayoutEffect, useRef, useState, type MouseEvent as ReactMouseEvent } from "react";
import type { ActionSpec } from "../types";
import { clamp } from "../format";
import { partitionActions } from "../utils/actions";
import { ActionGlyph, glyphFor } from "./ActionGlyph";

/** UI-only entries are deliberately separate from backend `ActionSpec`s: they
 *  never reach the executor and are never included in the audit trail. */
export interface ContextExtra {
  id: string;
  label: string;
  onSelect: () => void;
}

interface Props {
  title: string;
  actions: ActionSpec[];
  x: number;
  y: number;
  onAction: (action: ActionSpec) => void;
  onClose: () => void;
  extra?: ContextExtra[];
}

const EDGE = 8;

/**
 * Cursor-positioned quick actions. Driven entirely by ActionSpec data — used
 * for both a single row and a whole stack, so new actions need no UI changes.
 */
export function ContextMenu({ title, actions, x, y, onAction, onClose, extra = [] }: Props) {
  const menuRef = useRef<HTMLDivElement>(null);
  const [position, setPosition] = useState({ left: x, top: y });
  // Roving tabindex: exactly one item is in the tab order, and arrow keys move
  // both focus and that tab stop so a screen reader follows the navigation.
  const [active, setActive] = useState(0);
  const activeRef = useRef(0);
  activeRef.current = active;

  // Keep the whole menu inside the (small) popover: flip to the other side of
  // the cursor when needed, then clamp as a last resort.
  useLayoutEffect(() => {
    const menu = menuRef.current;
    if (!menu) return;
    const { width, height } = menu.getBoundingClientRect();
    const maxLeft = Math.max(EDGE, window.innerWidth - width - EDGE);
    const maxTop = Math.max(EDGE, window.innerHeight - height - EDGE);
    const left = x + width + EDGE > window.innerWidth ? x - width - EDGE : x;
    const top = y + height + EDGE > window.innerHeight ? y - height - EDGE : y;
    setPosition({
      left: clamp(left, EDGE, maxLeft),
      top: clamp(top, EDGE, maxTop),
    });
  }, [x, y]);

  // Initial focus and arrow-key navigation: a right-click menu must be fully
  // usable without a pointer.
  useEffect(() => {
    const items = () =>
      [...(menuRef.current?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [])];
    items()[0]?.focus();
    const onKeys = (event: KeyboardEvent) => {
      const list = items();
      if (list.length === 0) return;
      const current = list.indexOf(document.activeElement as HTMLElement);
      const move = (next: number) => {
        const index = (next + list.length) % list.length;
        setActive(index);
        list[index]?.focus();
      };
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        move((current < 0 ? activeRef.current : current) + (event.key === "ArrowDown" ? 1 : -1));
      } else if (event.key === "Home" || event.key === "End") {
        event.preventDefault();
        move(event.key === "Home" ? 0 : list.length - 1);
      }
    };
    window.addEventListener("keydown", onKeys);
    return () => window.removeEventListener("keydown", onKeys);
  }, []);

  // No full-screen backdrop: right-clicking another row/header must reach that
  // element so it can open its own menu. Capture-phase dismissal also runs
  // before the new right-click is handled, leaving the newest menu as the winner.
  useEffect(() => {
    const onPointerDown = (event: PointerEvent) => {
      if (!menuRef.current?.contains(event.target as Node)) onClose();
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    const onScroll = (event: Event) => {
      if (!menuRef.current?.contains(event.target as Node)) onClose();
    };
    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("scroll", onScroll, true);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("scroll", onScroll, true);
    };
  }, [onClose]);

  const select = (action: ActionSpec) => {
    onClose();
    onAction(action);
  };

  const { primary, others, firstDestructive } = partitionActions(actions);

  return (
    <div
      className="ui-menu"
      ref={menuRef}
      role="menu"
      aria-label={`Actions for ${title}`}
      style={{ left: position.left, top: position.top }}
      onContextMenu={(event: ReactMouseEvent<HTMLDivElement>) => event.preventDefault()}
    >
      <div className="ui-menu-title">{title}</div>
      {primary && (
        <button
          className="ui-menu-item"
          role="menuitem"
          tabIndex={active === 0 ? 0 : -1}
          onFocus={() => setActive(0)}
          onClick={() => select(primary)}
        >
          <ActionGlyph name={glyphFor(primary)} />
          <span>{primary.label}</span>
        </button>
      )}
      {others.map((action, index) => (
        <Fragment key={action.id}>
          {index === firstDestructive && firstDestructive > 0 && (
            <div className="ui-menu-divider" role="separator" />
          )}
          <button
            className={`ui-menu-item ${action.destructive ? "danger" : ""}`}
            role="menuitem"
            tabIndex={active === index + (primary ? 1 : 0) ? 0 : -1}
            onFocus={() => setActive(index + (primary ? 1 : 0))}
            onClick={() => select(action)}
          >
            <ActionGlyph name={glyphFor(action)} />
            <span>{action.label}</span>
          </button>
        </Fragment>
      ))}
      {extra.length > 0 && (
        <>
          <div className="ui-menu-divider" role="separator" />
          {extra.map((entry, index) => {
            const position = index + (primary ? 1 : 0) + others.length;
            return (
              <button
                key={entry.id}
                className="ui-menu-item ui-menu-item--ui"
                role="menuitem"
                tabIndex={active === position ? 0 : -1}
                onFocus={() => setActive(position)}
                onClick={() => {
                  onClose();
                  entry.onSelect();
                }}
              >
                <span className="ui-menu-ui-glyph" aria-hidden="true">✎</span>
                <span>{entry.label}</span>
              </button>
            );
          })}
        </>
      )}
    </div>
  );
}
