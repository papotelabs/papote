// What each kind of the header search found for the text on screen, and what its chip says: a
// count, "…" while it is still searched, nothing (and dimmed) when nothing was found or it could
// not search. A remote source's state counts only when it was asked this very text; what an
// earlier ask of that text found stays while it is asked again, and when that ask fails. Pure.

import type { SourceState } from "./paletteSearch";
import type { Hit, Kind, KindResults } from "./searchHits";

/** Rows Papote finds itself (commands, Settings pages): ready at once. */
export function localKind(kind: string, hits: Hit[]): KindResults {
  return { kind, status: "ready", hits, total: hits.filter((h) => !h.secondary).length };
}

/**
 * A remote source's rows for `query`: offline while not connected; idle when it was not asked
 * this text (narrowed to another kind); nothing to wait for on an empty field. Waiting, given up
 * on or failed, it keeps the rows an earlier ask of the same text found.
 */
export function remoteKind<A>(
  kind: string,
  state: SourceState<A> | undefined,
  query: string,
  connected: boolean,
  read: (answer: A) => { hits: Hit[]; total: number; partial?: boolean },
): KindResults {
  const q = query.trim();
  const none = (status: KindResults["status"]): KindResults => ({ kind, status, hits: [], total: 0 });
  if (q === "") return none("ready");
  if (!connected) return none("offline");
  if (state?.text !== q) return none("idle");
  const status = state.status === "answered" ? (state.answer === null ? "failed" : "ready") : state.status;
  return state.answer === null ? none(status) : { kind, status, ...read(state.answer) };
}

export interface ChipCount {
  /** The count to show; null for none. */
  count: number | null;
  /** The count is only a lower bound (a kind's search stopped before it read everything): "252+". */
  atLeast: boolean;
  /** Still searched: "…". */
  waiting: boolean;
  /** Nothing to go to: drawn dimmed, with no count. */
  empty: boolean;
  /** It did not answer (`timeout`) or could not search (`failed`), and holds nothing for the text. */
  missing: "timeout" | "failed" | null;
}

const NOTHING: ChipCount = { count: null, atLeast: false, waiting: false, empty: false, missing: null };

export function chipCount(r: KindResults | undefined, query: string): ChipCount {
  if (query.trim() === "" || r === undefined || r.status === "idle") return NOTHING;
  const held = r.total > 0 ? r.total : null;
  const atLeast = held !== null && r.partial === true;
  if (r.status === "waiting") return { ...NOTHING, count: held, atLeast, waiting: true };
  if (held !== null) return { ...NOTHING, count: held, atLeast };
  const missing = r.status === "timeout" || r.status === "failed" ? r.status : null;
  return { ...NOTHING, empty: true, missing };
}

/** All's chip: the counts found so far, "…" after them while a kind is still searched. */
export function allCount(kinds: readonly Kind[], results: ReadonlyMap<string, KindResults>, query: string): ChipCount {
  if (query.trim() === "") return NOTHING;
  let count = 0;
  let waiting = false;
  let atLeast = false;
  for (const k of kinds) {
    const r = results.get(k.id);
    if (r === undefined || r.status === "idle" || r.status === "offline") continue;
    count += r.total;
    if (r.status === "waiting") waiting = true;
    // One kind's count a lower bound makes the sum one.
    if (r.partial === true && r.total > 0) atLeast = true;
  }
  return { ...NOTHING, count, atLeast, waiting };
}

/** The kinds in `status` (still searched, given up on, failed), in chip order. */
export function kindsIn(kinds: readonly Kind[], results: ReadonlyMap<string, KindResults>, status: KindResults["status"]): Kind[] {
  return kinds.filter((k) => results.get(k.id)?.status === status);
}
