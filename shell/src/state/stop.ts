// Stopping a conversation's turn: `conversation.stop`. Its effect arrives as patches (the
// message `stopped`, pending cards `expired`, the conversation back to `your-turn`); the answer
// only says which run stopped, or `null` when none was running, which is not an error.

import type { ConversationState } from "@bindings/ConversationState";
import type { ConversationStopResult } from "@bindings/ConversationStopResult";
import { RpcFailure, codes } from "../api/rpc";

/** Stop shows while a turn runs, and while it waits on a card that stopping would expire (an interrupted turn's too). */
export function canStop(state: ConversationState): boolean {
  return state === "working" || state === "needs-you" || state === "interrupted";
}

export interface StopDeps {
  request: (conversation: string) => Promise<ConversationStopResult>;
  /** Waits before a retry; tests pass one that does not. */
  wait?: (ms: number) => Promise<void>;
}

/** Tries after a `busy` answer, before giving up with it. */
export const STOP_RETRY_MS = [200, 500, 1000];

/** Asks the backend to stop; retries a few times while it answers `busy` (-32003). */
export async function stopTurn(conversation: string, deps: StopDeps): Promise<ConversationStopResult> {
  const wait = deps.wait ?? ((ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms)));
  for (let attempt = 0; ; attempt++) {
    try {
      return await deps.request(conversation);
    } catch (error) {
      const delay = STOP_RETRY_MS[attempt];
      if (!(error instanceof RpcFailure) || error.code !== codes.busy || delay === undefined) throw error;
      await wait(delay);
    }
  }
}
