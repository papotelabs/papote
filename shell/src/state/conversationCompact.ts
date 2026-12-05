// The person's Compact (wiki: Agent protocol › Compaction), from the ⋯ menu, a list row's
// right-click menu and the header's: on their turn only, the model's view of the conversation
// shrinks to a summary (or the provider's own compaction, Claude Code's `/compact`). It is a
// model call, so it takes a while: a toast says it runs, then how it ended. The conversation is
// held meanwhile; a message sent then is refused as busy.

import { createSignal } from "solid-js";
import { compactConversation, messageOf } from "./client";
import { toasts } from "./toasts";

/** What signs the shell's own toasts. */
const FROM = "Papote";
const owner = {};

const [busy, setBusy] = createSignal<ReadonlySet<string>>(new Set());

/** Whether a compaction of conversation `id` started from this window is under way. */
export function compacting(id: string): boolean {
  return busy().has(id);
}

/** A model to compact with, instead of the conversation's. */
export interface CompactModel {
  provider: string;
  model: string;
}

/** Compacts conversation `id` with `model` (else its own), saying how it went in a toast. */
export async function compactWithToast(id: string, model?: CompactModel): Promise<void> {
  if (compacting(id)) return;
  setBusy((s) => new Set(s).add(id));
  const key = `compact:${id}`;
  toasts.pushView(owner, key, FROM, { text: "Compacting the conversation…" }, null);
  try {
    await compactConversation(id, model);
    toasts.pushView(owner, key, FROM, { text: "Conversation compacted: the next message starts from its summary." }, null);
  } catch (error) {
    toasts.pushView(owner, key, FROM, { text: `The conversation could not be compacted: ${messageOf(error)}`, tone: "danger" }, null);
  } finally {
    setBusy((s) => {
      const next = new Set(s);
      next.delete(id);
      return next;
    });
  }
}
