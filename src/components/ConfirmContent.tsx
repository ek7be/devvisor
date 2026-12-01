import { useState } from "react";
import type { ConfirmProps } from "../types";
import { Button, Checkbox } from "./ui";

/**
 * The body of a destructive-action confirmation. Rendered both by the modal
 * ConfirmSheet and inline inside DockerView, so the two stay in sync.
 */
export function ConfirmContent({ item, action, busy, onCancel, onConfirm }: ConfirmProps) {
  const needsVolumes = action.id === "prune-volumes";
  const [volumes, setVolumes] = useState(true);

  return (
    <>
      <div className="ui-sheet-icon">{action.destructive ? "!" : "↻"}</div>
      <h2 className="ui-sheet-title">{action.label}</h2>
      <p className="ui-sheet-target">
        {item.title} — {item.subtitle}
      </p>
      <p className="ui-sheet-message">{action.confirm_message ?? "Are you sure?"}</p>
      {needsVolumes && (
        <div className="ui-sheet-check">
          <Checkbox
            id="include-volumes"
            label="I understand unused volumes (and their data) will be removed"
            checked={volumes}
            onChange={(event) => setVolumes(event.target.checked)}
          />
        </div>
      )}
      <div className="ui-actions">
        <Button onClick={onCancel} disabled={busy} data-confirm-cancel>Cancel</Button>
        <Button
          variant={action.destructive ? "danger" : "primary"}
          onClick={() => onConfirm(volumes)}
          disabled={busy}
        >
          {busy ? "Working…" : "Confirm"}
        </Button>
      </div>
    </>
  );
}
