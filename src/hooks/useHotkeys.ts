import { useEffect } from "react";
import type { View } from "../components/Header";

interface Props {
  onView: (view: View) => void;
  onSearch: () => void;
  onPalette: () => void;
  onEscape: () => void;
}

const ORDER: View[] = ["inventory", "activity", "cleanup", "settings"];

/** In-webview keyboard layer. Global shortcuts (⌘⇧D / ⌘K) are registered
 *  natively; these work in every surface, including a plain browser preview.
 *  Plain 1/2/3 switch views only when no control has focus, so text fields
 *  keep every character. */
export function useHotkeys({ onView, onSearch, onPalette, onEscape }: Props) {
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      const typing = Boolean(
        target?.closest("input, textarea, select, [contenteditable='true']"),
      );

      if (event.key === "Escape") {
        onEscape();
        return;
      }
      const modifier = event.metaKey || event.ctrlKey;
      const key = event.key.toLowerCase();
      if (modifier && key === "k") {
        event.preventDefault();
        onPalette();
        return;
      }
      if (modifier && ["1", "2", "3", "4"].includes(event.key)) {
        event.preventDefault();
        onView(ORDER[Number(event.key) - 1]!);
        return;
      }
      if (!modifier && !event.altKey && !typing) {
        if (["1", "2", "3"].includes(event.key)) {
          onView(ORDER[Number(event.key) - 1]!);
        } else if (event.key === "/") {
          event.preventDefault();
          onSearch();
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onView, onSearch, onPalette, onEscape]);
}
