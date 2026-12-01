import { useCallback, useState } from "react";
import { errorMessage } from "../format";

/** The shared `busy` envelope: one flag around any async command, with a
 *  uniform error path so no command has to repeat its own try/catch. */
export function useBusy() {
  const [busy, setBusy] = useState(false);

  const run = useCallback(
    async <T,>(operation: () => Promise<T>, onError?: (message: string) => void) => {
      setBusy(true);
      try {
        return await operation();
      } catch (error) {
        onError?.(errorMessage(error));
        return undefined;
      } finally {
        setBusy(false);
      }
    },
    [],
  );

  return { busy, run };
}
