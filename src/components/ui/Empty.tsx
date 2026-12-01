import type { ReactNode } from "react";

/** Consistent message for a section or list that has nothing to show yet. */
export function Empty({ children }: { children: ReactNode }) {
  return <p className="ui-empty">{children}</p>;
}
