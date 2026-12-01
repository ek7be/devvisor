import { useEffect, useMemo, useRef, useState } from "react";
import { Button } from "./ui";
import type { ActionSpec, Item, ProjectMeta } from "../types";
import { itemProjectKey } from "../utils/projectMeta";

export interface PaletteCommand {
  id: string;
  label: string;
  hint?: string;
  run: () => void;
}

interface Entry {
  key: string;
  label: string;
  hint?: string;
  pinned: boolean;
  run: () => void;
}

/** Subsequence score: exact prefix first, then substring, then sparse matches.
 *  A lower number is a better match; `null` means no match. */
export function fuzzyScore(text: string, needle: string): number | null {
  const haystack = text.toLowerCase();
  const query = needle.trim().toLowerCase();
  if (!query) return 0;
  if (haystack === query) return -2;
  if (haystack.startsWith(query)) return -1;
  const direct = haystack.indexOf(query);
  if (direct >= 0) return direct;
  let cursor = 0;
  let gaps = 0;
  for (const character of query) {
    const found = haystack.indexOf(character, cursor);
    if (found < 0) return null;
    gaps += found - cursor;
    cursor = found + 1;
  }
  return 100 + gaps;
}

/** One palette for navigation commands and the inventory's own data-driven
 *  actions. No new IPC: entries come from `useInventory()` and `ActionSpec`s.
 *  Destructive entries are handed back to App's confirmation host. */
export function Palette({
  commands,
  items,
  projects,
  onClose,
  onAction,
}: {
  commands: PaletteCommand[];
  items: Item[];
  projects: Record<string, ProjectMeta>;
  onClose: () => void;
  onAction: (item: Item, action: ActionSpec) => void;
}) {
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const input = useRef<HTMLInputElement>(null);

  const entries = useMemo<Entry[]>(() => {
    const navigation: Entry[] = commands.map((command) => ({
      key: `command:${command.id}`,
      label: command.label,
      hint: command.hint,
      pinned: false,
      run: command.run,
    }));
    const actions: Entry[] = items.flatMap((item) => {
      const key = itemProjectKey(item);
      const pinned = Boolean(key && projects[key]?.pinned);
      const label = (key && projects[key]?.label) || item.title;
      return item.actions.map((action) => ({
        key: `action:${item.id}:${action.id}`,
        label: `${label} · ${action.label}`,
        hint: action.needs_confirm ? `${item.subtitle} · asks first` : item.subtitle,
        pinned,
        // The action is handed to App's confirm host; the palette never runs a
        // destructive action directly.
        run: () => onAction(item, action),
      }));
    });
    return [...navigation, ...actions];
  }, [commands, items, projects, onAction]);

  const filtered = useMemo(() => {
    const scored = entries
      .map((entry) => ({ entry, score: fuzzyScore(entry.label, query) }))
      .filter((candidate): candidate is { entry: Entry; score: number } => candidate.score !== null);
    scored.sort((left, right) => {
      if (left.entry.pinned !== right.entry.pinned) return left.entry.pinned ? -1 : 1;
      if (left.score !== right.score) return left.score - right.score;
      return left.entry.label.localeCompare(right.entry.label);
    });
    return scored.map((candidate) => candidate.entry);
  }, [entries, query]);

  useEffect(() => {
    input.current?.focus();
  }, []);

  const choose = (index: number) => {
    const entry = filtered[index];
    if (!entry) return;
    onClose();
    entry.run();
  };

  return (
    <div className="ui-sheet-backdrop" role="presentation" onClick={onClose}>
      <div
        className="ui-palette"
        role="dialog"
        aria-modal="true"
        aria-label="Command palette"
        onClick={(event) => event.stopPropagation()}
        onKeyDown={(event) => {
          if (event.key === "Escape") {
            event.preventDefault();
            onClose();
          } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
            event.preventDefault();
            const step = event.key === "ArrowDown" ? 1 : -1;
            setActive((current) => (current + step + filtered.length) % Math.max(1, filtered.length));
          } else if (event.key === "Enter") {
            event.preventDefault();
            choose(active);
          }
        }}
      >
        <input
          ref={input}
          className="ui-input ui-palette-input"
          placeholder="Search commands, servers and actions…"
          aria-label="Search commands"
          value={query}
          onChange={(event) => {
            setQuery(event.target.value);
            setActive(0);
          }}
        />
        <div className="ui-palette-list" role="listbox" aria-label="Commands and actions">
          {filtered.length === 0 && <div className="ui-note">No matching commands.</div>}
          {filtered.map((entry, index) => (
            <button
              key={entry.key}
              type="button"
              role="option"
              aria-selected={index === active}
              className={`ui-palette-item${index === active ? " is-active" : ""}`}
              onMouseEnter={() => setActive(index)}
              onClick={() => choose(index)}
            >
              <span>
                {entry.pinned && <span className="ui-palette-pin" aria-label="Pinned">★ </span>}
                {entry.label}
              </span>
              {entry.hint && <span className="ui-palette-hint">{entry.hint}</span>}
            </button>
          ))}
        </div>
        <div className="ui-activity-actions">
          <Button size="sm" onClick={onClose}>Close</Button>
        </div>
      </div>
    </div>
  );
}
