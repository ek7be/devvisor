import type { ReactNode } from "react";

/** One section-heading style for every view. */
export function SectionHeader({
  title,
  hint,
  action,
}: {
  /** Omit when a tab above already names the section; the hint and action still show. */
  title?: string;
  hint?: ReactNode;
  action?: ReactNode;
}) {
  if (!title) {
    if (!hint && !action) return null;
    return (
      <div className="ui-section-meta">
        {hint && <p className="ui-section-hint">{hint}</p>}
        {action && <div className="ui-section-action">{action}</div>}
      </div>
    );
  }
  return (
    <>
      <div className="ui-section-header">
        <h2>{title}</h2>
        {action && <div className="ui-section-action">{action}</div>}
      </div>
      {hint && <p className="ui-section-hint">{hint}</p>}
    </>
  );
}
