import { useCallback, useEffect, useRef } from "react";

const byValue = <T,>(a: T, b: T): boolean => JSON.stringify(a) === JSON.stringify(b);

/** Debounced persistence for controlled-form drafts.
 *
 *  A changed value is written once the user pauses. `flush()` commits a
 *  pending value immediately, which lets views save before navigating away and
 *  on unmount so no edit is silently dropped. Re-scheduling an equal value is
 *  a no-op, so parent-driven re-renders cannot cause redundant writes. */
export function useAutosave<T>(
  save: (value: T) => void,
  delay = 500,
  equal: (a: T, b: T) => boolean = byValue,
) {
  const pending = useRef<{ value: T } | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const saveRef = useRef(save);
  const equalRef = useRef(equal);
  saveRef.current = save;
  equalRef.current = equal;

  const flush = useCallback(() => {
    if (timer.current !== null) {
      clearTimeout(timer.current);
      timer.current = null;
    }
    const entry = pending.current;
    pending.current = null;
    if (entry) saveRef.current(entry.value);
  }, []);

  const schedule = useCallback(
    (value: T) => {
      if (pending.current && equalRef.current(pending.current.value, value)) return;
      pending.current = { value };
      if (timer.current !== null) clearTimeout(timer.current);
      timer.current = setTimeout(flush, delay);
    },
    [delay, flush],
  );

  // Commit whatever is pending when the owning view goes away.
  useEffect(() => () => flush(), [flush]);

  return { schedule, flush };
}
