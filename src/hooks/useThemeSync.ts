import { useEffect, useState } from "react";
import {
  applyPresetPolicy,
  applyTheme,
  resolveTheme,
  watchSystemMode,
  type ResolvedTheme,
} from "../theme";
import type { Settings, UiEnvironment, UiSettings } from "../types";

/** One source of truth for the active theme: the unsaved Appearance preview
 *  while it is open, otherwise the persisted choice, then the OS preset. */
export function useThemeSync(
  settings: Settings | null,
  environment: UiEnvironment | null,
  view: string,
  activeSection: string | null,
) {
  const [theme, setTheme] = useState<ResolvedTheme | null>(null);
  const [themePreview, setThemePreview] = useState<UiSettings | null>(null);

  useEffect(() => {
    const ui = applyPresetPolicy(themePreview ?? settings?.ui ?? null);
    const apply = (next: ResolvedTheme) => {
      setTheme(next);
      applyTheme(next);
    };
    apply(resolveTheme(ui, environment));
    return watchSystemMode(ui, environment, apply);
  }, [themePreview, settings?.ui, environment]);

  // Leaving Appearance without saving drops the preview so the persisted
  // theme is applied again. Switching to another view clears it too.
  useEffect(() => {
    if (view !== "settings" || activeSection !== "appearance") {
      setThemePreview(null);
    }
  }, [view, activeSection]);

  return { theme, themePreview, setThemePreview };
}
