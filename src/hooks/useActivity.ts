import { useCallback, useState } from "react";
import { clearActivity, getActivity, listSockets, stopPid } from "../api";
import { errorMessage } from "../format";
import type { ActivityEvent, ActionResult, SocketView } from "../types";
import { loadQuietly } from "./useIpcFeedback";

type Runner = <T>(operation: () => Promise<T>, onError?: (message: string) => void) => Promise<T | undefined>;

interface Deps {
  show: (message: string) => void;
  showError: (message: string) => void;
  run: Runner;
  refreshInventory: () => Promise<void>;
}

/** Local activity history plus the Ports inventory. Reads are cached in
 *  memory on the Rust side; only an explicit refresh hits the socket table. */
export function useActivity({ show, showError, run, refreshInventory }: Deps) {
  const [activity, setActivity] = useState<ActivityEvent[]>([]);
  const [sockets, setSockets] = useState<SocketView[]>([]);
  const [portsBusy, setPortsBusy] = useState(false);

  const load = useCallback(
    () =>
      loadQuietly(async () => {
        const [events, views] = await Promise.all([getActivity(), listSockets()]);
        setActivity(events);
        setSockets(views);
      }),
    [],
  );

  const append = useCallback((event: ActivityEvent) => {
    setActivity((current) => [...current, event].slice(-500));
  }, []);

  const clear = useCallback(
    () =>
      run(async () => {
        const result = await clearActivity();
        if (result.ok) {
          setActivity([]);
          show(result.message);
        } else {
          showError(result.message);
        }
      }, showError),
    [run, show, showError],
  );

  const refreshPorts = useCallback(
    () =>
      loadQuietly(async () => {
        setPortsBusy(true);
        try {
          setSockets(await listSockets());
        } finally {
          setPortsBusy(false);
        }
      }),
    [],
  );

  const stopByPid = useCallback(
    async (pid: number): Promise<ActionResult | undefined> => {
      setPortsBusy(true);
      try {
        const result = await run(() => stopPid(pid), showError);
        if (result?.ok) show(result.message);
        await refreshInventory();
        await refreshPorts();
        return result;
      } catch (error) {
        showError(errorMessage(error));
        return undefined;
      } finally {
        setPortsBusy(false);
      }
    },
    [run, show, showError, refreshInventory, refreshPorts],
  );

  return {
    activity,
    sockets,
    portsBusy,
    load,
    append,
    clear,
    refreshPorts,
    stopByPid,
    setActivity,
    setSockets,
  };
}
