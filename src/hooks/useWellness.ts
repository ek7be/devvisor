import { useCallback, useState } from "react";
import {
  getWellnessState,
  previewReminderSound,
  sendTestNotification,
  setWellnessPaused,
  snoozeWellness,
} from "../api";
import type { WellnessState } from "../types";
import { loadQuietly, useActionFeedback } from "./useIpcFeedback";

interface Deps {
  show: (message: string) => void;
  showError: (message: string) => void;
}

/** Session pause/snooze state plus the one-off reminder commands. */
export function useWellness({ show, showError }: Deps) {
  const [wellnessState, setWellnessState] = useState<WellnessState | null>(null);
  const act = useActionFeedback({ show, showError });

  const loadWellness = useCallback(
    () =>
      loadQuietly(async () => {
        setWellnessState(await getWellnessState());
      }),
    [],
  );

  const pauseWellness = useCallback(
    (paused: boolean) => act(() => setWellnessPaused(paused), loadWellness),
    [act, loadWellness],
  );
  const snoozeNow = useCallback(() => act(snoozeWellness, loadWellness), [act, loadWellness]);
  const testNotification = useCallback(() => act(sendTestNotification), [act]);
  const previewSound = useCallback(
    (kind: "eye" | "move") => act(() => previewReminderSound(kind)),
    [act],
  );

  return { wellnessState, loadWellness, pauseWellness, snoozeNow, testNotification, previewSound };
}
