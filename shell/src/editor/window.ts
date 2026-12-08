// Moving the page of a huge file (wiki: Code editor widget, "Huge files: a window"). The page is
// `WINDOW_LINES` lines; scrolling near one of its edges loads the page centred where the screen
// is, and keeps the line at the top exactly where it was, so the text seems to go on. A command
// for a line off the page (`reveal`, `select`, a find match, the file scroll bar) loads the page
// around it first. One load at a time per document: a newer one wins, an older answer is dropped.

import type { EditorView } from "@codemirror/view";
import type { EditorDocument, PageInfo, PageText } from "./document";
import { isLive } from "./liveView";
import { stateLine } from "./page";
import { onScreen, scrollToStart } from "./reveal";
import { errorOf, loadDocument, pageStart, readPage, WINDOW_LINES } from "./session";

/** Lines between the screen and the page's edge under which the next page is loaded. */
export const EDGE_LINES = 500;

/** The last load asked, per document: an answer to an older one is dropped. */
const tickets = new WeakMap<EditorDocument, number>();
/** The documents whose page is being read (scrolling waits for it rather than asking again). */
const loads = new WeakSet<EditorDocument>();

/**
 * The line to centre the next page on when the screen (`first` to `last`, file lines) is near an
 * edge of the page that is not the file's; null when the page still holds enough either way.
 */
export function nextPageCentre(page: PageInfo, first: number, last: number): number | null {
  const up = page.from > 1 && first - page.from < EDGE_LINES;
  const down = page.to < page.lines && page.to - last < EDGE_LINES;
  if (!up && !down) return null;
  const centre = Math.round((first + last) / 2);
  // Already the page centred there (a short file's end): nothing better to load.
  const from = pageStart(centre, page.lines);
  return from === page.from ? null : centre;
}

/** Whether the page holds file lines `from` to `to`. */
export function pageHolds(page: PageInfo, from: number, to = from): boolean {
  return from >= page.from && to <= page.to;
}

/**
 * The page around file line `line`, read from the backend; null when a newer load started, or
 * when it failed (the document reloads on `changed`, the view hears `error` otherwise).
 */
async function fetchAround(doc: EditorDocument, line: number): Promise<PageText | null> {
  const page = doc.info.page;
  const version = doc.file?.version;
  if (!page || version === undefined) return null;
  const ticket = (tickets.get(doc) ?? 0) + 1;
  tickets.set(doc, ticket);
  loads.add(doc);
  try {
    const text = await readPage(doc, version, pageStart(line, page.lines), page.lines);
    return tickets.get(doc) === ticket && doc.file?.version === version ? text : null;
  } catch (error) {
    if (tickets.get(doc) !== ticket) return null;
    const failure = errorOf(error);
    if (failure.code === "changed") void loadDocument(doc);
    else doc.emit?.("error", failure);
    return null;
  } finally {
    if (tickets.get(doc) === ticket) loads.delete(doc);
  }
}

function put(doc: EditorDocument, text: PageText): void {
  doc.replacePage(text);
  const page = doc.info.page;
  if (page) doc.emit?.("change", { rev: doc.rev, lines: page.lines });
}

/** Scrolling reached near the page's edge: the page around the screen, the screen kept still. */
export async function followScroll(doc: EditorDocument, view: EditorView): Promise<void> {
  const page = doc.info.page;
  if (!page || loads.has(doc)) return;
  const at = onScreen(view);
  const centre = nextPageCentre(page, at.first, at.last);
  if (centre === null) return;
  const text = await fetchAround(doc, centre);
  if (!text || !isLive(view)) return;
  // Where the screen is now (it may have moved while the page was read), kept across the swap.
  const now = onScreen(view);
  put(doc, text);
  if (now.first < text.from || now.first > text.to) return;
  view.dispatch({ effects: scrollToStart(view.state.doc.line(stateLine(view.state, now.first)).from, now.top) });
}

/**
 * Runs `then` once the page holds file lines `from` to `to` (as much of them as one page can):
 * at once when it does, after loading the page around `from` when not. Not run when the load
 * failed or a newer one replaced it.
 */
export async function withLines(doc: EditorDocument, from: number, to: number, then: () => void): Promise<void> {
  const page = doc.info.page;
  if (!page) {
    then();
    return;
  }
  const line = Math.min(page.lines, Math.max(1, Math.floor(from)));
  const end = Math.min(page.lines, Math.max(line, Math.floor(to)), line + WINDOW_LINES / 2);
  if (pageHolds(page, line, end)) {
    then();
    return;
  }
  const text = await fetchAround(doc, line);
  if (!text) return;
  put(doc, text);
  then();
}

/* ---------- The file's scroll bar (WindowScroll.tsx) ---------- */

/** The thumb's start and length, as fractions of the track, for lines `first` to `last` of `lines`. */
export function thumbOf(first: number, last: number, lines: number): { at: number; size: number } {
  const total = Math.max(1, finiteOr(lines, 1));
  const top = finiteOr(first, 1);
  const shown = Math.max(1, Math.min(total, finiteOr(last, top) - top + 1));
  const room = Math.max(1, total - shown);
  return { at: Math.min(1, Math.max(0, (top - 1) / room)), size: shown / total };
}

/** `n`, or `fallback` when it is NaN or infinite (a track with no height divides 0 by 0). */
const finiteOr = (n: number, fallback: number): number => (Number.isFinite(n) ? n : fallback);

/** The first line on screen for a pointer at `fraction` of the track (the thumb's middle there). */
export function lineAtFraction(fraction: number, shown: number, lines: number): number {
  const f = Math.min(1, Math.max(0, Number.isNaN(fraction) ? 0 : fraction));
  const top = Math.round(f * lines - shown / 2) + 1;
  return Math.min(Math.max(1, lines - shown + 1), Math.max(1, top));
}
