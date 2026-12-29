// The folds of unchanged lines in `ui-diff` (wiki: Diff widget), both layouts. `@codemirror/merge`'s
// own `collapseUnchanged` opens a whole run at once; here each fold bar says how many unchanged
// lines it hides, then reveals 20 lines toward the next change (`↑`: the last 20 lines of the
// fold), 20 toward the previous one (`↓`: the first 20) or all of it, as GitHub does. A fold of 20
// lines or fewer has one button, Show all; the fold at the top of the file has no `↓`, the one at
// the bottom no `↑`. The folds of a view are a field of block
// replace decorations, built from the chunks (margin 3, from 8 lines up). In `split` the two
// editors fold the same runs: a reveal on one side is sent to the other at the place the chunks
// map it to.

import { getChunks } from "@codemirror/merge";
import { Facet, StateEffect, StateField, type EditorState, type Range } from "@codemirror/state";
import { Decoration, EditorView, GutterMarker, gutterWidgetClass, WidgetType, type DecorationSet } from "@codemirror/view";
import { t } from "./strings";

/** Unchanged lines kept in view around each change. */
export const FOLD_MARGIN = 3;
/** The shortest run that folds. */
export const FOLD_MIN = 8;
/** What one `↑` or `↓` reveals; a fold of this many lines or fewer opens at once. */
export const REVEAL = 20;

export type FoldReveal = "up" | "down" | "all";

/** Reveals part of the fold that starts at `from` (a position in this editor's document). */
const reveal = StateEffect.define<{ from: number; how: FoldReveal }>({ map: (v, change) => ({ from: change.mapPos(v.from), how: v.how }) });

/** The other editor of a `split`, which gets the same reveals (null in `inline`). */
const peerOf = Facet.define<() => EditorView | null, () => EditorView | null>({ combine: (all) => all[0] ?? (() => null) });

/** The position in the other side's document of `pos` in this one (`@codemirror/merge`'s own mapping). */
function mapPos(pos: number, chunks: NonNullable<ReturnType<typeof getChunks>>["chunks"], isA: boolean): number {
  let ours = 0;
  let other = 0;
  for (const next of chunks) {
    if ((isA ? next.fromA : next.fromB) >= pos) break;
    [ours, other] = isA ? [next.toA, next.toB] : [next.toB, next.toA];
  }
  return other + (pos - ours);
}

/** What a fold bar says first: how many unchanged lines it hides. */
export function foldCount(lines: number): string {
  return lines === 1 ? t("diff.unchangedOne") : t("diff.unchanged", { count: lines });
}

/** A fold bar's button: what it reveals, its visible text, its accessible name (which holds the text), and its decorative arrow. */
export interface FoldButton { how: FoldReveal; text: string; label: string; arrow?: string }

/** The buttons of a fold of `lines` lines, by what they reveal: Show all always, `↑` and `↓` from REVEAL lines up. */
export function foldButtons(lines: number, top: boolean, bottom: boolean): FoldButton[] {
  const out: FoldButton[] = [];
  if (lines > REVEAL && !bottom) out.push({ how: "up", arrow: "↑", text: t("diff.expandUp", { count: REVEAL }), label: t("diff.expandUpLabel", { count: REVEAL }) });
  if (lines > REVEAL && !top) out.push({ how: "down", arrow: "↓", text: t("diff.expandDown", { count: REVEAL }), label: t("diff.expandDownLabel", { count: REVEAL }) });
  out.push({ how: "all", text: t("diff.expandAll"), label: lines === 1 ? t("diff.expandAllOneLabel") : t("diff.expandAllLabel", { count: lines }) });
  return out;
}

/** Reveals part of the fold of `view` that starts at `from`, and the same lines on the other side of a `split`. */
export function revealFold(view: EditorView, from: number, how: FoldReveal): void {
  view.dispatch({ effects: reveal.of({ from, how }) });
  const other = view.state.facet(peerOf)();
  const info = getChunks(view.state);
  if (other && info) other.dispatch({ effects: reveal.of({ from: mapPos(from, info.chunks, info.side === "a"), how }) });
}

/**
 * A fold bar: the count, then the buttons. In a `split` the two sides' bars read as one across the
 * diff: side a's says it all, and side b's (`quiet`) holds the same boxes, so both are as high
 * however they wrap, shown by neither the screen nor assistive software.
 */
class FoldWidget extends WidgetType {
  constructor(readonly lines: number, readonly top: boolean, readonly bottom: boolean, readonly quiet: boolean) {
    super();
  }
  override eq(other: FoldWidget): boolean {
    return other.lines === this.lines && other.top === this.top && other.bottom === this.bottom && other.quiet === this.quiet;
  }
  toDOM(view: EditorView): HTMLElement {
    const outer = document.createElement("div");
    outer.className = "cm-collapsedLines";
    if (this.quiet) {
      outer.dataset.quiet = "";
      outer.setAttribute("aria-hidden", "true");
    } else {
      outer.setAttribute("role", "group");
    }
    const count = document.createElement("span");
    count.textContent = foldCount(this.lines);
    count.dataset.foldCount = String(this.lines);
    outer.append(count);
    for (const { how, text, label, arrow } of foldButtons(this.lines, this.top, this.bottom)) {
      const button = document.createElement("button");
      button.type = "button";
      if (arrow) {
        const mark = document.createElement("span");
        mark.setAttribute("aria-hidden", "true");
        mark.textContent = arrow;
        button.append(mark);
      }
      button.append(text);
      button.setAttribute("aria-label", label);
      button.dataset.reveal = how;
      if (this.quiet) button.tabIndex = -1;
      button.addEventListener("click", () => {
        revealFold(view, view.posAtDOM(outer), how);
        view.focus();
      });
      outer.append(button);
    }
    return outer;
  }
  override ignoreEvent(): boolean {
    return true;
  }
  override get estimatedHeight(): number {
    return 36;
  }
}

/** The gutter beside a fold bar takes the bar's colour (diffLook.ts), so the bar runs from the diff's edge. */
class FoldGutter extends GutterMarker {
  override elementClass = "cm-collapsedGutter";
}
const foldGutter = new FoldGutter();

/** Whether this state is side b of a `split`, whose bars leave the words to side a's. */
const quietSide = (state: EditorState): boolean => getChunks(state)?.side === "b" && state.facet(peerOf)() !== null;

const fold = (state: EditorState, first: number, last: number): Range<Decoration> =>
  Decoration.replace({ widget: new FoldWidget(last - first + 1, first === 1, last === state.doc.lines, quietSide(state)), block: true }).range(state.doc.line(first).from, state.doc.line(last).to);

/** The folds of the unchanged runs between the chunks of this view's state. */
function build(state: EditorState): DecorationSet {
  const info = getChunks(state);
  if (!info) return Decoration.none;
  const isA = info.side === "a";
  const folds: Range<Decoration>[] = [];
  let prevLine = 1;
  for (let i = 0; ; i++) {
    const chunk = info.chunks[i];
    const from = i ? prevLine + FOLD_MARGIN : 1;
    const to = chunk ? state.doc.lineAt(isA ? chunk.fromA : chunk.fromB).number - 1 - FOLD_MARGIN : state.doc.lines;
    if (to - from + 1 >= FOLD_MIN) folds.push(fold(state, from, to));
    if (!chunk) break;
    prevLine = state.doc.lineAt(Math.min(state.doc.length, isA ? chunk.toA : chunk.toB)).number;
  }
  return Decoration.set(folds);
}

/** The fold that starts at `key`, after revealing part of it. */
function revealed(deco: DecorationSet, state: EditorState, key: number, how: FoldReveal): DecorationSet {
  let to = -1;
  deco.between(key, key, (a, b) => {
    if (a === key) to = b;
  });
  if (to < 0) return deco;
  const first = state.doc.lineAt(key).number;
  const last = state.doc.lineAt(to).number;
  const add: Range<Decoration>[] = [];
  if (how === "up" && last - REVEAL >= first) add.push(fold(state, first, last - REVEAL));
  if (how === "down" && first + REVEAL <= last) add.push(fold(state, first + REVEAL, last));
  return deco.update({ filter: (a) => a !== key, add });
}

const foldsField = StateField.define<DecorationSet>({
  create: build,
  update(deco, tr) {
    let next = deco.map(tr.changes);
    for (const e of tr.effects) if (e.is(reveal)) next = revealed(next, tr.state, e.value.from, e.value.how);
    const now = getChunks(tr.state);
    if (next.size > 0 && now?.chunks !== getChunks(tr.startState)?.chunks) {
      const isA = now?.side === "a";
      const touching = new Set<number>();
      for (const chunk of now?.chunks ?? []) next.between(isA ? chunk.fromA : chunk.fromB, isA ? chunk.toA : chunk.toB, (from) => { touching.add(from); });
      if (touching.size > 0) next = next.update({ filter: (from) => !touching.has(from) });
    }
    return next;
  },
  provide: (f) => EditorView.decorations.from(f),
});

/** The folded runs of a view now, as first and last lines (1-based), in order. */
export function foldedLines(state: EditorState): { first: number; last: number }[] {
  const out: { first: number; last: number }[] = [];
  const deco = state.field(foldsField, false);
  deco?.between(0, state.doc.length, (from, to) => {
    out.push({ first: state.doc.lineAt(from).number, last: state.doc.lineAt(to).number });
  });
  return out;
}

/**
 * Adds the folds to both editors of `split` (`a` given) or to the one of `inline`, once their
 * chunks are known: each fold bar then reveals on both sides together.
 */
export function addCollapse(a: EditorView | null, b: EditorView): void {
  const barGutter = gutterWidgetClass.of((_view, widget) => (widget instanceof FoldWidget ? foldGutter : null));
  if (a) a.dispatch({ effects: StateEffect.appendConfig.of([peerOf.of(() => b), foldsField, barGutter]) });
  b.dispatch({ effects: StateEffect.appendConfig.of([peerOf.of(() => a), foldsField, barGutter]) });
}
