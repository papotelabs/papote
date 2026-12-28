// The person's Compact (wiki: Agent protocol › Compaction), from the ⋯ menu, a list row's
// right-click menu and the header's: on their turn only, the model's view of the conversation
// shrinks to a summary (or the provider's own compaction, Claude Code's `/compact`). It is a
// model call, so it takes a while, and the conversation is held meanwhile; a message sent then is
// refused as busy. While it runs, `compacting(id)` draws a veil over the conversation's messages
// and composer (ui/dock/CompactingVeil.tsx), which counts the time since `compactingSince(id)` and
// which the person may lift to read (`veilLifted(id)`), the state chip of the list's row and of
// the header (Dock.tsx's StateChip), and holds the composer's Send (Composer.tsx). Its end takes
// the veil away and says nothing more: the "Compacted here" divider is its result. Only a failure
// gets a toast, since the veil that said it ran is gone by then. The server publishes nothing
// while a compaction runs, so one started from another window shows here only when it ends, as
// its divider.

import { createSignal } from "solid-js";
import { compactConversation, messageOf } from "./client";
import { cvt } from "./conversationStrings";
import { toasts } from "./toasts";

/** What signs the shell's own toasts. */
const FROM = cvt("toast.from");
const owner = {};

/** The compactions under way, by conversation: when each started (ms). */
const [started, setStarted] = createSignal<ReadonlyMap<string, number>>(new Map());
/** The conversations whose veil the person lifted, for the compaction under way only. */
const [lifted, setLifted] = createSignal<ReadonlySet<string>>(new Set());

/** Whether a compaction of conversation `id` started from this window is under way. */
export function compacting(id: string): boolean {
  return started().has(id);
}

/** When the compaction of conversation `id` under way started (ms); null: none runs. */
export function compactingSince(id: string): number | null {
  return started().get(id) ?? null;
}

/** Whether the person lifted the veil of conversation `id` to read while it is compacted. */
export function veilLifted(id: string): boolean {
  return lifted().has(id);
}

/** Lifts the veil of conversation `id` (`true`) or puts it back; nothing when no compaction of it runs. */
export function liftVeil(id: string, lift: boolean): void {
  if (!compacting(id) || veilLifted(id) === lift) return;
  setLifted((s) => {
    const next = new Set(s);
    if (lift) next.add(id);
    else next.delete(id);
    return next;
  });
}

/** A model to compact with, instead of the conversation's. */
export interface CompactModel {
  provider: string;
  model: string;
}

/**
 * Compacts conversation `id` with `model` (else its own). `compacting(id)` is true until it ends;
 * a failure is said in a toast, and never thrown.
 */
export async function runCompaction(id: string, model?: CompactModel): Promise<void> {
  if (compacting(id)) return;
  setStarted((m) => new Map(m).set(id, Date.now()));
  try {
    await compactConversation(id, model);
  } catch (error) {
    toasts.pushView(owner, `compact:${id}`, FROM, { text: cvt("compact.failed", { message: messageOf(error) }), tone: "danger", cause: messageOf(error) }, null);
  } finally {
    setStarted((m) => {
      const next = new Map(m);
      next.delete(id);
      return next;
    });
    // A veil lifted for this compaction covers the next one again.
    setLifted((s) => {
      if (!s.has(id)) return s;
      const next = new Set(s);
      next.delete(id);
      return next;
    });
  }
}
