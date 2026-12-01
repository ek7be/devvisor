import { useCallback, useState } from "react";
import {
  executeCleanup,
  getAutoCleanupHistory,
  getAutoCleanupStatus,
  getManualCleanupHistory,
  getStorageSnapshot,
  runAutoCleanup,
} from "../api";
import { errorMessage, formatAutoReportToast } from "../format";
import type {
  ActionResult,
  AutoCleanupReport,
  AutoCleanupStatus,
  CleanupProgress,
  ManualCleanupReport,
  StorageSnapshot,
} from "../types";
import { loadQuietly } from "./useIpcFeedback";

type Runner = <T>(operation: () => Promise<T>, onError?: (message: string) => void) => Promise<T | undefined>;

interface Deps {
  refresh: () => Promise<void>;
  refreshFull: () => void;
  show: (message: string) => void;
  showError: (message: string) => void;
  run: Runner;
}

/** Live auto-sweeper state and both cleanup executions (manual sweep and
 *  unattended pass) share one set of readouts and one error path. */
export function useAutoCleanup({ refresh, refreshFull, show, showError, run }: Deps) {
  const [snapshot, setSnapshot] = useState<StorageSnapshot | null>(null);
  const [autoStatus, setAutoStatus] = useState<AutoCleanupStatus | null>(null);
  const [autoHistory, setAutoHistory] = useState<AutoCleanupReport[]>([]);
  const [manualHistory, setManualHistory] = useState<ManualCleanupReport[]>([]);
  const [autoBusy, setAutoBusy] = useState(false);
  const [sweep, setSweep] = useState<CleanupProgress | null>(null);
  const [lastSweep, setLastSweep] = useState<ActionResult | null>(null);

  const loadAutoData = useCallback(
    () =>
      loadQuietly(async () => {
        const [nextSnapshot, nextStatus, nextHistory, nextManual] = await Promise.all([
          getStorageSnapshot(),
          getAutoCleanupStatus(),
          getAutoCleanupHistory(),
          getManualCleanupHistory(),
        ]);
        setSnapshot(nextSnapshot);
        setAutoStatus(nextStatus);
        setAutoHistory(nextHistory);
        setManualHistory(nextManual);
      }),
    [],
  );

  const loadManualHistory = useCallback(
    () => loadQuietly(async () => setManualHistory(await getManualCleanupHistory())),
    [],
  );

  const runAutoNow = useCallback(async () => {
    setAutoBusy(true);
    try {
      const report = await runAutoCleanup();
      show(formatAutoReportToast(report));
      void loadAutoData();
      await refresh();
      refreshFull();
    } catch (error) {
      showError(errorMessage(error));
    } finally {
      setAutoBusy(false);
    }
  }, [loadAutoData, refresh, refreshFull, show, showError]);

  const executeSweep = useCallback(
    async (ids: string[], dryRun: boolean) => {
      setSweep({ current: 0, total: ids.length, label: "" });
      await run(async () => {
        const result = await executeCleanup(ids, dryRun);
        setLastSweep(result);
        show(result.message);
        void loadManualHistory();
        await refresh();
        refreshFull();
      }, showError);
      setSweep(null);
    },
    [refresh, refreshFull, run, show, showError, loadManualHistory],
  );

  return {
    snapshot,
    autoStatus,
    autoHistory,
    manualHistory,
    autoBusy,
    sweep,
    lastSweep,
    loadAutoData,
    loadManualHistory,
    runAutoNow,
    executeSweep,
    setAutoBusy,
    setSweep,
  };
}
