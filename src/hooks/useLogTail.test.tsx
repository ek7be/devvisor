import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { LogChunk } from "../types";

const mocks = vi.hoisted(() => ({
  handler: null as ((chunk: LogChunk) => void) | null,
  stop: vi.fn(async () => ({ ok: true, message: "", data: null })),
}));

vi.mock("../api", () => ({
  onLogChunk: (handler: (chunk: LogChunk) => void) => {
    mocks.handler = handler;
    return Promise.resolve(() => {});
  },
  stopLogStream: mocks.stop,
}));

import { useLogTail } from "./useLogTail";

const chunk = (overrides: Partial<LogChunk> = {}): LogChunk => ({
  item_id: "server:1:3000",
  action_id: "logs",
  line: "a line",
  seq: 0,
  done: false,
  ...overrides,
});

describe("live log tail", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.handler = null;
  });

  it("orders by seq, ignores duplicates and ends on done", async () => {
    const { result } = renderHook(() => useLogTail());
    await waitFor(() => expect(mocks.handler).not.toBeNull());
    const emit = (next: LogChunk) => act(() => mocks.handler!(next));
    emit(chunk({ seq: 1, line: "second" }));
    emit(chunk({ seq: 0, line: "first" }));
    emit(chunk({ seq: 0, line: "duplicate" }));
    emit(chunk({ seq: 2, line: "", done: true }));
    const tail = result.current.tails["server:1:3000"]!;
    expect(tail.lines).toEqual(["first", "second"]);
    expect(tail.seqs).toEqual([0, 1]);
    expect(tail.seq).toBe(2);
    expect(tail.live).toBe(false);
  });

  it("bounds a chatty stream to 1000 lines", async () => {
    const { result } = renderHook(() => useLogTail());
    await waitFor(() => expect(mocks.handler).not.toBeNull());
    act(() => {
      for (let seq = 0; seq < 1005; seq += 1) {
        mocks.handler!(chunk({ seq, line: `line ${seq}` }));
      }
    });
    const tail = result.current.tails["server:1:3000"]!;
    expect(tail.lines).toHaveLength(1000);
    expect(tail.lines[0]).toBe("line 5");
  });

  it("stop clears the live flag and notifies the backend", async () => {
    const { result } = renderHook(() => useLogTail());
    await waitFor(() => expect(mocks.handler).not.toBeNull());
    act(() => mocks.handler!(chunk({ seq: 0 })));
    expect(result.current.tails["server:1:3000"]!.live).toBe(true);
    await act(async () => result.current.stop("server:1:3000"));
    expect(mocks.stop).toHaveBeenCalledWith("server:1:3000");
    expect(result.current.tails["server:1:3000"]!.live).toBe(false);
    act(() => result.current.clear("server:1:3000"));
    expect(result.current.tails["server:1:3000"]).toBeUndefined();
  });
});
