// Where the window stands in its own history, for the top bar's Back and Forward (wiki: App
// shell and workspace, "Back and Forward"). The History API says neither, so each entry the
// router makes carries its position in `history.state` (`papoteStep`), and the furthest position
// reached since the last push is kept for the tab in sessionStorage, so a reload keeps both.
// Back is possible above position 0, the first entry of this app in the tab; Forward below the
// furthest. Pure, so it is tested without a page; state/router.ts wires it to the window.

/** The key of the position in an entry's state. */
const STEP_KEY = "papoteStep";

/** Where the window stands: its entry's position, and the furthest one ahead of it. */
export interface Steps {
  index: number;
  top: number;
}

/** The position an entry's state carries; null when it carries none (an entry the router did not make). */
export function stepOf(state: unknown): number | null {
  if (typeof state !== "object" || state === null) return null;
  const n = (state as Record<string, unknown>)[STEP_KEY];
  return typeof n === "number" && Number.isSafeInteger(n) && n >= 0 ? n : null;
}

/** An entry's state carrying `index`, keeping what else the state held. */
export function stateWith(state: unknown, index: number): Record<string, unknown> {
  const base = typeof state === "object" && state !== null ? (state as Record<string, unknown>) : {};
  return { ...base, [STEP_KEY]: index };
}

/**
 * At load: a reload, or a return from another site, finds its position in the entry and the
 * furthest in the tab's storage; a first load stands at 0 with nothing ahead.
 */
export function stepsAtLoad(state: unknown, storedTop: number | null): Steps {
  const index = stepOf(state);
  if (index === null) return { index: 0, top: 0 };
  return { index, top: Math.max(index, storedTop ?? index) };
}

/** A push: one step ahead, and what was ahead is gone. */
export function stepsAfterPush(s: Steps): Steps {
  return { index: s.index + 1, top: s.index + 1 };
}

/**
 * A `popstate`: the entry's own position. An entry without one was pushed behind the router's
 * back (a `#fragment` link): taken as a push, whose position the caller writes into it.
 */
export function stepsAfterPop(s: Steps, state: unknown): { steps: Steps; unmarked: boolean } {
  const index = stepOf(state);
  if (index === null) return { steps: stepsAfterPush(s), unmarked: true };
  return { steps: { index, top: Math.max(s.top, index) }, unmarked: false };
}

export function canGoBack(s: Steps): boolean {
  return s.index > 0;
}

export function canGoForward(s: Steps): boolean {
  return s.index < s.top;
}

/** Reads the stored furthest position, null when absent or not a position. */
export function parseTop(raw: string | null): number | null {
  if (raw === null || !/^\d{1,9}$/.test(raw)) return null;
  return Number(raw);
}
