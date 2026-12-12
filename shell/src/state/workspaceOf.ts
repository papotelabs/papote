// The `/c/<id>` entry address: which workspace a conversation is in, read from its topic. The
// subscription is held until the answer comes, and no longer once the caller gives up.

import type { ConversationSnapshot } from "@bindings/ConversationSnapshot";
import { createEffect, createRoot } from "solid-js";
import type { TopicHandle } from "../api/topics";

/** What it needs of the subscriptions. */
export interface TopicSource {
  acquire<T>(topic: string): TopicHandle<T>;
}

/**
 * The conversation's workspace slug, or null for one outside any workspace. Rejects when the
 * topic fails, and with `signal`'s reason when the caller aborts, which releases the topic at once.
 */
export function findWorkspaceOf(topics: TopicSource, conversation: string, signal?: AbortSignal): Promise<string | null> {
  if (signal?.aborted) return Promise.reject(abortError(signal));
  const handle = topics.acquire<ConversationSnapshot>(`conversation/${conversation}`);
  return new Promise<string | null>((resolve, reject) => {
    createRoot((dispose) => {
      let done = false;
      const finish = () => {
        if (done) return;
        done = true;
        signal?.removeEventListener("abort", abort);
        dispose();
        handle.release();
      };
      const abort = () => {
        finish();
        if (signal) reject(abortError(signal));
      };
      signal?.addEventListener("abort", abort);
      createEffect(() => {
        const s = handle.state;
        const conv = s.data?.conversation;
        if (s.status === "error") reject(new Error(s.error ?? "No such conversation."));
        else if (s.status === "ready" && conv !== undefined) resolve(conv.workspace);
        else return;
        finish();
      });
    });
  });
}

/** The signal's reason (an AbortError by default), as an Error. */
function abortError(signal: AbortSignal): Error {
  const reason: unknown = signal.reason;
  return reason instanceof Error ? reason : new DOMException("The answer is no longer wanted.", "AbortError");
}
