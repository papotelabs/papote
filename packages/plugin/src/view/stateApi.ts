// What a view keeps across restarts: its own store (`viewState`) and the kept state over it
// (`keptState`, kept.ts), both on the worker's one view.

import type { ViewStateStore } from "../viewState.js";
import { workerView } from "./current.js";
import { createKeptState, type KeptState } from "./kept.js";

/**
 * The view's own small store, kept by Papote for its plugin in its workspace across restarts (a
 * sort, a collapsed group, a last filter): `get(key)`, `getAll(keys?)`, `set(key, value)` with
 * `null` removing it. Keys are 1 to 64 characters of `[A-Za-z0-9._-]`; a value is JSON of at most
 * 16 KiB; at most 200 keys and 256 KiB in all. Every view of the plugin in the workspace shares
 * it. See {@link View.state}.
 */
export const viewState: ViewStateStore = {
  get: <T>(key: string) => workerView().state.get<T>(key),
  getAll: (keys) => workerView().state.getAll(keys),
  set: (key, value) => workerView().state.set(key, value),
};

let kept: KeptState | null = null;

/**
 * The view's kept state on {@link viewState}, flushed at dispose: the same store at every call, so
 * each module of the view (a tab, its forms, its dialogs) declares its own fields at module level
 * and one `await keptState().load()` reads them all. How to use it is kept.ts's header.
 */
export function keptState(): KeptState {
  kept ??= createKeptState(workerView());
  return kept;
}
