import type { ActionSpec, ConfirmRequest } from "../types";
import { ConfirmSheet } from "./ConfirmSheet";
import { ContextMenu, type ContextExtra } from "./ContextMenu";

interface Props {
  contextMenu: {
    title: string;
    actions: ActionSpec[];
    x: number;
    y: number;
  } | null;
  pending: ConfirmRequest | null;
  bulk: ConfirmRequest | null;
  busy: boolean;
  /** UI-only metadata entries, kept separate from the backend action list. */
  contextExtra?: ContextExtra[];
  onContextAction: (action: ActionSpec) => void;
  onCloseContext: () => void;
  onConfirmItem: (includeVolumes: boolean) => void;
  onCancelItem: () => void;
  onConfirmBulk: () => void;
  onCancelBulk: () => void;
}

/** Every overlay that can interrupt a click: quick actions, a row's confirm
 *  sheet and the synthesized stack-level confirm sheet. */
export function ConfirmHost({
  contextMenu,
  pending,
  bulk,
  busy,
  contextExtra = [],
  onContextAction,
  onCloseContext,
  onConfirmItem,
  onCancelItem,
  onConfirmBulk,
  onCancelBulk,
}: Props) {
  return (
    <>
      {contextMenu && (
        <ContextMenu
          title={contextMenu.title}
          actions={contextMenu.actions}
          x={contextMenu.x}
          y={contextMenu.y}
          onClose={onCloseContext}
          onAction={onContextAction}
          extra={contextExtra}
        />
      )}
      {bulk && (
        <ConfirmSheet
          item={bulk.item}
          action={bulk.action}
          busy={busy}
          onCancel={onCancelBulk}
          onConfirm={onConfirmBulk}
        />
      )}
      {pending && (
        <ConfirmSheet
          item={pending.item}
          action={pending.action}
          busy={busy}
          onCancel={onCancelItem}
          onConfirm={onConfirmItem}
        />
      )}
    </>
  );
}
