// @vitest-environment jsdom
// The editor menu's "Ask about these lines" (editor/editorMenus.ts `askEntries`): offered on a
// selection only, when the view can ask, with the file lines and the text selected now.

import { EditorSelection, EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { afterEach, describe, expect, it, vi } from "vitest";
import { askEntries } from "../src/editor/editorMenus";

let view: EditorView | undefined;
afterEach(() => { view?.destroy(); view = undefined; });

function viewOf(doc: string, from: number, to: number): EditorView {
  view = new EditorView({ state: EditorState.create({ doc, selection: EditorSelection.single(from, to) }), parent: document.body });
  return view;
}

describe("askEntries", () => {
  it("offers nothing when the view cannot ask", () => {
    expect(askEntries(viewOf("one\ntwo\nthree", 0, 7), "a.txt", null)).toEqual([]);
  });

  it("offers nothing for an empty selection", () => {
    expect(askEntries(viewOf("one\ntwo", 2, 2), "a.txt", vi.fn())).toEqual([]);
  });

  it("asks with the file, the lines the selection covers and its text", () => {
    const ask = vi.fn();
    const entries = askEntries(viewOf("one\ntwo\nthree", 2, 9), "src/a.txt", ask);
    expect(entries).toHaveLength(1);
    expect(entries[0]).toMatchObject({ id: "editor.ask-about" });
    if (entries[0] === undefined || typeof entries[0] === "string" || !("run" in entries[0])) throw new Error("no runnable entry");
    entries[0].run();
    expect(ask).toHaveBeenCalledWith({ path: "src/a.txt", from: 1, to: 3, text: "e\ntwo\nt" });
  });

  it("reads the selection when the entry is made, not when it runs", () => {
    const ask = vi.fn();
    const v = viewOf("one\ntwo", 0, 3);
    const [entry] = askEntries(v, "a.txt", ask);
    v.dispatch({ selection: EditorSelection.single(4, 7) });
    if (entry === undefined || typeof entry === "string" || !("run" in entry)) throw new Error("no runnable entry");
    entry.run();
    expect(ask).toHaveBeenCalledWith({ path: "a.txt", from: 1, to: 1, text: "one" });
  });
});
