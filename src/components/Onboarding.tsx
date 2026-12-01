import { useEffect, useRef, useState } from "react";
import { Button, StatusDot } from "./ui";

const CARDS = [
  {
    title: "1 · Read the dots",
    body: "Each row carries a status dot: green means healthy, red means stopped or unhealthy. Expand a row for ports, dependencies and its own actions.",
    visual: <StatusDot status="healthy" />,
  },
  {
    title: "2 · Projects are stacks",
    body: "A dev server and the containers that belong to it are grouped into one stack. Right-click its header to restart or stop every service together.",
    visual: <span className="ui-onboard-glyph" aria-hidden="true">▤</span>,
  },
  {
    title: "3 · Actions ask first",
    body: "Open, copy and status run immediately. Stop, restart and prune always open a confirmation sheet — including from the tray and the command palette.",
    visual: <span className="ui-onboard-glyph" aria-hidden="true">!</span>,
  },
  {
    title: "4 · Cleanup stays reversible",
    body: "Cleanup previews targets first, defaults to dry-run, and moves project data to the Trash so a run can be undone from the audit history.",
    visual: <span className="ui-onboard-glyph" aria-hidden="true">↶</span>,
  },
];

/** First-run overlay. Driven by `ux.onboarding_seen`; dismissing writes the
 *  flag back through the same settings envelope as every other preference. */
export function Onboarding({ onDone }: { onDone: () => void }) {
  const [index, setIndex] = useState(0);
  const closeRef = useRef<HTMLButtonElement>(null);
  const card = CARDS[index]!;

  useEffect(() => {
    closeRef.current?.focus();
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") onDone();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onDone]);

  return (
    <div className="ui-sheet-backdrop" role="presentation">
      <div
        className="ui-sheet ui-onboarding"
        role="dialog"
        aria-modal="true"
        aria-label="Welcome to Devvisor"
      >
        <div className="ui-sheet-icon">{card.visual}</div>
        <h2 className="ui-sheet-title">{card.title}</h2>
        <p className="ui-sheet-message">{card.body}</p>
        <div className="ui-onboard-progress" aria-label={`Step ${index + 1} of ${CARDS.length}`}>
          {CARDS.map((_, step) => (
            <span key={step} className={step === index ? "is-active" : ""} aria-hidden="true" />
          ))}
        </div>
        <div className="ui-actions">
          <Button
            onClick={() => (index === CARDS.length - 1 ? onDone() : setIndex(index + 1))}
            ref={closeRef}
          >
            {index === CARDS.length - 1 ? "Got it" : "Next"}
          </Button>
        </div>
      </div>
    </div>
  );
}
