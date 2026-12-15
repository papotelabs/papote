// A view's side of `approveAutomation`, `runAutomation` and `revokeAutomation` (automation.ts):
// checked before they are sent, answered as a `call` is. The shell honours them only within the
// person's press and sends the server's method itself, with the view's own workspace and plugin.

import { automationProblem, type AutomationAct, type AutomationApproved, type AutomationRun, type AutomationState } from "../automation.js";
import type { WorkerMessage } from "../protocol.js";
import { CallError } from "./viewTypes.js";

export interface AutomationCalls {
  approve(key: string, hash: string): Promise<AutomationApproved>;
  run(key: string, hash: string): Promise<AutomationRun>;
  revoke(key: string): Promise<void>;
}

/** The answer's `state` when it has a key and a hash; the rest is the core's, checked by whoever reads it. */
function stateOf(answer: unknown, what: string): AutomationState {
  const state = typeof answer === "object" && answer !== null ? (answer as { state?: unknown }).state : undefined;
  const { key, hash } = (typeof state === "object" && state !== null ? state : {}) as { key?: unknown; hash?: unknown };
  if (typeof key !== "string" || typeof hash !== "string") throw new CallError("invalid", `${what}: the shell's answer held no state.`);
  return state as AutomationState;
}

/** `request` sends a message the shell answers with a `result` of its id, resolving with its value. */
export function createAutomationCalls(request: (make: (id: number) => WorkerMessage) => Promise<unknown>): AutomationCalls {
  const ask = (act: AutomationAct, key: string, hash?: string): Promise<unknown> => {
    const problem = automationProblem(act, key, hash);
    if (problem !== null) return Promise.reject(new CallError("invalid", problem));
    return request((id) => ({ t: "automation", id, act, key, ...(hash === undefined ? {} : { hash }) }));
  };
  return {
    approve: async (key, hash) => ({ state: stateOf(await ask("approve", key, hash), "approveAutomation") }),
    async run(key, hash) {
      const answer = await ask("run", key, hash);
      return { state: stateOf(answer, "runAutomation"), started: (answer as { started?: unknown }).started === true };
    },
    async revoke(key) {
      await ask("revoke", key);
    },
  };
}
