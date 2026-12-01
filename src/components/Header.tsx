import type { IconType } from "react-icons";
import { FiActivity, FiBox, FiEye, FiMaximize2, FiMinimize2, FiServer, FiSettings, FiTrash2 } from "react-icons/fi";
import { collapseDetachedWindow, openDetachedWindow } from "../api";
import type { Counts } from "../types";

export type View = "inventory" | "activity" | "cleanup" | "settings";

const NAV: { id: View; label: string; Icon: IconType }[] = [
  { id: "inventory", label: "Home", Icon: FiBox },
  { id: "activity", label: "Activity", Icon: FiActivity },
  { id: "cleanup", label: "Cleanup", Icon: FiTrash2 },
  { id: "settings", label: "Settings", Icon: FiSettings },
];

export function Header({
  view,
  onView,
  counts,
  showContainers = true,
  surface = "popover",
  onDetach,
}: {
  view: View;
  onView: (view: View) => void;
  counts: Counts;
  /** The Monitoring switch hides the whole container area from the UI. */
  showContainers?: boolean;
  surface?: "popover" | "detached";
  onDetach?: () => void;
}) {
  const countLabel = showContainers
    ? `${counts.servers} servers · ${counts.containers} containers`
    : `${counts.servers} servers`;
  return (
    <header className="ui-header">
      <span className="ui-brand" role="img" title="Devvisor" aria-label="Devvisor">
        <FiEye aria-hidden="true" />
      </span>
      <nav className="ui-nav" aria-label="Views">
        {NAV.map(({ id, label, Icon }) => (
          <button
            key={id}
            type="button"
            className={`ui-nav-item${view === id ? " active" : ""}`}
            onClick={() => onView(id)}
            title={label}
            aria-label={label}
            aria-current={view === id ? "page" : undefined}
          >
            <Icon aria-hidden="true" />
          </button>
        ))}
      </nav>
      <span className="ui-counts" role="img" title={countLabel} aria-label={countLabel}>
        <FiServer aria-hidden="true" />
        {counts.servers}
        {showContainers && (
          <>
            <span className="ui-count-divider">·</span>
            <FiBox aria-hidden="true" />
            {counts.containers}
          </>
        )}
      </span>
      {surface === "popover" ? (
        <button
          type="button"
          className="ui-chrome-icon"
          onClick={() => void openDetachedWindow().then(() => onDetach?.())}
          title="Open wide window"
          aria-label="Open wide window"
        >
          <FiMaximize2 aria-hidden="true" />
        </button>
      ) : (
        <button
          type="button"
          className="ui-chrome-icon"
          onClick={() => void collapseDetachedWindow()}
          title="Back to menu bar"
          aria-label="Back to menu bar"
        >
          <FiMinimize2 aria-hidden="true" />
        </button>
      )}
    </header>
  );
}
