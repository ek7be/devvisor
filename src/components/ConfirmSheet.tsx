import { useEffect, useRef } from "react";
import type { ConfirmProps } from "../types";
import { ConfirmContent } from "./ConfirmContent";

const FOCUSABLE = "button:not([disabled]), input:not([disabled]), [href], [tabindex]:not([tabindex='-1'])";

/** Modal confirmation with keyboard parity: the sheet takes initial focus,
 *  Tab stays inside it, Escape cancels, and focus returns to the opener. */
export function ConfirmSheet({ item, action, busy, onCancel, onConfirm }: ConfirmProps) {
  const sheet = useRef<HTMLDivElement>(null);

  // Refs keep the trap installed once. Re-running the effect on `busy` would
  // re-capture the Cancel button as the "previously focused" element and lose
  // focus restoration when the sheet closes.
  const busyRef = useRef(busy);
  const cancelRef = useRef(onCancel);
  busyRef.current = busy;
  cancelRef.current = onCancel;

  useEffect(() => {
    const previouslyFocused = document.activeElement as HTMLElement | null;
    const cancel = sheet.current?.querySelector<HTMLElement>("[data-confirm-cancel]");
    const first = cancel ?? sheet.current?.querySelector<HTMLElement>(FOCUSABLE);
    first?.focus();
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        if (!busyRef.current) cancelRef.current();
        return;
      }
      if (event.key !== "Tab" || !sheet.current) return;
      const nodes = [...sheet.current.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
        (node) => node.offsetParent !== null,
      );
      if (nodes.length === 0) return;
      const firstNode = nodes[0]!;
      const lastNode = nodes[nodes.length - 1]!;
      if (event.shiftKey && document.activeElement === firstNode) {
        event.preventDefault();
        lastNode.focus();
      } else if (!event.shiftKey && document.activeElement === lastNode) {
        event.preventDefault();
        firstNode.focus();
      }
    };
    document.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("keydown", onKeyDown, true);
      previouslyFocused?.focus();
    };
  }, []);

  return (
    <div className="ui-sheet-backdrop" role="presentation" onClick={busy ? undefined : onCancel}>
      <div
        ref={sheet}
        className="ui-sheet"
        role="dialog"
        aria-modal="true"
        aria-label={action.label}
        onClick={(event) => event.stopPropagation()}
      >
        <ConfirmContent
          item={item}
          action={action}
          busy={busy}
          onCancel={onCancel}
          onConfirm={onConfirm}
        />
      </div>
    </div>
  );
}
