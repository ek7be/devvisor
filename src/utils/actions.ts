import type { ActionSpec, StackTarget } from "../types";

/** Actions are ordered: the primary "open" first, destructive ones last. */
export function partitionActions(actions: ActionSpec[]) {
  const primary = actions.find((action) => action.id === "open");
  const others = actions.filter((action) => action !== primary);
  return { primary, others, firstDestructive: others.findIndex((action) => action.destructive) };
}

export type StackActionId = "restart" | "stop";
export const STACK_ACTION_IDS: StackActionId[] = ["restart", "stop"];

/** One spec serves both the context menu and the confirmation sheet; the
 *  detailed confirm message is built only when a stack is being confirmed. */
export function stackAction(id: StackActionId, stack?: StackTarget): ActionSpec {
  const stop = id === "stop";
  return {
    id,
    label: stop ? "Stop stack" : "Restart stack",
    icon: id,
    destructive: true,
    needs_confirm: true,
    confirm_message: stack
      ? `${stop ? "Stop" : "Restart"} every service in "${stack.label}"?\n${stack.items
          .map((item) => `• ${item.title}`)
          .join("\n")}`
      : null,
  };
}

export const STACK_ACTIONS: ActionSpec[] = STACK_ACTION_IDS.map((id) => stackAction(id));
