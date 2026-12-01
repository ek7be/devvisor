export type Surface = "popover" | "detached";

/** The same bundle is loaded in both windows; only this query flag selects
 *  the compact popover or the wide two-column surface. */
export function detectSurface(search: string): Surface {
  return new URLSearchParams(search).get("surface") === "detached" ? "detached" : "popover";
}
