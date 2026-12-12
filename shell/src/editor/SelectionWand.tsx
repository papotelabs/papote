// The wand that floats under the code editor's selection (wiki: Prepared conversations › The wand
// button, decided 2026-11-27; mockup prepared-conversations-files `.pc-float`): shown while the
// main selection is not empty and the editor's `menu` place offers a visible preset, at the left of
// the text just below the selection's last line, kept inside the editor while the selection is on
// screen and gone when it is scrolled away or cleared. A press is the WandButton's: one preset
// starts at once, more open their list. The selected text is read at the press, not on every
// selection change. Keyboard: Tab reaches it after the text (Escape then Tab leaves CodeMirror), and
// the Menu key or Shift+F10 in the text offers the same presets.

import type { EditorView } from "@codemirror/view";
import { createMemo, createSignal, createEffect, on, Show } from "solid-js";
import { prt } from "../state/preparedStrings";
import { WandButton } from "../ui/plugins/WandButton";
import { cx } from "../ui/lib/native";
import type { EditorPlace } from "./selectionPresets";
import { selectionLines, selectionText } from "./selectionFacts";

/** The button's room under the line, in pixels (44 px on a phone): kept this far from the editor's bottom. */
const ROOM = 46;

/** Floats over the text: a small framed button, as the mockup's `.pc-float`. */
const FLOAT = "absolute z-10";
const BUTTON = cx(
  // Small above a phone; a phone keeps the 44 px touch target.
  "regular:inline-[1.6rem]! regular:block-[1.6rem]! rounded-sm! border-border-strong! bg-surface! shadow-pop hover:bg-surface-2!",
  "focus-visible:outline-2 focus-visible:outline-accent",
);

interface Spot {
  top: number;
  left: number;
}

/**
 * Where the button goes, relative to the editor's box (`.ui-code-editor`, positioned): below the
 * selection's last line, clamped into the scroller; null when the selection is off screen.
 */
function spotOf(v: EditorView, to: number, from: number): Spot | null {
  const box = v.dom.closest(".ui-code-editor")?.getBoundingClientRect();
  if (!box) return null;
  const scroller = v.scrollDOM.getBoundingClientRect();
  const first = v.lineBlockAt(from);
  const last = v.lineBlockAt(to);
  const top = first.top + v.documentTop;
  const bottom = last.bottom + v.documentTop;
  if (bottom < scroller.top || top > scroller.bottom) return null;
  const below = Math.min(Math.max(bottom + 2, scroller.top + 2), scroller.bottom - ROOM);
  // The text's left edge, or the gutter's right one once the text is scrolled sideways.
  const gutter = v.dom.querySelector(".cm-gutters")?.getBoundingClientRect().right ?? scroller.left;
  const left = Math.max(v.contentDOM.getBoundingClientRect().left, gutter) + 6;
  return { top: below - box.top, left: left - box.left };
}

export function SelectionWand(props: {
  view: EditorView;
  place: EditorPlace;
  path: string;
  /** Bumped when the selection, the viewport, the geometry or the scroll moves. */
  tick: () => number;
}) {
  const lines = createMemo(() => {
    props.tick();
    return selectionLines(props.view.state, props.path);
  });
  const [spot, setSpot] = createSignal<Spot | null>(null);
  // Read the layout in CodeMirror's measure phase, never in the middle of its update. `lines` is a
  // new object at every tick, so this runs on each.
  createEffect(on(lines, (l) => {
    if (l === null) {
      setSpot(null);
      return;
    }
    const v = props.view;
    v.requestMeasure({
      key: spotKey,
      read: (view) => {
        const main = view.state.selection.main;
        if (main.empty) return null;
        // The last line counted is the one before a selection that ends at a line's start.
        const end = view.state.doc.lineAt(main.to);
        const to = end.from === main.to && end.from > view.state.doc.lineAt(main.from).from ? main.to - 1 : main.to;
        return spotOf(view, to, main.from);
      },
      write: (s) => { setSpot(s); },
    });
  }));
  // A copy of the facts for the preset list; the text itself is read when the wand is pressed.
  const context = createMemo(() => {
    const l = lines();
    return l === null ? null : { ...l, selection: "" };
  });
  return (
    <Show when={context() !== null ? spot() : null}>
      {(s) => (
        <div class={FLOAT} style={{ top: `${s().top}px`, left: `${s().left}px` }} data-selection-wand="">
          <WandButton
            workspace={props.place.workspace}
            place={props.place.place}
            context={context() ?? {}}
            owner={props.place.owner}
            fill={() => ({ selection: selectionText(props.view.state) })}
            label={prt("wand.lines", { lines: lines()?.lines ?? "" })}
            class={BUTTON}
          />
        </div>
      )}
    </Show>
  );
}

/** One pending measure per view: a newer request replaces the older. */
const spotKey = {};
