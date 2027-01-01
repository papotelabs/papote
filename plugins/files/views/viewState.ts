// Where each open file was looked at, kept per tab so a tab comes back where it was (wiki: Files
// plugin › The tab): in Text, the editor's place and selection; in Rendered, the document's place.
// A clean document is closed when the pane leaves it, so no stale text stays in the shell's store
// when an agent changes the file; this memory is what brings its place back. An unsaved one is
// kept by the shell with its exact place, so its editor needs none of this, but for the first time
// it is shown after a reload or a restart: the shell then kept its text alone (paneMarks.ts, `cold`).
//
// No drawing: the pane (filePane.ts) records the editor's `scroll` and `selection` events and the
// rendered document's `scroll`, sends a new editor the steps `restoreSteps` answers at its
// `ready`, and gives a new `ui-markdown` the `scrollTo` of `renderedScroll`; the tabs
// (openFiles.ts) forget a closed file.
//
// Exact to the pixel (packages/plugin `EditorScroll`, `MarkdownScroll`): the editor reports the
// first line on screen and the pixels of it hidden above, and `reveal { align: "start", top,
// cursor: false }` puts it back there without moving the selection; `select { focus: false,
// scroll: false }` then sets the selection without moving the view or taking the focus. Both go
// together at `ready`: commands sent before the text is drawn wait and run in order, and the
// last one that scrolls (`reveal`) decides. The rendered document's `{ block, top }` is exact for
// the same text; when the file changed meanwhile, its last heading above the edge is the way back.

import type { KeptMap, LineCol, RevealAlign } from "@papote/plugin/view";
import { FileMap } from "./keptFiles.ts";

/** Where a rendered document was: its `scroll` event, and the text it was of (`textKey`). */
export interface RenderedPlace {
  block: number;
  top: number;
  anchor?: string;
  key: string;
}

/** What is remembered of one file. */
export interface ViewState {
  /** The first line on the editor's screen, and the pixels of it hidden above (its `scroll` event). */
  first?: number;
  top?: number;
  /** The selection, an empty one being the cursor (its `selection` event). */
  anchor?: LineCol;
  head?: LineCol;
  /** The place of the file shown Rendered, apart from Text's. */
  rendered?: RenderedPlace;
}

/** A command to send the editor, in order. */
export type RestoreStep =
  | { name: "reveal"; args: { line: number; align: RevealAlign; top?: number; cursor: false } }
  | { name: "select"; args: { anchor: LineCol; head: LineCol; focus: false; scroll: false } };

const finite = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);
const isLineCol = (v: unknown): v is LineCol =>
  typeof v === "object" && v !== null && finite((v as LineCol).line) && finite((v as LineCol).col);

/** A cheap fingerprint of a document's text: its length and an FNV-1a hash of it. */
export function textKey(text: string): string {
  let hash = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) hash = Math.imul(hash ^ text.charCodeAt(i), 0x01000193);
  return `${text.length}:${(hash >>> 0).toString(36)}`;
}

/** A rendered place as kept, or undefined. */
function readRendered(v: unknown): RenderedPlace | undefined {
  const p = typeof v === "object" && v !== null ? (v as Record<string, unknown>) : {};
  if (!finite(p.block) || !finite(p.top) || typeof p.key !== "string") return undefined;
  const place: RenderedPlace = { block: p.block, top: p.top, key: p.key };
  if (typeof p.anchor === "string" && p.anchor !== "") place.anchor = p.anchor;
  return place;
}

/** A file's place as the view's kept state holds it (views/kept.ts), or undefined for anything else. */
export function readViewState(v: unknown): ViewState | undefined {
  if (typeof v !== "object" || v === null || Array.isArray(v)) return undefined;
  const s = v as Record<string, unknown>;
  const out: ViewState = {};
  if (finite(s.first)) {
    out.first = s.first;
    out.top = finite(s.top) ? s.top : 0;
  }
  if (isLineCol(s.anchor) && isLineCol(s.head)) {
    out.anchor = { line: s.anchor.line, col: s.anchor.col };
    out.head = { line: s.head.line, col: s.head.col };
  }
  const rendered = readRendered(s.rendered);
  if (rendered) out.rendered = rendered;
  return Object.keys(out).length === 0 ? undefined : out;
}

/**
 * The view state of each open file, by path, for the root shown (root.ts); the other roots' kept
 * aside. Held in the view's kept state (`files.places`, views/kept.ts) when given it, so a file comes
 * back at its place after a tab switch, a reload or a restart, not only while the worker runs.
 */
export class ViewMemory {
  private readonly states: FileMap<ViewState>;

  constructor(kept?: KeptMap<ViewState>) {
    this.states = new FileMap(kept);
  }

  /** The tab shows the root `to` instead of `from` (root keys): each keeps its own files' places. */
  showRoot(_from: string, to: string): void {
    this.states.showRoot(to);
  }

  /** A root not shown is gone: its files' places are forgotten. */
  forgetRoot(key: string): void {
    this.states.forgetRoot(key);
  }

  get(path: string): ViewState | undefined {
    return this.states.get(path);
  }

  /** The editor of `path` shows line `first` at its top, `top` pixels of it hidden. */
  scrolled(path: string, first: unknown, top: unknown): void {
    if (!finite(first)) return;
    this.states.set(path, { ...this.states.get(path), first, top: finite(top) ? top : 0 });
  }

  /** The selection of `path`'s editor went from `anchor` to `head`. */
  selected(path: string, anchor: unknown, head: unknown): void {
    if (!isLineCol(anchor) || !isLineCol(head)) return;
    this.states.set(path, { ...this.states.get(path), anchor: { line: anchor.line, col: anchor.col }, head: { line: head.line, col: head.col } });
  }

  /** The rendered document of `path`, of the text `key`, scrolled to the `ui-markdown` `scroll` event `place`. */
  renderedScrolled(path: string, key: string, place: unknown): void {
    const p = typeof place === "object" && place !== null ? (place as Record<string, unknown>) : {};
    if (!finite(p.block)) return;
    const rendered: RenderedPlace = { block: p.block, top: finite(p.top) ? p.top : 0, key };
    if (typeof p.anchor === "string" && p.anchor !== "") rendered.anchor = p.anchor;
    this.states.set(path, { ...this.states.get(path), rendered });
  }

  /** `path`'s tab closed: its place is forgotten. */
  forget(path: string): void {
    this.states.delete(path);
  }

  /** A file or folder was renamed or moved: the files in it keep their places. */
  renamed(from: string, to: string): void {
    this.states.renamed(from, to);
  }

  /** The same for the root `key`, not shown. */
  renamedAt(key: string, from: string, to: string): void {
    this.states.renamed(from, to, key);
  }
}

/**
 * The commands that bring an editor of `lines` lines back to `state`, clamped to the file as it is
 * now (it may have changed on disk): none when nothing was remembered. A new editor starts at the
 * top, so a place there needs no `reveal`; past the end of a file that got shorter, its last line
 * is scrolled into view.
 */
export function restoreSteps(state: ViewState | undefined, lines: number): RestoreStep[] {
  if (state === undefined || !Number.isFinite(lines) || lines < 1) return [];
  const clamp = (n: number) => Math.min(lines, Math.max(1, Math.round(n)));
  const steps: RestoreStep[] = [];
  if (state.first !== undefined) {
    const first = Math.max(1, Math.round(state.first));
    const top = Math.round(state.top ?? 0);
    if (first > lines) steps.push({ name: "reveal", args: { line: lines, align: "nearest", cursor: false } });
    else if (first > 1 || top > 0) steps.push({ name: "reveal", args: { line: first, align: "start", top, cursor: false } });
  }
  if (state.anchor && state.head) {
    const anchor = { line: clamp(state.anchor.line), col: Math.max(0, state.anchor.col) };
    const head = { line: clamp(state.head.line), col: Math.max(0, state.head.col) };
    steps.push({ name: "select", args: { anchor, head, focus: false, scroll: false } });
  }
  return steps;
}

/** Brings each new editor back to its file's place, once, at its `ready`. */
export class Restorer {
  /** The file whose editor is restored at its `ready`. */
  private armed: string | null = null;

  /** A new editor shows `path` (null: one that keeps its own place, as an unsaved document does). */
  arm(path: string | null): void {
    this.armed = path;
  }

  /** Nothing is sent: a line was asked for, or the editor went. */
  cancel(): void {
    this.armed = null;
  }

  /** The editor of `path` is ready with `lines`: the steps go now, together. */
  ready(path: string, lines: number, state: ViewState | undefined, send: (step: RestoreStep) => void): void {
    if (this.armed !== path) return;
    this.armed = null;
    for (const step of restoreSteps(state, lines)) send(step);
  }
}

/** A `ui-markdown` `scrollTo` (without its `seq`). */
export type RenderedScroll = { block: number; top: number } | { anchor: string };

/**
 * Where a new rendered document of the text `key` goes back to: the exact place for the same
 * text, its heading when the text changed, nothing when none was remembered or no heading was
 * above it.
 */
export function renderedScroll(state: ViewState | undefined, key: string): RenderedScroll | undefined {
  const place = state?.rendered;
  if (!place) return undefined;
  if (place.key === key) return place.block > 0 || place.top > 0 ? { block: place.block, top: place.top } : undefined;
  return place.anchor !== undefined ? { anchor: place.anchor } : undefined;
}
