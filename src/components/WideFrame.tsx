import type { ReactNode } from "react";
import type { Surface } from "../surface";
import { DetachedLayout } from "./DetachedLayout";
import type { View } from "./Header";

/** The two-column frame belongs to Home only: a selected inventory row has no
 *  meaning on Cleanup, Activity or Settings, so those views use the full width.
 *  Selection state stays in App, so returning to Home restores the same item. */
export function WideFrame({
  surface,
  view,
  list,
  detail,
}: {
  surface: Surface;
  view: View;
  list: ReactNode;
  detail: ReactNode;
}) {
  if (surface !== "detached" || view !== "inventory") return <>{list}</>;
  return <DetachedLayout list={list} detail={detail} />;
}
