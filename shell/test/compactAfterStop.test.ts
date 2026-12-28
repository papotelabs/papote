// The turn-failed card's Stop and compact (state/compactAfterStop.ts): Stop first, then the
// compaction once the conversation is on the person's turn, never while a card waits.

import type { ConversationState } from "@bindings/ConversationState";
import { createSignal } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";

const held = vi.hoisted(() => ({ release: vi.fn(), topic: "" }));
vi.mock("../src/state/client", () => ({
  topics: {
    acquire: (topic: string) => {
      held.topic = topic;
      return { state: { data: { conversation: { state: "your-turn" } } }, release: held.release };
    },
  },
}));
const runCompaction = vi.hoisted(() => vi.fn<(id: string) => Promise<void>>(() => Promise.resolve()));
vi.mock("../src/state/conversationCompact", () => ({ runCompaction }));

import { compactable, stopAndCompact, stopThenCompact } from "../src/state/compactAfterStop";

afterEach(() => { vi.useRealTimers(); });

describe("when a conversation takes a compaction", () => {
  it("only on the person's turn or done, never while a turn runs, a card waits or it has ended", () => {
    expect(compactable("your-turn")).toBe(true);
    expect(compactable("done")).toBe(true);
    expect(compactable("needs-you")).toBe(false);
    expect(compactable("working")).toBe(false);
    expect(compactable("ended")).toBe(false);
    expect(compactable(undefined)).toBe(false);
  });
});

describe("stop then compact", () => {
  it("compacts only once the stopped turn has left the card waiting", async () => {
    const [state, setState] = createSignal<ConversationState>("needs-you");
    const compact = vi.fn(() => Promise.resolve());
    const done = stopThenCompact({ stop: () => Promise.resolve(true), state, compact });
    await Promise.resolve();
    await Promise.resolve();
    expect(compact).not.toHaveBeenCalled();
    setState("your-turn");
    await expect(done).resolves.toBe("compacted");
    expect(compact).toHaveBeenCalledTimes(1);
  });

  it("compacts at once when the turn already ended", async () => {
    const compact = vi.fn(() => Promise.resolve());
    await expect(stopThenCompact({ stop: () => Promise.resolve(true), state: () => "your-turn", compact })).resolves.toBe("compacted");
    expect(compact).toHaveBeenCalledTimes(1);
  });

  it("compacts nothing when Stop was not taken", async () => {
    const compact = vi.fn(() => Promise.resolve());
    await expect(stopThenCompact({ stop: () => Promise.resolve(false), state: () => "your-turn", compact })).resolves.toBe("not-stopped");
    expect(compact).not.toHaveBeenCalled();
  });

  it("holds the conversation's topic while it waits, compacts it, then lets the topic go", async () => {
    const stop = vi.fn(() => Promise.resolve(true));
    await stopAndCompact("c_1", stop);
    expect(stop).toHaveBeenCalledTimes(1);
    expect(held.topic).toBe("conversation/c_1");
    expect(runCompaction).toHaveBeenCalledWith("c_1");
    expect(held.release).toHaveBeenCalledTimes(1);
  });

  it("gives up when the turn never settles", async () => {
    vi.useFakeTimers();
    const compact = vi.fn(() => Promise.resolve());
    const done = stopThenCompact({ stop: () => Promise.resolve(true), state: () => "needs-you", compact, timeoutMs: 1000 });
    await vi.advanceTimersByTimeAsync(1000);
    await expect(done).resolves.toBe("timed-out");
    expect(compact).not.toHaveBeenCalled();
  });
});
