// What each kind of the header search found for the text on screen, and what its chip says: a
// count, "…" while it is still searched, nothing (and dimmed) when nothing was found or it could
// not search. A remote source's state counts only when it was asked this very text. Pure.

import type { SourceState } from "./paletteSearch";
import type { Hit, Kind, KindResults } from "./searchHits";

/** Rows Papote finds itself (commands, Settings pages): ready at once. */
export function localKind(kind: string, hits: Hit[]): KindResults {
  return { kind, status: "ready", hits, total: hits.filter((h) => !h.secondary).length };
}

/**
 * A remote source's rows for `query`: offline while not connected; idle when it was not asked
 * this text (narrowed to another kind); nothing to wait for on an empty field.
 */
export function remoteKind<A>(
  kind: string,
  state: SourceState<A> | undefined,
  query: string,
  connected: boolean,
  read: (answer: A) => { hits: Hit[]; total: number },
): KindResults {
  const q = query.trim();
  const none = (status: KindResults["status"]): KindResults => ({ kind, status, hits: [], total: 0 });
  if (q === "") return none("ready");
  if (!connected) return none("offline");
  if (state?.text !== q) return none("idle");
  if (state.status === "answered" && state.answer !== null) return { kind, status: "ready", ...read(state.answer) };
  if (state.status === "answered") return none("failed");
  return none(state.status);
}

export interface ChipCount {
  /** The count to show; null for none. */
  count: number | null;
  /** Still searched: "…". */
  waiting: boolean;
  /** Nothing to go to: drawn dimmed. */
  empty: boolean;
}

export function chipCount(r: KindResults | undefined, query: string): ChipCount {
  if (query.trim() === "" || r === undefined || r.status === "idle") return { count: null, waiting: false, empty: false };
  if (r.status === "waiting") return { count: null, waiting: true, empty: false };
  if (r.status !== "ready") return { count: null, waiting: false, empty: true };
  return { count: r.total, waiting: false, empty: r.total === 0 };
}

/** All's chip: the counts found so far, "…" after them while a kind is still searched. */
export function allCount(kinds: readonly Kind[], results: ReadonlyMap<string, KindResults>, query: string): ChipCount {
  if (query.trim() === "") return { count: null, waiting: false, empty: false };
  let count = 0;
  let waiting = false;
  for (const k of kinds) {
    const r = results.get(k.id);
    if (r?.status === "ready") count += r.total;
    if (r?.status === "waiting") waiting = true;
  }
  return { count, waiting, empty: false };
}

/** The kinds in `status` (still searched, given up on, failed), in chip order. */
export function kindsIn(kinds: readonly Kind[], results: ReadonlyMap<string, KindResults>, status: KindResults["status"]): Kind[] {
  return kinds.filter((k) => results.get(k.id)?.status === status);
}
