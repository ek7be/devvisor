import type { ReactNode } from "react";
import { Button } from "./Button";

/** Inline confirmation frame: the back link plus the confirm body. Both
 *  cleanup views use it so their inline flows stay identical. */
export function ConfirmShell({
  backTo,
  onBack,
  busy,
  children,
}: {
  backTo: string;
  onBack: () => void;
  busy: boolean;
  children: ReactNode;
}) {
  return (
    <div className="ui-confirm">
      <Button variant="ghost" size="sm" onClick={onBack} disabled={busy}>
        ← Back to {backTo}
      </Button>
      {children}
    </div>
  );
}
