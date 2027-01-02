// Keeping the two editors of a `split` `ui-diff` level once long lines wrap. `@codemirror/merge`
// levels the sides only where an unchanged run starts; inside the run it counts on equal lines
// being equally high. Two things break that with wrapped lines, and are mended here:
//
// - The text is not as wide on both sides, so equal lines wrap at different columns: a's line
//   numbers may have fewer digits, and b alone has the IDE layer's gutter columns. Each side gets
//   one more gutter column, empty, as wide as what its own columns lack to match the other side's,
//   measured in CodeMirror's own measure cycle. A column, not a padding: the gutter beside a fold
//   bar is drawn in it too.
// - The library drops a re-levelling: any transaction without a text change (moving to a change,
//   its own spacers) books a frame that levels only "if something moved", and until that frame
//   runs, the heights CodeMirror measures meanwhile (wrapped lines are only estimated before they
//   are drawn) are not levelled at all. So after a jump to a far change the sides stayed some
//   pixels apart until the next scroll. Every height or viewport change asks for a levelling that
//   must run (`reconfigure` with nothing to change does exactly that).

import type { MergeView } from "@codemirror/merge";
import { Prec, StateEffect } from "@codemirror/state";
import { gutter, ViewPlugin, type EditorView, type ViewUpdate } from "@codemirror/view";

const SPACER = "cm-levelGutter";

interface Gutters {
  /** The empty column this module sizes. */
  spacer: HTMLElement;
  /** What the side's own columns and their border take. */
  own: number;
}

function guttersOf(view: EditorView): Gutters | null {
  const box = view.dom.querySelector<HTMLElement>(".cm-gutters");
  const spacer = box?.querySelector<HTMLElement>(`.${SPACER}`);
  if (!box || !spacer) return null;
  let own = box.offsetWidth - box.clientWidth;
  for (const column of box.children) if (column !== spacer) own += column.getBoundingClientRect().width;
  return { spacer, own };
}

const px = (width: number): string => `${Math.round(Math.max(0, width) * 100) / 100}px`;

/** Keeps the two sides of `merge` level for as long as it lives: the same text width, and a levelling after every height change. */
export function levelSides(merge: MergeView): void {
  const { a, b } = merge;
  const measure = {
    key: levelSides,
    read: (): [Gutters, Gutters] | null => {
      const [ga, gb] = [guttersOf(a), guttersOf(b)];
      return ga && gb ? [ga, gb] : null;
    },
    write: (sides: [Gutters, Gutters] | null): void => {
      if (!sides) return;
      const widest = Math.max(sides[0].own, sides[1].own);
      for (const { spacer, own } of sides) {
        const width = px(widest - own);
        // Written only when it differs: the write changes the geometry, which asks for this measure again.
        if (spacer.style.inlineSize !== width) spacer.style.inlineSize = width;
      }
    },
  };
  const watch = ViewPlugin.define(() => ({
    update(u: ViewUpdate): void {
      if (u.geometryChanged || u.docChanged || u.viewportChanged) a.requestMeasure(measure);
      // It ends by itself: a levelling that changes no spacer changes no height.
      if (u.heightChanged || u.viewportChanged) merge.reconfigure({});
    },
  }));
  // First of the columns, so the room is at the diff's edge and the line numbers stay by their text.
  const column = Prec.highest(gutter({ class: SPACER }));
  for (const view of [a, b]) view.dispatch({ effects: StateEffect.appendConfig.of([column, watch]) });
  a.requestMeasure(measure);
}
