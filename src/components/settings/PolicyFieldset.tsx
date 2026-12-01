import type { ReactNode } from "react";

/** One native switch disables a whole policy. Keeping the fieldset shape here
 *  means every settings section disables its subtree the same way. */
export function PolicyFieldset({
  label,
  disabled,
  children,
}: {
  label: string;
  disabled: boolean;
  children: ReactNode;
}) {
  return (
    <fieldset className="ui-policy" disabled={disabled} aria-label={label}>
      {children}
    </fieldset>
  );
}
