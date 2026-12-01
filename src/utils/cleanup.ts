import type { CleanupAction, CleanupOptions } from "../types";

/** The frontend mirror of `CleanupOptions::to_params` on the Rust side. */
export function optionsToParams(options: CleanupOptions): Record<string, string> {
  const params: Record<string, string> = {};
  if (options.until) params.until = options.until;
  if (options.all_images) params.all_images = "true";
  if (options.keep_storage) params.keep_storage = options.keep_storage;
  return params;
}

/** Short, human-readable explanation of what a target will actually do. */
export function describeCleanupAction(action: CleanupAction): string {
  if ("Native" in action) {
    const { program, args } = action.Native;
    return args.length > 0 ? `Run ${program} ${args.join(" ")}` : `Run ${program}`;
  }
  if ("Trash" in action) return `Move to Trash · ${action.Trash.path}`;
  if ("Delete" in action) return `Delete permanently · ${action.Delete.path}`;
  if ("WorktreeRemove" in action) return `Remove git worktree · ${action.WorktreeRemove.root}`;
  if ("GitGc" in action) return `Run git maintenance · ${action.GitGc.root}`;
  return "Cleanup";
}

/** Stable action kind used in manual history records. */
export function cleanupActionKind(action: CleanupAction): string {
  if ("Native" in action) return "native";
  if ("Trash" in action) return "trash";
  if ("Delete" in action) return "delete";
  if ("WorktreeRemove" in action) return "worktree-remove";
  if ("GitGc" in action) return "git-gc";
  return "unknown";
}

/** The frontend mirror of `CleanupConfig::is_excluded`: glob patterns with a
 *  plain-substring fallback, matched against both separator spellings. */
export function isExcludedPath(path: string, patterns: string[]): boolean {
  const slashed = path.replace(/\\/g, "/");
  return patterns.some((raw) => {
    const pattern = raw.trim().replace(/\\/g, "/");
    if (!pattern) return false;
    const glob = /[*?[\]]/.test(pattern);
    if (!glob) return slashed.includes(pattern);
    let source = "";
    for (let index = 0; index < pattern.length; index += 1) {
      const char = pattern[index]!;
      if (char === "*") {
        source += pattern[index + 1] === "*" ? ".*" : "[^/]*";
        if (pattern[index + 1] === "*") index += 1;
      } else if (char === "?") {
        source += "[^/]";
      } else if (char === "[") {
        const end = pattern.indexOf("]", index + 1);
        if (end < 0) {
          source += "\\[";
        } else {
          source += `[${pattern.slice(index + 1, end)}]`;
          index = end;
        }
      } else {
        source += char.replace(/[.+^${}()|\\]/g, "\\$&");
      }
    }
    return new RegExp(`^${source}$`).test(slashed) || new RegExp(source).test(slashed);
  });
}

/** The filesystem path an action acts on, when it has one. */
export function cleanupActionPath(action: CleanupAction): string | null {
  if ("Native" in action) return null;
  if ("Trash" in action) return action.Trash.path;
  if ("Delete" in action) return action.Delete.path;
  if ("WorktreeRemove" in action) return action.WorktreeRemove.root;
  if ("GitGc" in action) return action.GitGc.root;
  return null;
}
