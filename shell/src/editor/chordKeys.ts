// The editor's side of the Ctrl+K chords: the extension that adds second keys to a view and
// registers the view with the shell's chord registry (chords.ts, which holds no CodeMirror).

import { Facet, type Extension } from "@codemirror/state";
import { ViewPlugin, type EditorView } from "@codemirror/view";
import { registerChordHost } from "./chords";

/** A second key of a chord, as the shell names it (`Mod+F`), and what it runs; true when it did something. */
export interface Chord {
  key: string;
  run: (view: EditorView) => boolean;
}

const chords = Facet.define<Chord, readonly Chord[]>({ combine: (all) => all });

/** Registers the view as one whose Ctrl+K may be a chord's start (one instance: it comes once with any chords). */
const chordHost: Extension = ViewPlugin.define((view) => {
  const unregister = registerChordHost(view.dom, {
    keys: () => view.state.facet(chords).map((c) => c.key),
    run: (key) => view.state.facet(chords).find((c) => c.key === key)?.run(view) ?? false,
    focus: () => { view.focus(); },
  });
  return { destroy: unregister };
});

/** Adds second keys to Ctrl+K in the view. */
export function chordKeys(list: readonly Chord[]): Extension {
  return [chordHost, ...list.map((c) => chords.of(c))];
}
