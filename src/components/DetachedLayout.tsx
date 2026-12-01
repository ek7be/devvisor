import type { ReactNode } from "react";

/** The wide surface is the same React tree in a two-column frame: the list on
 *  the left, the detail/activity pane on the right. No second style language —
 *  all sizes and colours come from the shared tokens under `[data-surface]`. */
export function DetachedLayout({ list, detail }: { list: ReactNode; detail: ReactNode }) {
  return (
    <div className="ui-detached-layout" data-surface="detached">
      <section className="ui-detached-list" aria-label="Inventory list">
        {list}
      </section>
      <section className="ui-detached-detail" aria-label="Details and activity">
        {detail}
      </section>
    </div>
  );
}
