// The strip's order (wiki: Terminal plugin, The Terminal tab; What happens to a session): the
// session ids left to right, kept by the backend in its layout (`layout` reads it, `order` sets
// it). Sessions the order does not name (an agent's, one listed for the first time) go at the end
// in the core's order, oldest first; ids no longer listed drop out. Pure: no view, no calls.
//
// An agent's session (decision 23, 2026-12-05) has no place in the order until the person moves
// it: it stays at the end, in opening order, after every tab of the order. Once moved, it is in the
// order and the layout, like the person's, and keeps its place after a reload ({@link settle},
// {@link afterMove}).

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);

/** The session ids of a `layout` answer, in its order; `null` when it is not one. */
export function layoutOrder(answer: unknown): string[] | null {
  if (!isObject(answer) || !Array.isArray(answer.tabs)) return null;
  const out: string[] = [];
  for (const tab of answer.tabs) {
    if (isObject(tab) && typeof tab.session === "string" && tab.session !== "" && !out.includes(tab.session)) out.push(tab.session);
  }
  return out;
}

/** `listed` in the strip's order: those `order` names in its order, then the others in theirs. */
export function arrange<T extends { id: string }>(listed: readonly T[], order: readonly string[]): T[] {
  const rank = new Map(order.map((id, i) => [id, i]));
  const known = listed.filter((s) => rank.has(s.id)).sort((a, b) => (rank.get(a.id) as number) - (rank.get(b.id) as number));
  return [...known, ...listed.filter((s) => !rank.has(s.id))];
}

/** `order` with `id` moved to index `to` of the result (as `ui-tabs`' `reorder` gives it), clamped. */
export function moveTo(order: readonly string[], id: string, to: number): string[] {
  const from = order.indexOf(id);
  if (from < 0) return [...order];
  const rest = order.filter((k) => k !== id);
  const at = Math.min(Math.max(Math.trunc(to), 0), rest.length);
  return [...rest.slice(0, at), id, ...rest.slice(at)];
}

/** `order` with `id` one place left (`-1`) or right (`1`); unchanged at the end it would leave. */
export function step(order: readonly string[], id: string, by: -1 | 1): string[] {
  const from = order.indexOf(id);
  return from < 0 ? [...order] : moveTo(order, id, from + by);
}

/** `order` with `id` (a new session) just after `after`, or at the end when `after` is not in it. */
export function placeAfter(order: readonly string[], id: string, after: string): string[] {
  const rest = order.filter((k) => k !== id);
  const at = rest.indexOf(after);
  return at < 0 ? [...rest, id] : [...rest.slice(0, at + 1), id, ...rest.slice(at + 1)];
}

/**
 * The strip for `listed` (the core's sessions, oldest first, then the restored tabs) and the order
 * that names its placed tabs: `order`'s, then each session of the person's it does not name yet (a
 * new one), then the agents' sessions it does not name, in opening order. Ids no longer listed drop
 * out of the order.
 */
export function settle<T extends { id: string; agent: boolean }>(listed: readonly T[], order: readonly string[]): { sessions: T[]; order: string[] } {
  const named = new Set(order);
  const next = [...order, ...listed.filter((s) => !s.agent && !named.has(s.id)).map((s) => s.id)];
  const live = new Set(listed.map((s) => s.id));
  return { sessions: arrange(listed, next), order: next.filter((id) => live.has(id)) };
}

/**
 * The order after the person moved `moved`, `strip` being the strip's ids as they now stand: the
 * strip up to the last placed tab, `moved` counted as placed. An agent's tab the move left before
 * a placed one is placed too, where it now stands; those after stay unplaced, at the end.
 */
export function afterMove(strip: readonly string[], order: readonly string[], moved: string): string[] {
  const placed = new Set([...order, moved]);
  let last = -1;
  strip.forEach((id, i) => { if (placed.has(id)) last = i; });
  return strip.slice(0, last + 1);
}

/** Two orders are the same. */
export function sameOrder(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((id, i) => b[i] === id);
}
