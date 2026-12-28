// The header search, the Ctrl K palette (wiki: Plugin manifest, "Keys and focus scopes"; Core slot
// handlers, "shell.search"; mockups search/redo 1 to 5): open or not, the text, the kind narrowed
// to, what each kind found (state/paletteResults.ts), and the list on screen. Drawn by
// ui/keys/Palette.tsx; run by state/paletteRun.ts.
//
// The list on screen does not move under the person. A new text keeps the list shown until every
// kind asked has answered, or `SETTLE_MS` has passed (Enter settles it at once); from then on, what
// arrives late goes below what is shown (keys/searchLayout.ts's mergeStable), and the row chosen
// stays chosen.

import { batch, createEffect, createMemo, createRoot, createSignal, on, untrack } from "solid-js";
import { nextKind, type Hit } from "../keys/searchHits";
import { EMPTY_LAYOUT, buildLayout, defaultRow, mergeStable, rowsOf, sameQuestion, type Layout } from "../keys/searchLayout";
import { connection } from "./client";
import { keyPlace } from "./keymap";
import { createPaletteResults } from "./paletteResults";
import { askSources, retrySource, setSearchRoute, stopSources } from "./paletteSources";
import { currentSearch } from "./router";
import { dropRecent } from "./searchRecent";

/** The most a new text keeps the list before showing what has answered. */
export const SETTLE_MS = 500;

const [open, setOpen] = createSignal(false);
const [query, setQueryText] = createSignal("");
const [narrowed, setNarrowed] = createSignal<string | null>(null);
const [chosen, setChosen] = createSignal<string | null>(null);
const [shown, setShown] = createSignal<Layout>(EMPTY_LAYOUT);
export const paletteOpen = open;
export const paletteQuery = query;
/** The kind narrowed to; null for All. */
export const paletteNarrowed = narrowed;
/** The list on screen. */
export const paletteLayout = shown;

/** The address the palette opened over: `context.route` of every call it makes. */
let openedOver = "";
let settleTimer: ReturnType<typeof setTimeout> | null = null;

function here(): string {
  return `${window.location.pathname}${currentSearch()}`;
}

const live = createRoot(() => {
  const found = createPaletteResults({ query, narrowed, open });
  const next = createMemo(() => buildLayout({
    query: query(),
    narrowed: narrowed(),
    kinds: found.kinds(),
    results: found.results(),
    recent: found.recent(),
    ask: found.ask(),
  }));
  createEffect(on(next, (n) => {
    if (!untrack(open)) return;
    const s = untrack(shown);
    if (sameQuestion(s, n)) {
      setShown(mergeStable(s, n));
    } else if (n.settled) {
      showNew(n);
    } else {
      settleTimer ??= setTimeout(() => { settleTimer = null; settleNow(); }, SETTLE_MS);
    }
  }));
  const rows = createMemo(() => rowsOf(shown()));
  const selected = createMemo<Hit | null>(() => {
    const c = chosen();
    return (c === null ? undefined : rows().find((h) => h.key === c)) ?? defaultRow(shown());
  });
  // Another workspace: nothing of the last one's search stays.
  createEffect(on(() => keyPlace().workspace, () => { if (untrack(open)) restart(); }, { defer: true }));
  // Recent forgets what is gone, once the lists that say so are read.
  createEffect(on(found.dead, (keys) => { dropRecent(untrack(() => keyPlace().workspace), keys); }));
  // The connection back: what waited for it is asked.
  createEffect(on(() => connection.status().kind === "ready", (ready) => {
    if (ready && untrack(open)) askSources(untrack(query), untrack(narrowed), true);
  }, { defer: true }));
  return { next, rows, selected, kinds: found.kinds, results: found.results };
});

/** The kinds, in chip order. */
export const paletteKinds = live.kinds;
/** What each kind found for the text, live (the chips' counts); the list shows `paletteLayout`. */
export const paletteFound = live.results;

function clearSettle(): void {
  if (settleTimer !== null) clearTimeout(settleTimer);
  settleTimer = null;
}

function showNew(layout: Layout): void {
  clearSettle();
  setShown(layout);
  setChosen(null);
}

/** Shows what the current text found so far, without waiting longer: the settle time, or Enter. */
export function settleNow(): void {
  const n = untrack(live.next);
  if (!sameQuestion(untrack(shown), n)) showNew(n);
  else clearSettle();
}

/** The rows on screen, in order. */
export const paletteRows = live.rows;
/** The row Enter runs: the one chosen, else the first that may be run by default. */
export const paletteSelected = live.selected;

export function choosePaletteRow(key: string | null): void {
  setChosen(key);
}

/** Moves the selection `by` rows, wrapping at both ends. */
export function movePaletteSelection(by: number): void {
  const list = live.rows();
  if (list.length === 0) return;
  const at = list.findIndex((h) => h.key === live.selected()?.key);
  const to = at >= 0 ? (at + by + list.length) % list.length : by > 0 ? 0 : list.length - 1;
  setChosen(list[to]?.key ?? null);
}

function restart(): void {
  batch(() => {
    stopSources();
    setNarrowed(null);
    askSources(untrack(query), null, true);
  });
  showNew(untrack(live.next));
}

/** "Try again" for a kind that did not answer in time or failed. */
export function retryPaletteKind(kind: string): void {
  retrySource(kind);
}

export function openPalette(): void {
  if (open()) return;
  openedOver = here();
  setSearchRoute(openedOver);
  setQueryText("");
  setNarrowed(null);
  setOpen(true);
  showNew(untrack(live.next));
}

export function closePalette(): void {
  if (!open()) return;
  setOpen(false);
  stopSources();
  clearSettle();
  setQueryText("");
  setNarrowed(null);
  setChosen(null);
  setShown(EMPTY_LAYOUT);
}

export function togglePalette(): void {
  if (open()) closePalette();
  else openPalette();
}

// The text or the kind and its asks change together: the list never sees a text no source waits on yet.
export function setPaletteQuery(text: string): void {
  batch(() => {
    setQueryText(text);
    askSources(text, untrack(narrowed), false);
  });
}

/** Narrows to `kind` (null: All), asking only what that needs. */
export function narrowPalette(kind: string | null): void {
  if (untrack(narrowed) === kind) return;
  batch(() => {
    setNarrowed(kind);
    askSources(untrack(query), kind, true);
  });
}

/** Tab and Shift+Tab: the next kind, or the one before; All comes before the first. */
export function narrowPaletteBy(by: 1 | -1): void {
  narrowPalette(nextKind(paletteKinds().map((k) => k.id), narrowed(), by));
}

/** The palette's own commands run with this context: where it opened. */
export function paletteContext(): Record<string, unknown> {
  return { route: openedOver || here() };
}
