import type { ThemeMode, ThemePreset, UiEnvironment, UiSettings } from "./types";

/** Switching visual presets is a development preview tool. In a production
 *  build the preset always follows the platform, so only brightness is live. */
export const PRESET_OVERRIDE_ENABLED = import.meta.env.DEV;

/** Sending a sample notification is a development verification tool. In a
 *  production build the Wellness settings should not offer it. */
export const TEST_NOTIFICATION_ENABLED = import.meta.env.DEV;

/** Collapse an appearance choice back to `auto` where overriding is disallowed.
 *  This also neutralizes a preset saved by a development build. */
export function applyPresetPolicy(
  ui: UiSettings | null | undefined,
  allowOverride: boolean = PRESET_OVERRIDE_ENABLED,
): UiSettings | null {
  if (!ui || allowOverride) return ui ?? null;
  return { ...ui, preset: "auto" };
}

export interface ResolvedTheme {
  preset: ThemePreset;
  mode: Exclude<ThemeMode, "system">;
}

/** The light/dark preference to use when the mode is `system`. */
export function systemMode(environment: UiEnvironment | null): Exclude<ThemeMode, "system"> {
  if (typeof window !== "undefined" && typeof window.matchMedia === "function") {
    return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  }
  return environment?.theme === "dark" ? "dark" : "light";
}

/** Resolve a persisted choice plus startup environment into one concrete theme. */
export function resolveTheme(
  ui: UiSettings | null | undefined,
  environment: UiEnvironment | null,
  preferredMode: Exclude<ThemeMode, "system"> = systemMode(environment),
): ResolvedTheme {
  const preset: ThemePreset =
    ui?.preset && ui.preset !== "auto" ? ui.preset : (environment?.os ?? "macos");
  const mode = ui?.mode && ui.mode !== "system" ? ui.mode : preferredMode;
  return { preset, mode };
}

/** Write the resolved theme to the root element; the CSS owns everything else. */
export function applyTheme(theme: ResolvedTheme): void {
  if (typeof document === "undefined") return;
  document.documentElement.dataset.theme = `${theme.preset}-${theme.mode}`;
}

/** Follow OS light/dark changes while the user left the mode on `system`. */
export function watchSystemMode(
  ui: UiSettings | null | undefined,
  environment: UiEnvironment | null,
  apply: (theme: ResolvedTheme) => void,
): () => void {
  if (ui?.mode && ui.mode !== "system") return () => {};
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return () => {};
  const query = window.matchMedia("(prefers-color-scheme: dark)");
  if (typeof query.addEventListener !== "function") return () => {};
  const onChange = () => apply(resolveTheme(ui, environment));
  query.addEventListener("change", onChange);
  return () => query.removeEventListener("change", onChange);
}
