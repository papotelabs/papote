// The header search, the Ctrl K palette (wiki: Plugin manifest, "Keys and focus scopes"; Core slot
// handlers, "shell.search"; mockups search/redo 1 to 5): open or not, the text, the kind narrowed
// to, what each kind found (state/paletteResults.ts), and the list on screen. Drawn by
// ui/keys/Palette.tsx; run by state/paletteRun.ts.
//
// The list on screen does not move under the person. A new text keeps the list shown until every
// kind asked has answered, or `SETTLE_MS` has passed (Enter settles it at once); from then on, what
// arrives late goes below what is shown (keys/searchLayout.ts's mergeStable), and the row chosen
// stays chosen. The empty field's list (Recent, the first commands) is never kept under a typed
// text: what Papote finds itself shows at once (mockup 4), and until the list settles each answer
// builds it again whole, so a plugin's better match still enters Best match; from the settle (the
// time, Enter, an arrow key, the pointer choosing a row) on, late answers go below.

import { batch, createEffect, createMemo, createRoot, createSignal, on, untrack } from "solid-js";
import { kindsIn } from "../keys/kindResults";
import { nextKind, type Hit, type Kind } from "../keys/searchHits";
import { EMPTY_LAYOUT, buildLayout, defaultRow, mergeStable, retryHit, rowsOf, sameQuestion, type Layout } from "../keys/searchLayout";
import { connection } from "./client";
import { keyPlace } from "./keymap";
import { createPaletteResults } from "./paletteResults";
import { keepPaletteDraft, readPaletteDraft } from "./paletteDraft";
import { askSources, retrySource, setSearchRoute, stopSources } from "./paletteSources";
import { currentSearch } from "./router";
import { clearRecent, dropRecent } from "./searchRecent";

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
/**
 * The list on screen was drawn before every kind it asked had answered, and is not settled yet:
 * each answer builds it again whole (a plugin's exact match can still enter Best match).
 */
let drawing = false;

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
    if (sameQuestion(s, n) && drawing) {
      // Drawn before every kind answered: built again whole, Best match and order included.
      setShown(n);
      if (n.settled) endDrawing();
    } else if (sameQuestion(s, n)) {
      setShown(mergeStable(s, n));
    } else if (n.settled) {
      showNew(n);
    } else if (s.query === "" && n.query !== "") {
      // Never the empty field's list under a text: what has answered at once, rebuilt until settled.
      showNew(n);
      drawing = true;
      settleTimer = setTimeout(() => { settleTimer = null; settleNow(); }, SETTLE_MS);
    } else {
      settleTimer ??= setTimeout(() => { settleTimer = null; settleNow(); }, SETTLE_MS);
    }
  }));
  /** The kinds asked that did not answer in time, then those that failed: their notes say so. */
  const missing = createMemo<Kind[]>(() => {
    if (query().trim() === "") return [];
    const n = narrowed();
    const kinds = n === null ? found.kinds() : found.kinds().filter((k) => k.id === n);
    return [...kindsIn(kinds, found.results(), "timeout"), ...kindsIn(kinds, found.results(), "failed")];
  });
  /** Their Retry, options after the rows (never the default): those `noRetry` does not leave out. */
  const retries = createMemo(() => missing().filter((k) => found.results().get(k.id)?.noRetry !== true).map((k) => retryHit(k.id)));
  const rows = createMemo(() => [...rowsOf(shown()), ...retries()]);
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
  return { next, rows, retries, missing, selected, kinds: found.kinds, results: found.results };
});

/** The kinds asked that did not answer in time or failed, for the text typed. */
export const paletteMissing = live.missing;
/** The row the person chose (null: none, the default row is selected). */
export const paletteChosen = chosen;

/** The kinds, in chip order. */
export const paletteKinds = live.kinds;
/** What each kind found for the text, live (the chips' counts); the list shows `paletteLayout`. */
export const paletteFound = live.results;

function clearSettle(): void {
  if (settleTimer !== null) clearTimeout(settleTimer);
  settleTimer = null;
}

function endDrawing(): void {
  drawing = false;
  clearSettle();
}

function showNew(layout: Layout, keep: string | null = null): void {
  endDrawing();
  setShown(layout);
  setChosen(keep);
}

/**
 * Shows what the current text found so far, without waiting longer, and keeps it in place from
 * then on: the settle time, Enter, an arrow key, the pointer choosing a row. A row chosen on the
 * list it replaces stays chosen when the new list holds it. Answers whether the choice still holds
 * (true when none was made).
 */
export function settleNow(): boolean {
  const c = untrack(chosen);
  return settle(c) || c === null;
}

/**
 * Shows the current text's list now (unless it is already shown), keeping `keep` chosen when it
 * holds that row. Answers whether the row selected on screen is still the one selected: true when
 * the list shown stays, else whether `keep` was kept.
 */
function settle(keep: string | null): boolean {
  const n = untrack(live.next);
  if (sameQuestion(untrack(shown), n)) {
    endDrawing();
    return true;
  }
  // A Retry chosen stays chosen while its kind is still missing (its note is the text's, not the list's).
  const kept = keep !== null && [...rowsOf(n), ...untrack(live.retries)].some((h) => h.key === keep);
  showNew(n, kept ? keep : null);
  return kept;
}

/**
 * Enter: the list settled, then the row to run. It is the row the person saw selected, chosen or
 * by default: when the list Enter replaced showed one the new list does not hold, or none, it runs
 * nothing (never what would come first in a list the person has not seen).
 */
export function settleForEnter(): Hit | null {
  const seen = untrack(live.selected);
  return settle(seen?.key ?? null) ? untrack(live.selected) : null;
}

/** The rows on screen, in order. */
export const paletteRows = live.rows;
/** The row Enter runs: the one chosen, else the first that may be run by default. */
export const paletteSelected = live.selected;

/** The person chose a row: a list still being built stays as it is, so the row does not move. */
export function choosePaletteRow(key: string | null): void {
  if (drawing) endDrawing();
  setChosen(key);
}

/** Moves the selection `by` rows, wrapping at both ends; a list still being built stays as it is. */
export function movePaletteSelection(by: number): void {
  if (drawing) endDrawing();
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

/**
 * Recent's Clear: forgets the workspace's Recent and draws the list again, the search staying
 * open (kept in place, a row Recent shared with Commands would stay under Recent).
 */
export function clearPaletteRecent(): void {
  clearRecent(untrack(() => keyPlace().workspace));
  showNew(untrack(live.next));
}

/** "Retry" for a kind that did not answer in time or failed. */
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

// A palette open with text when the page went comes back open with it (paletteDraft.ts), over the
// same workspace only; restored here, as the module loads, so the first draw shows it.
function restoreDraft(): void {
  const restored = readPaletteDraft(here());
  if (restored === null) return;
  openPalette();
  batch(() => {
    setQueryText(restored.text);
    setNarrowed(restored.kind);
    askSources(restored.text, restored.kind, true);
  });
  setChosen(restored.row);
}
createRoot(() => {
  untrack(restoreDraft);
  createEffect(() => {
    keepPaletteDraft(open() ? { text: query(), kind: narrowed(), row: chosen() } : null, openedOver);
  });
});

export function closePalette(): void {
  if (!open()) return;
  setOpen(false);
  stopSources();
  endDrawing();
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
