import { useCallback, useEffect, useRef, useState } from "react";
import {
  getCleanupSnapshot,
  refreshCleanup,
} from "../api";
import { refreshScopesForView } from "../cleanupRefresh";
import type { View } from "../components/Header";
import { errorMessage } from "../format";
import { optionsToParams } from "../utils/cleanup";
import type { CleanupOptions, CleanupPlan, CleanupProgress, ProjectScan } from "../types";
import { loadQuietly } from "./useIpcFeedback";

/** Conservative defaults: only data older than a day, dangling images only. */
const DEFAULT_CLEANUP_OPTIONS: CleanupOptions = {
  until: "24h",
  all_images: false,
  keep_storage: null,
};

type Scope = "docker" | "full";

/** Cached cleanup data plus the debounced, per-scope refresh requests. */
export function useCleanupRefresh(monitoringEnabled: boolean) {
  const [cleanupOptions, setCleanupOptions] = useState<CleanupOptions>(DEFAULT_CLEANUP_OPTIONS);
  const [dockerPlan, setDockerPlan] = useState<CleanupPlan | null>(null);
  const [fullPlan, setFullPlan] = useState<CleanupPlan | null>(null);
  const [projectScan, setProjectScan] = useState<ProjectScan | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [scanProgress, setScanProgress] = useState<CleanupProgress | null>(null);
  const [refreshedAt, setRefreshedAt] = useState(0);
  const [error, setError] = useState<string | null>(null);

  const refreshTimer = useRef<number | null>(null);
  const requestRefresh = useCallback(
    (scope: Scope, delay = 0) => {
      const params = { ...optionsToParams(cleanupOptions), scope };
      const send = () =>
        void refreshCleanup(params).catch((failure: unknown) =>
          setError(errorMessage(failure)),
        );
      if (delay === 0) {
        send();
        return;
      }
      if (refreshTimer.current) window.clearTimeout(refreshTimer.current);
      refreshTimer.current = window.setTimeout(() => {
        refreshTimer.current = null;
        send();
      }, delay);
    },
    [cleanupOptions],
  );

  const refreshCleanupForView = useCallback(
    (targetView: View, delay = 0) => {
      for (const scope of refreshScopesForView(targetView, monitoringEnabled)) {
        requestRefresh(scope, delay);
      }
    },
    [monitoringEnabled, requestRefresh],
  );

  // Reading the cached snapshot is pure in-memory work: the view renders
  // immediately. Expensive scans are requested afterwards and arrive by event.
  const loadSnapshot = useCallback(
    () =>
      loadQuietly(
        async () => {
          const snapshot = await getCleanupSnapshot();
          setDockerPlan(snapshot.docker_plan);
          setFullPlan(snapshot.full_plan);
          setProjectScan(snapshot.project_scan);
          setRefreshing(snapshot.refreshing);
          setRefreshedAt(snapshot.refreshed_at_unix);
          setError(null);
        },
        setError,
      ),
    [],
  );

  const retry = useCallback(() => {
    setError(null);
    void loadSnapshot();
    requestRefresh("docker");
    requestRefresh("full");
  }, [loadSnapshot, requestRefresh]);

  useEffect(
    () => () => {
      if (refreshTimer.current) window.clearTimeout(refreshTimer.current);
    },
    [],
  );

  return {
    cleanupOptions,
    setCleanupOptions,
    dockerPlan,
    setDockerPlan,
    fullPlan,
    setFullPlan,
    projectScan,
    setProjectScan,
    refreshing,
    setRefreshing,
    scanProgress,
    setScanProgress,
    refreshedAt,
    error,
    loadSnapshot,
    requestRefresh,
    retry,
    refreshCleanupForView,
  };
}
