import { Button, StatusDot, useHint } from "./ui";

/** One status meaning, with its longer explanation on the bold label only. */
function LegendRow({ status, label, text }: { status: string; label: string; text: string }) {
  const { ref, hoverEvents, focusEvents, tooltip } = useHint<HTMLSpanElement>({
    title: label,
    text,
  });
  return (
    <div className="ui-legend-row" {...focusEvents}>
      <StatusDot status={status} />
      <strong ref={ref} {...hoverEvents}>{label}</strong>
      <span>{text.split(".")[0]}.</span>
      {tooltip}
    </div>
  );
}

const MEANINGS: Array<{ status: string; label: string; text: string }> = [
  {
    status: "healthy",
    label: "Healthy",
    text: "The adapter's loopback health route answered as expected. The server is ready to use.",
  },
  {
    status: "running",
    label: "Running",
    text: "The process is up, but this framework declares no health route to probe.",
  },
  {
    status: "unhealthy",
    label: "Needs attention",
    text: "Two consecutive probes failed. Stop and restart the service, then check its own logs.",
  },
  {
    status: "exited",
    label: "Stopped",
    text: "A container that is no longer running. It stays in its stack with a Start action.",
  },
  {
    status: "unavailable",
    label: "Unavailable",
    text: "The container engine socket could not be reached; container rows are hidden until it returns.",
  },
];

/** The "?" panel in the Home toolbar. Built from the same Hint primitive and
 *  StatusDot primitive as the rows it explains — no separate legend styling. */
export function Legend({ onClose }: { onClose: () => void }) {
  return (
    <div className="ui-sheet-backdrop" role="presentation" onClick={onClose}>
      <div
        className="ui-sheet ui-legend"
        role="dialog"
        aria-modal="true"
        aria-label="Status legend"
        onClick={(event) => event.stopPropagation()}
      >
        <h2 className="ui-sheet-title">What the dots mean</h2>
        <p className="ui-sheet-message">Hover or focus a label for the full explanation.</p>
        {MEANINGS.map((meaning) => (
          <LegendRow key={meaning.status} {...meaning} />
        ))}
        <div className="ui-actions ui-actions--start">
          <Button onClick={onClose}>Close</Button>
        </div>
      </div>
    </div>
  );
}
