import { useCallback, useState } from "react";
import { onLogChunk, stopLogStream } from "../api";
import type { CommandOutput, LogChunk } from "../types";
import { useTauriEvents } from "./useTauriEvents";

const TAIL_CAP = 1000;

export interface LogTailState {
  lines: string[];
  /** Parallel sequence numbers, used to place late events in arrival order. */
  seqs: number[];
  seq: number;
  live: boolean;
}

/** Bounded live tails keyed by item id. `seq` keeps replayed or duplicated
 *  events from appending twice; `done` ends the Live badge without discarding
 *  the captured lines. */
export function useLogTail() {
  const [tails, setTails] = useState<Record<string, LogTailState>>({});

  const onChunk = useCallback((chunk: LogChunk) => {
    setTails((current) => {
      const previous = current[chunk.item_id] ?? { lines: [], seqs: [], seq: -1, live: true };
      if (chunk.done) {
        return {
          ...current,
          [chunk.item_id]: { ...previous, seq: chunk.seq, live: false },
        };
      }
      // Tauri preserves emission order, but two reader threads can still race
      // across a restart. Place each chunk by seq and ignore duplicates.
      if (previous.seqs.includes(chunk.seq)) return current;
      const lines = [...previous.lines];
      const seqs = [...previous.seqs];
      const at = seqs.findIndex((value) => value > chunk.seq);
      const index = at < 0 ? lines.length : at;
      lines.splice(index, 0, chunk.line);
      seqs.splice(index, 0, chunk.seq);
      if (lines.length > TAIL_CAP) {
        lines.splice(0, lines.length - TAIL_CAP);
        seqs.splice(0, seqs.length - TAIL_CAP);
      }
      return {
        ...current,
        [chunk.item_id]: { lines, seqs, seq: Math.max(previous.seq, chunk.seq), live: true },
      };
    });
  }, []);

  useTauriEvents(() => [onLogChunk(onChunk)]);

  const clear = useCallback((itemId: string) => {
    setTails((current) => {
      if (!current[itemId]) return current;
      const next = { ...current };
      delete next[itemId];
      return next;
    });
  }, []);

  const stop = useCallback(
    async (itemId: string) => {
      try {
        await stopLogStream(itemId);
      } catch {
        // The stream may already have finished; clearing locally is harmless.
      }
      setTails((current) => {
        if (!current[itemId]) return current;
        return { ...current, [itemId]: { ...current[itemId], live: false } };
      });
    },
    [],
  );

  /** A snapshot from a non-streaming action is the fallback tail. A live tail
   *  always wins so a late-arriving result cannot overwrite streamed lines. */
  const adoptSnapshot = useCallback((itemId: string, output: CommandOutput) => {
    setTails((current) => {
      if (current[itemId]?.lines.length) return current;
      return {
        ...current,
        [itemId]: {
          lines: [...output.lines],
          seqs: output.lines.map((_, index) => index),
          seq: -1,
          live: false,
        },
      };
    });
  }, []);

  return { tails, clear, stop, adoptSnapshot, onChunk };
}
