// The turn-failed card's Stop and compact, for a conversation too long for its model: the core
// compacts only on the person's turn (it refuses while a card waits), so the card is first answered
// with Stop, and the compaction runs once the conversation has left `needs-you` and `working`. The
// card is gone by then (it settled), so the wait lives here, in a root of its own, not in the card.

import type { ConversationState } from "@bindings/ConversationState";
import type { ConversationSnapshot } from "@bindings/ConversationSnapshot";
import { createEffect, createRoot } from "solid-js";
import { topics } from "./client";
import { runCompaction } from "./conversationCompact";

/** How long the stopped turn may take to end before the compaction is given up (ms). */
export const SETTLE_TIMEOUT_MS = 30_000;

/** Whether the core takes a compaction of a conversation in `state`: not while a turn runs or a card waits. */
export function compactable(state: ConversationState | undefined): boolean {
  return state !== undefined && state !== "working" && state !== "needs-you" && state !== "interrupted" && state !== "ended";
}

export interface StopThenCompact {
  /** Answers the card with Stop; false when the answer was not taken. */
  stop: () => Promise<boolean>;
  /** The conversation's state, read in a tracking scope. */
  state: () => ConversationState | undefined;
  compact: () => Promise<void>;
  timeoutMs?: number;
}

/**
 * Stops, then compacts once `state()` allows it. Answers what happened: `compacted` (the
 * compaction ran; its failure is its own toast), `not-stopped` or `timed-out` (nothing compacted).
 */
export async function stopThenCompact(steps: StopThenCompact): Promise<"compacted" | "not-stopped" | "timed-out"> {
  if (!(await steps.stop())) return "not-stopped";
  const settled = await new Promise<boolean>((resolve) => {
    createRoot((dispose) => {
      const timer = setTimeout(() => { dispose(); resolve(false); }, steps.timeoutMs ?? SETTLE_TIMEOUT_MS);
      createEffect(() => {
        if (!compactable(steps.state())) return;
        clearTimeout(timer);
        dispose();
        resolve(true);
      });
    });
  });
  if (!settled) return "timed-out";
  await steps.compact();
  return "compacted";
}

/** Stop and compact for conversation `id`, `stop` answering its card: holds the conversation's topic while it waits. */
export async function stopAndCompact(id: string, stop: () => Promise<boolean>): Promise<void> {
  const held = topics.acquire<ConversationSnapshot>(`conversation/${id}`);
  try {
    await stopThenCompact({ stop, state: () => held.state.data?.conversation.state, compact: () => runCompaction(id) });
  } finally {
    held.release();
  }
}
