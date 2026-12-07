// A checked backend call: the answer's shape is verified before anything is drawn from it, and a
// failure is a reason to show, never a throw while drawing.

import { reason } from "./util.js";

/** How a call ended: its checked value, or why not. */
export type Outcome<T> = { ok: true; value: T } | { ok: false; reason: string };

/** The part of a view `ask` needs: calling a handler of the plugin's backend. */
export type Caller = (handler: string, args?: Record<string, unknown>) => Promise<unknown>;

/**
 * Calls `handler` and checks the answer with `check` (null: wrong shape). Never rejects: a failed
 * call is `{ ok: false, reason }` with the call's own message, a wrong shape `reason: unreadable`.
 */
export async function askWith<T>(
  caller: Caller,
  handler: string,
  args: Record<string, unknown>,
  check: (v: unknown) => T | null,
  unreadable: string,
): Promise<Outcome<T>> {
  try {
    const value = check(await caller(handler, args));
    return value === null ? { ok: false, reason: unreadable } : { ok: true, value };
  } catch (e) {
    return { ok: false, reason: reason(e) };
  }
}
