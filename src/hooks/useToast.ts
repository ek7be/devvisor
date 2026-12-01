import { useCallback, useEffect, useState } from "react";
import { errorMessage } from "../format";
import type { ActionResult } from "../types";

/** One transient message channel for the whole popover. Action results carry
 *  their own side effect (copying a URL), so every caller shares that too. */
export function useToast() {
  const [toast, setToast] = useState<string | null>(null);

  useEffect(() => {
    if (!toast) return;
    const timer = window.setTimeout(() => setToast(null), 3200);
    return () => window.clearTimeout(timer);
  }, [toast]);

  const show = useCallback((message: string) => setToast(message), []);
  const showError = useCallback((error: unknown) => setToast(errorMessage(error)), []);
  const showResult = useCallback((result: ActionResult) => {
    if (result.data && typeof result.data.url === "string" && result.message === "URL copied") {
      void navigator.clipboard?.writeText(result.data.url);
    }
    setToast(result.message);
  }, []);

  return { toast, show, showError, showResult, setToast };
}
