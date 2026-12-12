// A view's side of `proposeConversation`, `notify` and `onTurnEnd` (viewAsks.ts): checked before
// they are sent, answered as a `call` is. The shell hears of the turn handlers only that there are
// some (`watch-turns`), so it relays `turn-ended` to this view alone while one is listed.

import { isTurnOutcome, notifyProblem, proposeProblem, type NotifyOptions, type ProposeOptions, type ProposeResult, type TurnEnd } from "../viewAsks.js";
import type { WorkerMessage } from "../protocol.js";
import { CallError } from "./viewTypes.js";

export interface AsksDeps {
  /** Sends a message the shell answers with a `result` of its id; resolves with its value. */
  request: (make: (id: number) => WorkerMessage) => Promise<unknown>;
  post: (message: WorkerMessage) => void;
  /** Runs author code; a throw or a rejection fails the view. */
  guard: (fn: () => unknown) => void;
}

export interface Asks {
  propose(options: ProposeOptions): Promise<ProposeResult>;
  notify(options: NotifyOptions): Promise<void>;
  onTurnEnd(handler: (end: TurnEnd) => unknown): () => void;
  /** A `turn-ended` from the shell, for the handlers listed now. */
  turnEnded(data: Record<string, unknown>): void;
}

export function createAsks(deps: AsksDeps): Asks {
  const turnHandlers = new Set<{ fn: (end: TurnEnd) => unknown }>();
  return {
    async propose(options) {
      const problem = proposeProblem(options);
      if (problem !== null) throw new CallError("invalid", problem);
      const { agent, task, title, workingFolder } = options;
      const value = await deps.request((id) => ({
        t: "propose",
        id,
        agent,
        task,
        ...(title === undefined ? {} : { title }),
        ...(workingFolder === undefined ? {} : { workingFolder }),
      }));
      const conversation = typeof value === "object" && value !== null ? (value as { conversation?: unknown }).conversation : undefined;
      if (typeof conversation !== "string") throw new CallError("invalid", "proposeConversation: the shell's answer named no conversation.");
      return { conversation };
    },

    async notify(options) {
      const problem = notifyProblem(options);
      if (problem !== null) throw new CallError("invalid", problem);
      const { title, body, action } = options;
      await deps.request((id) => ({
        t: "notify",
        id,
        title,
        ...(body === undefined ? {} : { body }),
        ...(action === undefined ? {} : { action: { label: action.label, route: action.route } }),
      }));
    },

    onTurnEnd(fn) {
      // Its own entry: one function listed twice is called twice, and each removal takes one.
      const entry = { fn };
      turnHandlers.add(entry);
      if (turnHandlers.size === 1) deps.post({ t: "watch-turns", on: true });
      return () => {
        if (!turnHandlers.delete(entry)) return;
        if (turnHandlers.size === 0) deps.post({ t: "watch-turns", on: false });
      };
    },

    turnEnded(data) {
      const { conversation, outcome } = data;
      if (typeof conversation !== "string" || !isTurnOutcome(outcome)) return;
      for (const entry of new Set(turnHandlers)) deps.guard(() => entry.fn({ conversation, outcome }));
    },
  };
}
