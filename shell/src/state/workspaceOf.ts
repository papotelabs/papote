// The `/c/<id>` entry address: which workspace a conversation is in, read from its topic. The
// subscription is held until the answer comes, and no longer once the caller gives up.

import type { ConversationSnapshot } from "@bindings/ConversationSnapshot";
import { createEffect, createRoot } from "solid-js";
import type { TopicHandle } from "../api/topics";

/** What it needs of the subscriptions. */
export interface TopicSource {
  acquire<T>(topic: string): TopicHandle<T>;
}

/** The topic failed: the server's words and its code (`codes.notFound`: there is no such conversation). */
export class TopicFailure extends Error {
  override name = "TopicFailure";
  readonly code: number | null;
  constructor(message: string, code: number | null) {
    super(message);
    this.code = code;
  }
}

/**
 * The conversation's workspace slug, or null for one outside any workspace. Rejects with a
 * `TopicFailure` when the topic fails, and with `signal`'s reason when the caller aborts, which
 * releases the topic at once.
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
        if (s.status === "error") reject(new TopicFailure(s.error ?? "No such conversation.", s.errorCode));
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
