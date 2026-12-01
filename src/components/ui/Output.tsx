import { useState } from "react";
import { Button } from "./Button";

/** Bounded `status` / `logs` output captured by a read-only action. When a
 *  stream is attached it gains a Live badge, copy/clear/stop controls and a
 *  local search field; the plain snapshot form stays unchanged. */
export function Output({
  title,
  command,
  lines,
  timedOut = false,
  live = false,
  onCopy,
  onClear,
  onStop,
}: {
  title: string;
  command: string;
  lines: string[];
  timedOut?: boolean;
  live?: boolean;
  onCopy?: () => void;
  onClear?: () => void;
  onStop?: () => void;
}) {
  const [needle, setNeedle] = useState("");
  const interactive = Boolean(onCopy || onClear || onStop || live);
  const visible = needle
    ? lines.filter((line) => line.toLowerCase().includes(needle.trim().toLowerCase()))
    : lines;

  const copy = () => {
    const text = lines.join("\n");
    if (onCopy) onCopy();
    else void navigator.clipboard?.writeText(text);
  };

  return (
    <div className="ui-output" aria-label={title}>
      <div className="ui-output-head">
        <span>{title}</span>
        {live && (
          <span className="ui-output-live" role="status">
            <span className="ui-output-live-dot" aria-hidden="true" /> Live
          </span>
        )}
        {timedOut && <span className="ui-output-note">timed out</span>}
      </div>
      {interactive && (
        <div className="ui-output-actions">
          <input
            className="ui-input ui-output-search"
            type="search"
            aria-label={`Search ${title}`}
            placeholder="Search output…"
            value={needle}
            onChange={(event) => setNeedle(event.target.value)}
          />
          <Button size="sm" variant="ghost" onClick={copy}>Copy</Button>
          {onClear && <Button size="sm" variant="ghost" onClick={onClear}>Clear</Button>}
          {live && onStop && <Button size="sm" variant="ghost" onClick={onStop}>Stop</Button>}
        </div>
      )}
      <pre>{visible.length > 0 ? visible.join("\n") : needle ? "(no matches)" : "(no output)"}</pre>
      <code>{command}</code>
    </div>
  );
}
