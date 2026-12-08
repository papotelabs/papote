// Small helpers every view copied: shape guards, paths, debounce, text for the screen, the link to
// a file at a line.

import { workspaceLink } from "../links.js";

/** A plain object (not null, not an array): the first check of anything read from JSON. */
export function isObject(v: unknown): v is Record<string, unknown> {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}

/** The message of a thrown value: an `Error`'s own, else the value as text. Also `errorMessage`. */
export function reason(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** Alias of {@link reason}, for the call sites that read better with this name. */
export const errorMessage = reason;

/** The folder of `path` (`""` at the top); paths are `/`-separated. */
export function dirOf(path: string): string {
  const i = path.lastIndexOf("/");
  return i < 0 ? "" : path.slice(0, i);
}

/** The last segment of `path`. */
export function nameOf(path: string): string {
  return path.slice(path.lastIndexOf("/") + 1);
}

/** A path's file name and its folder (`""` at the top). */
export function splitPath(path: string): { name: string; dir: string } {
  return { name: nameOf(path), dir: dirOf(path) };
}

/** `path` as address segments (`a//b/` is `["a", "b"]`). */
export function segmentsOf(path: string): string[] {
  return path.split("/").filter((s) => s !== "");
}

/** The `workspaceLink` to a file of the workspace (`path` relative, `/`-separated), at `line` when given. */
export function fileLink(path: string, line?: number): string {
  const query = line !== undefined && Number.isFinite(line) && line > 0 ? { line: String(Math.floor(line)) } : undefined;
  return workspaceLink(["files", ...segmentsOf(path)], query);
}

/** What {@link debounce} returns: call it as the original; `cancel` drops a call waiting, `flush` runs it now. */
export interface Debounced<A extends unknown[]> {
  (...args: A): void;
  cancel(): void;
  flush(): void;
}

interface Timers {
  set(fn: () => void, ms: number): unknown;
  clear(handle: unknown): void;
}

const REAL_TIMERS: Timers = {
  set: (f, m) => setTimeout(f, m),
  clear: (h) => { clearTimeout(h as ReturnType<typeof setTimeout>); },
};

/**
 * Runs `fn` with the arguments of the last call, `ms` after the last call. `timers` is for tests.
 */
export function debounce<A extends unknown[]>(
  fn: (...args: A) => void,
  ms: number,
  timers: Timers = REAL_TIMERS,
): Debounced<A> {
  let handle: unknown = null;
  let pending: A | null = null;
  const run = () => {
    handle = null;
    const args = pending;
    pending = null;
    if (args) fn(...args);
  };
  const debounced = ((...args: A) => {
    pending = args;
    if (handle !== null) timers.clear(handle);
    handle = timers.set(run, ms);
  }) as Debounced<A>;
  debounced.cancel = () => {
    if (handle !== null) timers.clear(handle);
    handle = null;
    pending = null;
  };
  debounced.flush = () => {
    if (handle === null) return;
    timers.clear(handle);
    run();
  };
  return debounced;
}

// C0 and C1 controls but tab, the bidirectional overrides and isolates, the zero-width and BOM marks.
// eslint-disable-next-line no-control-regex -- the point is to match the controls
const UNSAFE = /[\u0000-\u0008\u000a-\u001f\u007f-\u009f\u061c\u200b-\u200f\u2028-\u202e\u2066-\u2069\ufeff]/g;

/** Text for the screen: control and bidirectional characters (a name that reads backwards, a cursor move) become a space. */
export function plain(text: string): string {
  return text.replaceAll(UNSAFE, " ");
}
