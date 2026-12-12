// A view's own small store (packages/plugin/src/viewState.ts): `state-get` and `state-set` read
// from what the worker posted (a worker is untrusted: every field checked again), then sent as
// `plugin.state.get` / `.set` with the view's own workspace and plugin (state/viewAsks.ts
// `viewStateDeps`), never names the view gave.

import { stateGetProblem, stateSetProblem } from "@papote/plugin";
import { VIEW_ACT_WORDS, ViewActRefusal } from "./viewActs";

/** What the store needs, bound to one view's workspace and plugin. */
export interface ViewStateDeps {
  /** `plugin.state.get`: the values kept, of `keys` or every one. */
  get: (keys: string[] | undefined) => Promise<Record<string, unknown>>;
  /** `plugin.state.set`; `null` removes the key. */
  set: (key: string, value: unknown) => Promise<void>;
}

/** A worker's `state-get` or `state-set` once read; `problem` is why it is refused when it did not read. */
export type ReadState =
  | { t: "state-get"; id: number; keys: string[] | undefined; problem: string | null }
  | { t: "state-set"; id: number; key: string; value: unknown; problem: string | null };

const isId = (id: unknown): id is number => typeof id === "number" && Number.isInteger(id);

/** Reads a `state-get` or a `state-set`; null for another message or one without an id to answer. */
export function parseState(data: Record<string, unknown>): ReadState | null {
  if (!isId(data.id)) return null;
  if (data.t === "state-get") {
    const problem = stateGetProblem(data.keys);
    return { t: "state-get", id: data.id, keys: problem === null && Array.isArray(data.keys) ? data.keys.map(String) : undefined, problem };
  }
  if (data.t === "state-set") {
    // A missing value is no JSON: refused, never sent as a removal.
    return { t: "state-set", id: data.id, key: String(data.key), value: data.value, problem: stateSetProblem(data.key, data.value) };
  }
  return null;
}

/** Answers a read message: `{ values }` for a get, null once set; a {@link ViewActRefusal} or the server's failure. */
export function answerState(message: ReadState, deps: ViewStateDeps | null): Promise<unknown> {
  if (message.problem !== null) return Promise.reject(new ViewActRefusal("invalid", message.problem));
  if (deps === null) return Promise.reject(new ViewActRefusal("no-workspace", VIEW_ACT_WORDS["no-workspace"]));
  if (message.t === "state-get") return deps.get(message.keys).then((values) => ({ values }));
  return deps.set(message.key, message.value).then(() => null);
}
