import type { ReactNode } from "react";

/** A flat section: hairline separator, no card. Keeps the popover compact. */
export function Panel({
  children,
  className = "",
  ...rest
}: { children: ReactNode; className?: string } & React.HTMLAttributes<HTMLElement>) {
  return (
    <section className={`ui-panel ${className}`.trim()} {...rest}>
      {children}
    </section>
  );
}
