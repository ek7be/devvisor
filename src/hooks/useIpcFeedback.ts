import { useCallback } from "react";
import { errorMessage } from "../format";
import type { ActionResult } from "../types";

interface Feedback {
  show: (message: string) => void;
  showError: (message: string) => void;
}

/** Run an IPC action, report its result and optionally refresh afterwards.
 *  Every failure travels through the same toast channel. */
export function useActionFeedback({ show, showError }: Feedback) {
  return useCallback(
    async (operation: () => Promise<ActionResult>, after?: () => void | Promise<void>) => {
      try {
        const result = await operation();
        show(result.message);
        if (after) await after();
      } catch (error) {
        showError(errorMessage(error));
      }
    },
    [show, showError],
  );
}

/** A read that keeps the last known values when a command is unavailable.
 *  Callers that own an error state can pass `onError` so the failure is visible
 *  and retryable instead of silently leaving stale data on screen. */
export async function loadQuietly(
  operation: () => Promise<void>,
  onError?: (message: string) => void,
): Promise<void> {
  try {
    await operation();
  } catch (error) {
    onError?.(errorMessage(error));
  }
}
