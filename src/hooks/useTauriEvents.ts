import { useEffect } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";

/** Subscribe to a fixed set of Tauri events for the component's lifetime.
 *  The subscribe callback must be stable so listeners are not re-registered. */
export function useTauriEvents(subscribe: () => Array<Promise<UnlistenFn>>) {
  useEffect(() => {
    const listeners = subscribe();
    return () => {
      listeners.forEach((listener) => void listener.then((stop) => stop()));
    };
  }, [subscribe]);
}
