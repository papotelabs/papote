// Ctrl+K chords in the code editor (Ctrl+K Ctrl+F format the selection, Ctrl+K Ctrl+0 fold all,
// Ctrl+K Ctrl+J unfold all). Ctrl+K is the shell's own key, taken in capture to open the command
// palette (KeymapHost.tsx), so a chord cannot be a CodeMirror key sequence: the shell tells this
// module when Ctrl+K was pressed in an editor (`armChord`), and offers it the next key before
// anything else sees it (`takeChord`). The palette opens as it always does; a second key that is
// one of the view's chords closes it again and runs the chord, any other key lets it be.

import { Facet, type Extension } from "@codemirror/state";
import { EditorView, ViewPlugin } from "@codemirror/view";

/** A second key of a chord, as the shell names it (`Mod+F`), and what it runs; true when it did something. */
export interface Chord {
  key: string;
  run: (view: EditorView) => boolean;
}

const chords = Facet.define<Chord, readonly Chord[]>({ combine: (all) => all });

/** How long the second key may follow Ctrl+K, in milliseconds. */
export const CHORD_MS = 1500;

/** Adds second keys to Ctrl+K in the view. */
export function chordKeys(list: readonly Chord[]): Extension {
  return [chordHost, ...list.map((c) => chords.of(c))];
}

interface Pending {
  view: EditorView;
  until: number;
}

let pending: Pending | null = null;
const live = new Set<EditorView>();

/** Registers the view as one whose Ctrl+K may be a chord's start (one instance: it comes once with any chords). */
const chordHost: Extension = ViewPlugin.define((view) => {
  live.add(view);
  return { destroy: () => { live.delete(view); if (pending?.view === view) pending = null; } };
});

/** Ctrl+K pressed with `target` focused: when it is in an editor with chords, the next key may complete one. */
export function armChord(target: Element | null, now = Date.now()): void {
  pending = null;
  const dom = target?.closest<HTMLElement>(".cm-editor");
  const view = dom ? EditorView.findFromDOM(dom) : null;
  if (view && live.has(view) && view.state.facet(chords).length > 0) pending = { view, until: now + CHORD_MS };
}

/**
 * The key after Ctrl+K (`press`, as the shell names it, tested with `same`): when it completes a
 * chord of the view that Ctrl+K was pressed in, the function that focuses the view and runs it
 * (the shell closes the palette first), else null. Whatever the key is, the chord is over.
 */
export function takeChord(press: string, same: (a: string, b: string) => boolean, now = Date.now()): (() => void) | null {
  const p = pending;
  pending = null;
  if (!p || now > p.until || !live.has(p.view)) return null;
  const found = p.view.state.facet(chords).find((c) => same(press, c.key));
  if (!found) return null;
  const { view } = p;
  return () => { view.focus(); found.run(view); };
}
