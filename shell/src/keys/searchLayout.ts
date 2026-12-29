// The header search's list, as sections of rows (mockups search/redo 1 to 4). Empty field: Recent,
// then a few commands. Typed: "Best match" across kinds, by how well the title matches, then up to
// three rows of each kind with "Show all N". Narrowed to a kind: all its rows (conversations by
// title, then by message). Nothing found: what can still be done ("Look further").
//
// What the person sees must not move under them: `mergeStable` keeps the rows already shown where
// they are, and puts what a late answer brings below them. Pure.

import { COMMANDS, CONVERSATIONS, type Hit, type Kind, type KindResults } from "./searchHits";
import { RANK_ELSEWHERE, RANK_INSIDE } from "./searchRank";

export type SectionType = "recent" | "commands" | "best" | "kind" | "title" | "messages" | "further";

export interface Section {
  /** Stable across updates of one query: `best`, `kind:<id>`, `group:<kind>:<group>`… */
  id: string;
  type: SectionType;
  /** The kind its rows are of; null for Recent, Best match and Look further. */
  kind: string | null;
  /** A provider's own group title (Files' "Search"), shown as it is; null: the kind's label. */
  group: string | null;
  /** A count beside the heading (narrowed: "In the title 4"). */
  count: number | null;
  /** "Show all N": the kind's total, when more match than the section shows. */
  showAll: number | null;
  /** `showAll` is only a lower bound ("Show all 252+"): the kind's search stopped before the end. */
  atLeast: boolean;
  /**
   * The id of the section whose late rows this one holds, drawn below what was shown so that no
   * row moves (`mergeStable`); null for a section of its own.
   */
  continues: string | null;
  hits: Hit[];
}

export interface Layout {
  query: string;
  narrowed: string | null;
  sections: Section[];
  /** Every kind it asked has answered, failed or been given up on. */
  settled: boolean;
  /**
   * Every row the question's results hold, by key, uncapped (a kind's rows past its three
   * included): a row shown stays while they hold it (`mergeStable`).
   */
  pool: ReadonlyMap<string, Hit>;
}

export interface LayoutInput {
  query: string;
  /** The kind narrowed to; null for All. */
  narrowed: string | null;
  kinds: readonly Kind[];
  results: ReadonlyMap<string, KindResults>;
  /** The Recent rows, newest first, those gone already left out. */
  recent: readonly Hit[];
  /** "Ask in a new conversation", when that can be done. */
  ask: Hit | null;
}

export const LAYOUT_LIMITS = { best: 3, perKind: 3, recent: 5, firstCommands: 4 } as const;

export const EMPTY_LAYOUT: Layout = { query: "", narrowed: null, sections: [], settled: true, pool: new Map() };

const section = (over: Partial<Section> & Pick<Section, "id" | "type" | "hits">): Section => ({ kind: null, group: null, count: null, showAll: null, atLeast: false, continues: null, ...over });

/** The kinds a query waits on: all of them, or the one narrowed to. */
function asked(input: LayoutInput): KindResults[] {
  const ids = input.narrowed === null ? input.kinds.map((k) => k.id) : [input.narrowed];
  return ids.map((id) => input.results.get(id)).filter((r): r is KindResults => r !== undefined);
}

/**
 * Recent's Clear: the first option of its section, drawn in its heading (PaletteList.tsx), so the
 * arrows and Enter reach it as they reach the rows; never the default.
 */
export const CLEAR_RECENT: Hit = {
  key: "recent\nclear", kind: "recent", title: "", mark: null, rank: RANK_ELSEWHERE, detail: null, snippet: null, icon: null,
  state: null, when: null, keys: null, secondary: true, ref: { type: "clear-recent" },
};

/**
 * Retry of a kind that did not answer in time or failed: an option drawn in that kind's note
 * (PaletteList.tsx), after the rows, so the arrows and Enter reach it; never the default, never
 * counted as a result.
 */
export function retryHit(kind: string): Hit {
  return {
    key: `retry\n${kind}`, kind: "retry", title: "", mark: null, rank: RANK_ELSEWHERE, detail: null, snippet: null, icon: null,
    state: null, when: null, keys: null, secondary: true, ref: { type: "retry", kind },
  };
}

/**
 * The best rows across the kinds, from what each holds (answered, or kept while it is asked
 * again): by title rank, then kind order, then their own order.
 */
export function bestOf(kinds: readonly Kind[], results: ReadonlyMap<string, KindResults>, n: number): Hit[] {
  const pool: { hit: Hit; kind: number; at: number }[] = [];
  kinds.forEach((k, kind) => {
    results.get(k.id)?.hits.forEach((hit, at) => { if (!hit.secondary && hit.rank <= RANK_INSIDE) pool.push({ hit, kind, at }); });
  });
  pool.sort((a, b) => a.hit.rank - b.hit.rank || a.kind - b.kind || a.at - b.at);
  return pool.slice(0, n).map((p) => p.hit);
}

function emptyField(input: LayoutInput): Section[] {
  const commands = input.results.get(COMMANDS);
  if (input.narrowed === COMMANDS) return commands ? [section({ id: `kind:${COMMANDS}`, type: "kind", kind: COMMANDS, hits: commands.hits })] : [];
  const recent = input.recent.filter((h) => input.narrowed === null || h.kind === input.narrowed).slice(0, LAYOUT_LIMITS.recent);
  const out = recent.length > 0 ? [section({ id: "recent", type: "recent", hits: [CLEAR_RECENT, ...recent] })] : [];
  if (input.narrowed === null && commands && commands.hits.length > 0) {
    // One row per thing: a command Recent shows is not listed again (each row its own id, chosen once).
    const inRecent = new Set(recent.map((h) => h.key));
    const first = commands.hits.filter((h) => !inRecent.has(h.key)).slice(0, LAYOUT_LIMITS.firstCommands);
    out.push(section({ id: "commands", type: "commands", kind: COMMANDS, hits: first, showAll: commands.total > first.length ? commands.total : null }));
  }
  return out;
}

function further(results: readonly KindResults[], ask: Hit | null): Section[] {
  const hits = results.flatMap((r) => r.hits.filter((h) => h.secondary));
  if (ask) hits.push(ask);
  return hits.length > 0 ? [section({ id: "further", type: "further", hits })] : [];
}

function all(input: LayoutInput, settled: boolean): Section[] {
  const best = bestOf(input.kinds, input.results, LAYOUT_LIMITS.best);
  const inBest = new Set(best.map((h) => h.key));
  const out = best.length > 0 ? [section({ id: "best", type: "best", hits: best })] : [];
  for (const k of input.kinds) {
    const r = input.results.get(k.id);
    if (r === undefined) continue;
    const rows = r.hits.filter((h) => !h.secondary && !inBest.has(h.key)).slice(0, LAYOUT_LIMITS.perKind);
    const shown = rows.length + best.filter((h) => h.kind === k.id).length;
    // More than shown, or maybe (a count that is only a lower bound): "Show all".
    const more = r.total > shown || (r.partial === true && r.total > 0);
    // A kind whose rows all went to Best match keeps its heading while it has more to show.
    if (rows.length === 0 && !more) continue;
    out.push(section({ id: `kind:${k.id}`, type: "kind", kind: k.id, hits: rows, showAll: more ? r.total : null, atLeast: more && r.partial === true }));
  }
  return out.length === 0 && settled ? further(asked(input), input.ask) : out;
}

function narrowedTo(input: LayoutInput, kind: string, settled: boolean): Section[] {
  const r = input.results.get(kind);
  if (r === undefined) return [];
  const main = r.hits.filter((h) => !h.secondary);
  // A kind that did not answer has nothing to look further in: the notes say it is missing.
  if (main.length === 0) return settled && r.status === "ready" ? further([r], input.ask) : [];
  if (kind === CONVERSATIONS) {
    const title = main.filter((h) => h.rank < RANK_ELSEWHERE);
    const messages = main.filter((h) => h.rank >= RANK_ELSEWHERE);
    return [
      ...(title.length > 0 ? [section({ id: "title", type: "title", kind, hits: title, count: title.length })] : []),
      ...(messages.length > 0 ? [section({ id: "messages", type: "messages", kind, hits: messages, count: messages.length })] : []),
    ];
  }
  // A provider's groups, in the order of their first row; its own titles when it names one.
  const groups = new Map<string, Hit[]>();
  for (const h of r.hits) {
    const g = h.ref.type === "result" ? h.ref.result.group : "";
    groups.set(g, [...(groups.get(g) ?? []), h]);
  }
  const label = input.kinds.find((k) => k.id === kind)?.label ?? "";
  return [...groups].map(([g, hits]) => section({ id: `group:${kind}:${g}`, type: "kind", kind, group: g === "" || g === label ? null : g, hits }));
}

/** The rows drawn, then every main row the asked kinds hold past what is drawn: what a merge may keep. */
function poolOf(input: LayoutInput, sections: readonly Section[]): Map<string, Hit> {
  const pool = new Map<string, Hit>();
  const add = (h: Hit) => { if (!pool.has(h.key)) pool.set(h.key, h); };
  for (const s of sections) s.hits.forEach(add);
  for (const r of asked(input)) for (const h of r.hits) if (!h.secondary) add(h);
  return pool;
}

export function buildLayout(input: LayoutInput): Layout {
  const query = input.query.trim();
  const settled = asked(input).every((r) => r.status !== "waiting");
  let sections: Section[];
  if (query === "") sections = emptyField(input);
  else if (input.narrowed === null) sections = all(input, settled);
  else sections = narrowedTo(input, input.narrowed, settled);
  return { query, narrowed: input.narrowed, sections, settled, pool: poolOf(input, sections) };
}

/** Whether `a` and `b` show the same question (the same text, the same kind). */
export function sameQuestion(a: Layout, b: Layout): boolean {
  return a.query === b.query && a.narrowed === b.narrowed;
}

/**
 * Puts `hits`, late rows of the section `base` (drawn as `like`), at the end of `out`, so nothing
 * shown moves: in that section when it is the last one, else in a section continuing it below.
 */
function placeLate(out: Section[], base: string, like: Section, hits: Hit[]): void {
  if (hits.length === 0) return;
  const last = out.at(-1);
  if (last !== undefined && (last.id === base || last.continues === base)) {
    last.hits = [...last.hits, ...hits];
    return;
  }
  if (!out.some((s) => s.id === base)) {
    out.push({ ...like, id: base, continues: null, hits });
    return;
  }
  let n = 1;
  while (out.some((s) => s.id === `${base}+${String(n)}`)) n += 1;
  out.push({ ...like, id: `${base}+${String(n)}`, continues: base, count: null, showAll: null, atLeast: false, hits });
}

/**
 * `next` drawn without moving what `prev` shows: its sections and rows stay in place (their data
 * refreshed: a detail that came late), as long as `next`'s results still hold them, though its
 * capped sections no longer draw them. What `next` adds goes at the very end: into the last section
 * when it is theirs, else into a section continuing theirs (never into Best match, which is chosen
 * once), and the sections it adds go below. A section left with no row but a "Show all" stays.
 */
export function mergeStable(prev: Layout, next: Layout): Layout {
  if (!sameQuestion(prev, next)) return next;
  const before = new Set(rowsOf(prev).map((h) => h.key));
  const seen = new Set<string>();
  const take = (hits: readonly Hit[]): Hit[] => hits.flatMap((h) => {
    const fresh = next.pool.get(h.key);
    if (fresh === undefined || seen.has(h.key)) return [];
    seen.add(h.key);
    return [fresh];
  });
  const added = (hits: readonly Hit[]) => take(hits.filter((h) => !before.has(h.key)));
  const nextById = new Map(next.sections.map((s) => [s.id, s]));
  const out: Section[] = [];
  for (const s of prev.sections) {
    const n = s.continues === null ? nextById.get(s.id) : undefined;
    const hits = take(s.hits);
    if (hits.length > 0 || (n !== undefined && n.showAll !== null)) out.push({ ...(n ?? s), hits });
  }
  // What came late, at the end: rows of the sections shown, then the sections new to `next`.
  for (const s of prev.sections) {
    const n = s.continues === null ? nextById.get(s.id) : undefined;
    if (s.type !== "best" && n) placeLate(out, s.id, n, added(n.hits));
  }
  const prevIds = new Set(prev.sections.map((s) => s.id));
  for (const n of next.sections) {
    // Best match is chosen once: what would have joined it late goes under its kind.
    if (prevIds.has(n.id) || n.type === "best") continue;
    const hits = added(n.hits);
    if (hits.length > 0) placeLate(out, n.id, n, hits);
    else if (n.showAll !== null && !out.some((s) => s.id === n.id)) out.push({ ...n, hits: [] });
  }
  const left = new Map<string, Hit[]>();
  for (const s of next.sections) for (const h of s.hits) if (!seen.has(h.key)) left.set(h.kind, [...(left.get(h.kind) ?? []), h]);
  for (const [kind, hits] of left) {
    const id = `kind:${kind}`;
    placeLate(out, id, nextById.get(id) ?? section({ id, type: "kind", kind, hits: [] }), take(hits));
  }
  return { ...next, sections: out };
}

/** The rows in drawing order. */
export function rowsOf(layout: Layout): Hit[] {
  return layout.sections.flatMap((s) => s.hits);
}

/**
 * The row Enter runs when none was chosen: the first that is not secondary; when nothing was
 * found, the first way to look further, never "Ask in a new conversation" (it starts one).
 */
export function defaultRow(layout: Layout): Hit | null {
  const rows = rowsOf(layout);
  const main = rows.find((h) => !h.secondary);
  if (main) return main;
  const further = layout.sections.find((s) => s.type === "further");
  return further?.hits.find((h) => h.ref.type !== "ask") ?? null;
}
