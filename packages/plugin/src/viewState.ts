// A view's own small store (wiki: Plugin runtime): JSON values by key, kept by Papote for the
// view's plugin in the view's workspace (`plugin.state.get` / `plugin.state.set`), so a tab
// remembers its sort, a collapsed group or a last filter across restarts. Shared by the SDK, which
// checks before it sends, and the shell, which checks again (a worker is untrusted) and fills in
// the view's own workspace and plugin: a view never names them. The core keeps the last word on
// the limits (at most 200 keys and 256 KiB in all per plugin and workspace).

/** The longest key, in characters, of `[A-Za-z0-9._-]`. */
export const VIEW_STATE_KEY_MAX = 64;
/** The largest value, in bytes of its compact JSON. */
export const VIEW_STATE_VALUE_MAX_BYTES = 16 * 1024;
/** At most this many keys a plugin keeps in a workspace, and a `getAll` asks for. */
export const VIEW_STATE_KEYS_MAX = 200;

/** What `viewState` offers a view. */
export interface ViewStateStore {
  /** The value kept under `key`, or `undefined` when none is. Not checked: check its shape before use. */
  get<T = unknown>(key: string): Promise<T | undefined>;
  /** Every value kept, or only those of `keys` (at most 200), by key; a key with none is absent. */
  getAll(keys?: readonly string[]): Promise<Record<string, unknown>>;
  /** Keeps `value` (any JSON, at most 16 KiB written compactly) under `key`; `null` removes it. */
  set(key: string, value: unknown): Promise<void>;
}

/** The view asks for its kept values; answered by a `result` of `id` whose value is `{ values }`. */
export interface StateGetMessage {
  t: "state-get";
  id: number;
  keys?: string[];
}

/** The view keeps (or with `null` removes) one value; answered by a `result` of `id`. */
export interface StateSetMessage {
  t: "state-set";
  id: number;
  key: string;
  value: unknown;
}

const KEY = /^[A-Za-z0-9._-]+$/;

/** Whether `key` is a key the core keeps: 1 to 64 characters of `[A-Za-z0-9._-]`. */
export function isViewStateKey(key: unknown): key is string {
  return typeof key === "string" && key.length >= 1 && key.length <= VIEW_STATE_KEY_MAX && KEY.test(key);
}

const keyWords = (what: string) => `${what} must be 1 to ${VIEW_STATE_KEY_MAX} characters of letters, digits, '.', '_' and '-'.`;

/** Why `keys` cannot be asked for; null when it can (absent: every key). */
export function stateGetProblem(keys: unknown): string | null {
  if (keys === undefined) return null;
  if (!Array.isArray(keys) || keys.length > VIEW_STATE_KEYS_MAX) return `viewState.getAll: \`keys\` must be a list of at most ${VIEW_STATE_KEYS_MAX} keys.`;
  return keys.every(isViewStateKey) ? null : keyWords("viewState: each key");
}

/** The value as compact JSON, or null when it is no JSON (`undefined`, a function, a cycle, a BigInt). */
export function stateJson(value: unknown): string | null {
  try {
    const json: unknown = JSON.stringify(value);
    return typeof json === "string" ? json : null;
  } catch {
    return null;
  }
}

/** Why `value` cannot be kept under `key`; null when it can. */
export function stateSetProblem(key: unknown, value: unknown): string | null {
  if (!isViewStateKey(key)) return keyWords("viewState.set: `key`");
  const json = stateJson(value);
  if (json === null) return "viewState.set: `value` must be JSON (null removes the key).";
  if (new TextEncoder().encode(json).length > VIEW_STATE_VALUE_MAX_BYTES) return `viewState.set: \`value\` is over ${VIEW_STATE_VALUE_MAX_BYTES} bytes of JSON.`;
  return null;
}
