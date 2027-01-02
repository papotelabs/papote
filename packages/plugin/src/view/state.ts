// A view's side of `viewState` (viewState.ts): checked before anything is sent, answered as a
// `call` is. A value goes as its JSON (what a later `get` reads back), never as a structured clone.

import type { WorkerMessage } from "../protocol.js";
import { isViewStateKey, stateGetProblem, stateJson, stateSetProblem, type ViewStateStore } from "../viewState.js";
import { CallError } from "./viewTypes.js";

/** The `values` of a `state-get` answer; anything else is no answer the view can read. */
function valuesOf(answer: unknown): Record<string, unknown> {
  const values = typeof answer === "object" && answer !== null ? (answer as { values?: unknown }).values : undefined;
  if (typeof values !== "object" || values === null || Array.isArray(values)) throw new CallError("invalid", "viewState: the shell's answer held no values.");
  return { ...(values as Record<string, unknown>) };
}

/**
 * `request` sends a message the shell answers with a `result` of its id, resolving with its value;
 * with `last`, a `set` made once the view is disposed (a flush in `onDispose`) still goes, unanswered.
 */
export function createViewState(request: (make: (id: number) => WorkerMessage, last?: boolean) => Promise<unknown>): ViewStateStore {
  const read = async (keys?: readonly string[]) => {
    const problem = stateGetProblem(keys);
    if (problem !== null) throw new CallError("invalid", problem);
    return valuesOf(await request((id) => ({ t: "state-get", id, ...(keys === undefined ? {} : { keys: [...keys] }) })));
  };
  return {
    async get<T>(key: string) {
      if (!isViewStateKey(key)) throw new CallError("invalid", stateGetProblem([key]) ?? "viewState.get: bad key.");
      return (await read([key]))[key] as T | undefined;
    },
    getAll: (keys) => read(keys),
    async set(key, value) {
      const problem = stateSetProblem(key, value);
      if (problem !== null) throw new CallError("invalid", problem);
      await request((id) => ({ t: "state-set", id, key, value: JSON.parse(stateJson(value) ?? "null") as unknown }), true);
    },
  };
}
