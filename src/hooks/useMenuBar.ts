import { useCallback, useState } from "react";
import { getMenuBarState, listMenuBarApps, setMenuBarCollapsed } from "../api";
import type { MenuBarApp, MenuBarStatus } from "../types";
import { loadQuietly, useActionFeedback } from "./useIpcFeedback";

interface Deps {
  show: (message: string) => void;
  showError: (message: string) => void;
}

/** The cheap menu-bar reads and the collapse toggle behind Settings. */
export function useMenuBar({ show, showError }: Deps) {
  const [menuBarStatus, setMenuBarStatus] = useState<MenuBarStatus | null>(null);
  const [menuBarApps, setMenuBarApps] = useState<MenuBarApp[]>([]);
  const act = useActionFeedback({ show, showError });

  const loadMenuBarData = useCallback(
    () =>
      loadQuietly(async () => {
        const [status, apps] = await Promise.all([getMenuBarState(), listMenuBarApps()]);
        setMenuBarStatus(status);
        setMenuBarApps(apps);
      }),
    [],
  );

  const toggleMenuBar = useCallback(
    (collapsed: boolean) => act(() => setMenuBarCollapsed(collapsed), loadMenuBarData),
    [act, loadMenuBarData],
  );

  return {
    menuBarStatus,
    menuBarApps,
    loadMenuBarData,
    toggleMenuBar,
    refreshMenuBarApps: loadMenuBarData,
  };
}
