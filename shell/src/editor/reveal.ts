// Moving in the text from outside: `reveal` (scroll to a line, optionally ring it), `select`,
// and the `ring` prop (wiki: Code editor widget, "Commands: view to widget"). Lines are 1-based
// and clamped to the document; a column past the line's end is its end. In window mode they are
// the file's lines (page.ts), clamped to the page: the caller loads the page first (window.ts).

import { EditorSelection, StateEffect, StateField, type EditorState, type Extension, type SelectionRange } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, type DecorationSet } from "@codemirror/view";
import type { LineCol } from "@papote/plugin";
import { focusForView, viewMayFocus } from "../ui/lib/focusGate";
import { isLive } from "./liveView";
import { fileLine, stateLine } from "./page";

/** How long a ring stays (wiki: "a few seconds"). */
export const RING_MS = 3000;

/** Rings lines `from` to `to` (1-based), or clears the ring with null. */
export const setRing = StateEffect.define<{ from: number; to: number } | null>();

const ringLine = Decoration.line({ class: "cm-ring" });

export const ringField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(ring, tr) {
    let next = ring.map(tr.changes);
    for (const effect of tr.effects) {
      if (!effect.is(setRing)) continue;
      if (effect.value === null) {
        next = Decoration.none;
        continue;
      }
      const doc = tr.state.doc;
      const from = stateLine(tr.state, effect.value.from);
      const to = Math.max(from, stateLine(tr.state, effect.value.to));
      const lines = [];
      for (let n = from; n <= to; n++) lines.push(ringLine.range(doc.line(n).from));
      next = Decoration.set(lines);
    }
    return next;
  },
  provide: (field) => [EditorView.decorations.from(field), ringTimerCleanup()],
});

/** The offset of a line and column, clamped to the document. */
export function offsetOf(state: EditorState, at: LineCol): number {
  const line = state.doc.line(stateLine(state, at.line));
  return line.from + Math.min(line.length, Math.max(0, Math.floor(at.col)));
}

/** A line and column as the events give them: line 1-based, column 0-based. */
export function lineColOf(state: EditorState, offset: number): LineCol {
  const line = state.doc.lineAt(offset);
  return { line: fileLine(state, line.number), col: offset - line.from };
}

/** Number if it is a finite number, else null. */
export function num(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

/** A `{ line, col }` argument, null when it is not one. */
export function lineColArg(value: unknown): LineCol | null {
  if (typeof value !== "object" || value === null) return null;
  const { line, col } = value as { line?: unknown; col?: unknown };
  const l = num(line);
  return l === null ? null : { line: l, col: num(col) ?? 0 };
}

/** Where `reveal` puts its line: at the top, in the middle, or the least move that shows it. */
export type RevealAlign = "start" | "center" | "nearest";

/** A `reveal` command's arguments, read from what the view sent. */
export interface RevealArgs {
  line: number;
  to: number | undefined;
  col: number | undefined;
  ring: boolean;
  align: RevealAlign;
  /** With `start`: pixels of the line left hidden above the top (the `scroll` event's `top`). */
  top: number;
  /** Whether the cursor moves to the line (the default) or only the view scrolls. */
  cursor: boolean;
}

/** `align`, or the older `center: false` (nearest), else centred. */
function alignOf(args: Record<string, unknown>): RevealAlign {
  if (args.align === "start" || args.align === "center" || args.align === "nearest") return args.align;
  return args.center === false ? "nearest" : "center";
}

/** `reveal`'s arguments; null without a `line`. `align` wins over the older `center: false`. */
export function revealArgs(args: Record<string, unknown>): RevealArgs | null {
  const line = num(args.line);
  if (line === null) return null;
  const align = alignOf(args);
  return {
    line,
    to: num(args.to) ?? undefined,
    col: num(args.col) ?? undefined,
    ring: args.ring === true,
    align,
    top: align === "start" ? num(args.top) ?? 0 : 0,
    cursor: args.cursor !== false,
  };
}

/** A `select` command's arguments; null without an `anchor`. */
export interface SelectArgs {
  anchor: LineCol;
  head: LineCol | null;
  /** Focuses the editor (the default). */
  focus: boolean;
  /** Scrolls the selection into view, the least move (the default). */
  scroll: boolean;
}

export function selectArgs(args: Record<string, unknown>): SelectArgs | null {
  const anchor = lineColArg(args.anchor);
  return anchor ? { anchor, head: lineColArg(args.head), focus: args.focus !== false, scroll: args.scroll !== false } : null;
}

/** The lines on screen: `first` and `last` (1-based), `top` the pixels of `first` hidden above. */
export interface OnScreen {
  first: number;
  last: number;
  top: number;
}

/**
 * The lines the scroller shows, not CodeMirror's drawn range (which runs past the screen).
 * `top` is negative (a few pixels) only at the very top, in the editor's own padding.
 */
export function onScreen(view: EditorView): OnScreen {
  const scroller = view.scrollDOM;
  const height = scroller.getBoundingClientRect().top - view.documentTop;
  const firstBlock = view.lineBlockAtHeight(height);
  const lastBlock = view.lineBlockAtHeight(Math.max(height, height + scroller.clientHeight - 1));
  const state = view.state;
  return {
    first: fileLine(state, state.doc.lineAt(firstBlock.from).number),
    last: fileLine(state, state.doc.lineAt(lastBlock.to).number),
    top: Math.round(height - firstBlock.top),
  };
}

/** The `start` targets with their `top` (and `left`), by the range scrolled to (kept unmapped). */
const startTargets = new WeakMap<SelectionRange, { top: number; left: number | null }>();

/**
 * Puts a `start` target's line top exactly `top` pixels above the scroller's top. CodeMirror's
 * own `y: "start"` aligns the character's box, a few pixels off the line's, and its snapshot
 * sets `scrollTop` from estimated heights; this runs in its measure loop once the line is drawn,
 * against where the line really is.
 */
export const startScroll = EditorView.scrollHandler.of((view, range) => {
  const target = startTargets.get(range);
  if (target === undefined) return false;
  const block = view.lineBlockAt(range.head);
  const height = view.scrollDOM.getBoundingClientRect().top - view.documentTop;
  view.scrollDOM.scrollTop += block.top + target.top - height;
  if (target.left !== null) view.scrollDOM.scrollLeft = target.left;
  return true;
});

/** Where a view is, to come back to: the start of its first line on screen, `top` and `scrollLeft`. */
export interface Place {
  pos: number;
  top: number;
  left: number;
}

export function placeOf(view: EditorView): Place {
  const at = onScreen(view);
  return { pos: view.state.doc.line(stateLine(view.state, at.first)).from, top: at.top, left: view.scrollDOM.scrollLeft };
}

/** The effect that scrolls the line at `pos` to the top, `top` pixels above (and to `left`, when given). */
export function scrollToStart(pos: number, top: number, left: number | null = null): StateEffect<unknown> {
  const target = EditorSelection.cursor(pos);
  startTargets.set(target, { top, left });
  return EditorView.scrollIntoView(target, { y: "start" });
}

/** Each view's ring timer: a ring in one editor leaves another's alone. */
const ringTimers = new WeakMap<EditorView, ReturnType<typeof setTimeout>>();

function clearRingTimer(view: EditorView): void {
  const timer = ringTimers.get(view);
  if (timer === undefined) return;
  clearTimeout(timer);
  ringTimers.delete(view);
}

/** Clears a view's ring timer when the view goes, so the timer neither fires on it nor holds it. */
function ringTimerCleanup(): Extension {
  return ViewPlugin.define((view) => ({ destroy: () => { clearRingTimer(view); } }));
}

/**
 * Scrolls to `line` (and `col`) as `align` asks, puts the cursor there unless `cursor` is false,
 * and rings `line` to `to` when asked.
 */
export function reveal(view: EditorView, args: RevealArgs): void {
  const at = offsetOf(view.state, { line: args.line, col: args.col ?? 0 });
  const effects: StateEffect<unknown>[] = [
    args.align === "start" ? scrollToStart(view.state.doc.lineAt(at).from, args.top) : EditorView.scrollIntoView(at, { y: args.align }),
  ];
  if (args.ring) effects.push(setRing.of({ from: args.line, to: args.to ?? args.line }));
  view.dispatch(args.cursor ? { selection: EditorSelection.cursor(at), effects } : { effects });
  if (args.ring) {
    clearRingTimer(view);
    ringTimers.set(view, setTimeout(() => {
      ringTimers.delete(view);
      if (isLive(view)) view.dispatch({ effects: setRing.of(null) });
    }, RING_MS));
  }
}

/** Sets the selection from `anchor` to `head` (the cursor when no head); shows it and focuses unless told not to. */
export function select(view: EditorView, args: SelectArgs): void {
  const a = offsetOf(view.state, args.anchor);
  const h = args.head ? offsetOf(view.state, args.head) : a;
  view.dispatch({ selection: EditorSelection.single(a, h), scrollIntoView: args.scroll });
  if (args.focus) view.focus();
}

/**
 * A view's `select` and `focus` commands: the selection always, the focus only as
 * ui/lib/focusGate.ts allows (`root`: the view's root), so a view never takes the person's typing.
 */
export function selectForView(view: EditorView, args: SelectArgs, root: Element | undefined): void {
  select(view, { ...args, focus: args.focus && viewMayFocus(view.dom, root) });
}

/** A view's `focus` command, under the same rule. */
export function focusForEditorView(view: EditorView, root: Element | undefined): void {
  focusForView(view.dom, root, () => { view.focus(); });
}
