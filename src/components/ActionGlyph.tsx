import type { ReactNode } from "react";

const GLYPHS: Record<string, ReactNode> = {
  open: <path d="M7 17 17 7M8 7h9v9" />,
  copy: (
    <>
      <rect x="8" y="8" width="12" height="12" rx="2" />
      <path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2" />
    </>
  ),
  folder: <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />,
  status: (
    <>
      <circle cx="12" cy="12" r="9" />
      <path d="M12 11v5M12 8h.01" />
    </>
  ),
  logs: <path d="M5 6h14M5 12h14M5 18h9" />,
  restart: (
    <>
      <path d="M20 12a8 8 0 1 1-2.3-5.7" />
      <path d="M20 4v5h-5" />
    </>
  ),
  stop: <rect x="6" y="6" width="12" height="12" rx="2" />,
  generic: (
    <>
      <rect x="5" y="5" width="6" height="6" rx="1" />
      <rect x="13" y="5" width="6" height="6" rx="1" />
      <rect x="5" y="13" width="6" height="6" rx="1" />
      <rect x="13" y="13" width="6" height="6" rx="1" />
    </>
  ),
};

// Action ids/backend icons -> glyph name. A backend-provided icon wins, so
// adding an adapter never needs a UI change.
const GLYPH_BY_ACTION: Record<string, string> = {
  open: "open",
  "copy-url": "copy",
  reveal: "folder",
  status: "status",
  logs: "logs",
  restart: "restart",
  stop: "stop",
};

export function glyphFor(action: { icon: string | null; id: string }): string {
  return GLYPH_BY_ACTION[action.icon ?? ""] ?? GLYPH_BY_ACTION[action.id] ?? "generic";
}

/** Small line glyph for an action. Falls back to a neutral icon for new actions. */
export function ActionGlyph({ name }: { name: string }) {
  return (
    <svg className="action-glyph" viewBox="0 0 24 24" aria-hidden="true">
      {GLYPHS[name] ?? GLYPHS.generic}
    </svg>
  );
}
