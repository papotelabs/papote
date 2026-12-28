// @vitest-environment jsdom
// Format, inlay hints and folding (wiki: Code editor widget, "Extension points"): what the three
// slots' answers become (placed hints and folds, the formatter's edits), how the drawn editor
// shows them (the widgets, the option and Ctrl+Alt, the folds and their keys), Shift+Alt+F and the
// menu's items with one undo step and their notes, and the Ctrl+K chords.

import { history, undo } from "@codemirror/commands";
import { foldAll, foldable, foldedRanges, unfoldAll } from "@codemirror/language";
import { EditorState, Text } from "@codemirror/state";
import { EditorView, runScopeHandlers } from "@codemirror/view";
import { afterEach, describe, expect, it, vi } from "vitest";
import { CHORD_MS, armChord, takeChord } from "../src/editor/chords";
import { chordKeys } from "../src/editor/chordKeys";
import { codeFolding, contributedFold } from "../src/editor/codeFolding";
import { codeFormat, formatActionsOf, formatEntries, indentationOf } from "../src/editor/codeFormat";
import { codeHints, hintDecorations, inlayHintsOn } from "../src/editor/codeHints";
import { codeRefactor } from "../src/editor/codeRefactor";
import type { PlaceClient } from "../src/editor/extensionClient";
import { extensionField, setMarks } from "../src/editor/extensionField";
import { contributorOf, formatOf, marksOf, slotNameOf, type FormatAnswer } from "../src/editor/extensionItems";
import type { MenuEntry } from "../src/ui/lib/contextMenu";

const frame = (text: string) => ({ doc: Text.of(text.split("\n")), toBuffer: null });
const at = (line: number, col: number) => ({ line, col });
const fmt = (extra: Record<string, unknown>) => ({ slot: "files.editor.format", plugin: "prettier", priority: 1, ...extra });
const edit = (l1: number, c1: number, l2: number, c2: number, insert: string) => ({ from: at(l1, c1), to: at(l2, c2), insert });
const by = (slot: string, priority = 1) => {
  const c = contributorOf({ slot: `files.editor.${slot}`, plugin: "ts", priority }, true);
  if (!c) throw new Error("no contributor");
  return c;
};

const TEXT = "import a from 'a';\nfunction run(x) {\n  return x;\n}\nrun(1);";

describe("the slots' names", () => {
  it("reads the kebab-case ids of the new slots", () => {
    expect(slotNameOf("files.editor.inlay-hints")).toBe("inlayHints");
    expect(slotNameOf("files.editor.folding")).toBe("folding");
    expect(slotNameOf("files.editor.format")).toBe("format");
    expect(slotNameOf("files.editor.type-definition")).toBe("typeDefinition");
    expect(slotNameOf("files.editor.inlay-")).toBeNull();
  });
});

describe("inlay hints and folds, placed", () => {
  it("places a hint at its position with its kind, padding and tooltip, and drops a malformed one", () => {
    const m = marksOf(by("inlayHints"), [
      { at: at(2, 12), label: ": number", kind: "type", paddingLeft: true, tooltip: "number" },
      { at: at(5, 4), label: "x:", kind: "parameter", paddingRight: true },
      { at: at(99, 0), label: "off" },
      { at: at(1, 0) },
      "x",
    ], frame(TEXT));
    expect(m.hints).toEqual([
      { pos: 31, label: ": number", kind: "type", paddingLeft: true, paddingRight: false, tooltip: "number" },
      { pos: 55, label: "x:", kind: "parameter", paddingLeft: false, paddingRight: true, tooltip: null },
    ]);
  });

  it("places a fold from its first line's start to its last line's end, and drops one that folds nothing", () => {
    const m = marksOf(by("folding"), [{ from: 2, to: 4, kind: "region" }, { from: 4, to: 4 }, { from: 0, to: 3 }, { from: 5, to: 9 }, { from: 2, to: 99, kind: "x" }], frame(TEXT));
    expect(m.folds).toEqual([
      { from: 19, to: 50, kind: "region" },
      { from: 19, to: 58, kind: null },
    ]);
  });
});

describe("the formatter's answer", () => {
  it("takes the best contributor's edits, sorted, without those that change nothing", () => {
    const answer = formatOf([
      fmt({ priority: 0, plugin: "low", items: [edit(1, 0, 1, 6, "export")] }),
      fmt({ priority: 5, items: [edit(5, 0, 5, 3, "run"), edit(1, 7, 1, 8, "b"), edit(3, 2, 3, 8, "return")] }),
    ], frame(TEXT));
    expect(answer).toEqual({ edits: [{ from: 7, to: 8, insert: "b" }], formatters: 2, bad: false });
  });

  it("says nothing was formatted when a contributor answers with no edit, and that no formatter answered when none does", () => {
    expect(formatOf([fmt({ items: [] })], frame(TEXT))).toEqual({ edits: [], formatters: 1, bad: false });
    expect(formatOf([], frame(TEXT))).toEqual({ edits: [], formatters: 0, bad: false });
    expect(formatOf([{ slot: "files.editor.hover", plugin: "x", items: [edit(1, 0, 1, 1, "x")] }], frame(TEXT)).formatters).toBe(0);
  });

  it("refuses overlapping or malformed edits as a whole", () => {
    expect(formatOf([fmt({ items: [edit(1, 0, 1, 5, "a"), edit(1, 3, 1, 8, "b")] })], frame(TEXT)).bad).toBe(true);
    expect(formatOf([fmt({ items: [edit(1, 0, 1, 1, "a"), { from: at(2, 0) }] })], frame(TEXT))).toMatchObject({ bad: true, edits: [] });
    expect(formatOf([fmt({ items: [edit(9, 0, 9, 1, "a")] })], frame(TEXT)).bad).toBe(true);
  });
});

const views: EditorView[] = [];
afterEach(() => { for (const v of views.splice(0)) v.destroy(); document.body.innerHTML = ""; vi.useRealTimers(); });
const settle = async () => { for (let i = 0; i < 10; i++) await Promise.resolve(); };

describe("inlay hints, drawn", () => {
  function draw(extra: ReturnType<typeof inlayHintsOn.of>[] = []): EditorView {
    const view = new EditorView({ state: EditorState.create({ doc: TEXT, extensions: [extensionField, codeHints(), ...extra] }), parent: document.body });
    views.push(view);
    const marks = marksOf(by("inlayHints"), [{ at: at(2, 12), label: ": number", kind: "type", paddingLeft: true, tooltip: "the type" }, { at: at(5, 4), label: "x:", kind: "parameter" }], frame(TEXT));
    view.dispatch({ effects: setMarks.of(marks) });
    return view;
  }
  const hints = (v: EditorView) => Array.from(v.dom.querySelectorAll<HTMLElement>(".cm-inlay"));

  it("draws each hint inline, with its class, tooltip and no text of the file's", () => {
    const view = draw();
    const found = hints(view);
    expect(found.map((h) => h.textContent)).toEqual([": number", "x:"]);
    expect(found[0]?.className).toContain("cm-inlay-type");
    expect(found[0]?.className).toContain("cm-inlay-pl");
    expect(found[0]?.title).toBe("the type");
    expect(found[1]?.className).toContain("cm-inlay-parameter");
    expect(view.state.doc.toString()).toBe(TEXT);
  });

  it("moves with the text: a type hint stays after what is typed at its place, a parameter hint before", () => {
    const view = draw();
    view.dispatch({ changes: [{ from: 31, insert: "Z" }, { from: 55, insert: "Y" }] });
    expect(hintDecorations(view.state).size).toBe(2);
    const cursor = hintDecorations(view.state).iter();
    const first = cursor.from;
    cursor.next();
    expect([first, cursor.from]).toEqual([32, 56]);
  });

  it("is off with the option, and Ctrl+Alt held shows them meanwhile", () => {
    const view = draw([inlayHintsOn.of(false)]);
    expect(hints(view)).toHaveLength(0);
    view.contentDOM.dispatchEvent(new KeyboardEvent("keydown", { key: "Alt", ctrlKey: true, altKey: true, bubbles: true }));
    expect(hints(view)).toHaveLength(2);
    view.contentDOM.dispatchEvent(new KeyboardEvent("keyup", { key: "Alt", bubbles: true }));
    expect(hints(view)).toHaveLength(0);
  });
});

describe("folding", () => {
  function draw(panels = true, folds: unknown[] = [{ from: 2, to: 4 }]): EditorView {
    const view = new EditorView({ state: EditorState.create({ doc: TEXT, extensions: [extensionField, codeFolding(panels)] }), parent: document.body });
    views.push(view);
    view.dispatch({ effects: setMarks.of(marksOf(by("folding"), folds, frame(TEXT))) });
    return view;
  }

  it("folds what a contributor said, from the end of its first line", () => {
    const view = draw();
    expect(contributedFold(view.state, 19, 36)).toEqual({ from: 36, to: 50 });
    expect(contributedFold(view.state, 0, 18)).toBeNull();
    expect(foldable(view.state, 19, 36)).toEqual({ from: 36, to: 50 });
  });

  it("follows the text through edits", () => {
    const view = draw();
    view.dispatch({ changes: { from: 0, insert: "// x\n" } });
    expect(contributedFold(view.state, 24, 41)).toEqual({ from: 41, to: 55 });
  });

  it("Ctrl+Shift+[ folds at the cursor, Ctrl+Shift+] unfolds, fold all and unfold all work, and the folds stay in the state", () => {
    const view = draw();
    view.dispatch({ selection: { anchor: 25 } });
    expect(runScopeHandlers(view, new KeyboardEvent("keydown", { key: "[", ctrlKey: true, shiftKey: true }), "editor")).toBe(true);
    expect(foldedRanges(view.state).size).toBe(1);
    expect(runScopeHandlers(view, new KeyboardEvent("keydown", { key: "]", ctrlKey: true, shiftKey: true }), "editor")).toBe(true);
    expect(foldedRanges(view.state).size).toBe(0);
    foldAll(view);
    expect(foldedRanges(view.state).size).toBe(1);
    // Another view of the same state keeps them (a document shown again).
    const again = new EditorView({ state: view.state, parent: document.body });
    views.push(again);
    expect(foldedRanges(again.state).size).toBe(1);
    unfoldAll(again);
    expect(foldedRanges(again.state).size).toBe(0);
  });

  it("draws a fold gutter, but not on a diff side (its lines stay level)", () => {
    expect(draw().dom.querySelector(".cm-foldGutter")).not.toBeNull();
    expect(draw(false).dom.querySelector(".cm-foldGutter")).toBeNull();
  });
});

describe("Format document and Format selection", () => {
  interface Fake {
    client: PlaceClient;
    asks: { range: { from: number; to: number } | null; options: unknown }[];
    events: [string, unknown][];
  }

  function fake(answer: FormatAnswer | null, slots = ["format"]): Fake {
    const f: Fake = { client: null as unknown as PlaceClient, asks: [], events: [] };
    f.client = {
      path: "a.ts",
      slotId: (n: string) => (slots.includes(n) ? `files.editor.${n}` : null),
      format: (range: { from: number; to: number } | null, options: unknown) => { f.asks.push({ range, options }); return Promise.resolve(answer); },
    } as unknown as PlaceClient;
    return f;
  }

  function draw(f: Fake, readOnly = false): EditorView {
    const view = new EditorView({
      state: EditorState.create({ doc: TEXT, extensions: [history(), EditorState.readOnly.of(readOnly), EditorState.tabSize.of(2), codeRefactor(f.client, () => undefined), codeFormat(f.client, (n, p) => { f.events.push([n, p]); })] }),
      parent: document.body,
    });
    views.push(view);
    return view;
  }

  const shiftAltF = new KeyboardEvent("keydown", { key: "f", altKey: true, shiftKey: true });
  const answer = (...edits: { from: number; to: number; insert: string }[]): FormatAnswer => ({ edits, formatters: 1, bad: false });

  it("Shift+Alt+F asks for the whole text with the indentation and applies the edits as one undo step", async () => {
    const f = fake(answer({ from: 7, to: 8, insert: "bb" }, { from: 0, to: 0, insert: "// x\n" }));
    const view = draw(f);
    expect(runScopeHandlers(view, shiftAltF, "editor")).toBe(true);
    await settle();
    expect(f.asks).toEqual([{ range: null, options: { tabSize: 2, insertSpaces: true } }]);
    expect(view.state.doc.toString()).toBe(`// x\n${TEXT.slice(0, 7)}bb${TEXT.slice(8)}`);
    undo(view);
    expect(view.state.doc.toString()).toBe(TEXT);
  });

  it("formats the selection only, and asks for a selection when there is none", async () => {
    const f = fake(answer({ from: 7, to: 8, insert: "b" }));
    const view = draw(f);
    formatActionsOf(view)?.run(view, true);
    await settle();
    expect(f.asks).toEqual([]);
    expect(view.dom.querySelector("[role=status]")?.textContent).toBe("Select the text to format");
    view.dispatch({ selection: { anchor: 0, head: 18 } });
    formatActionsOf(view)?.run(view, true);
    await settle();
    expect(f.asks[0]?.range).toEqual({ from: 0, to: 18 });
  });

  it("says \"Nothing to format\" or that no formatter answers, and changes nothing", async () => {
    const view = draw(fake(answer()));
    formatActionsOf(view)?.run(view, false);
    await settle();
    expect(view.dom.querySelector("[role=status]")?.textContent).toBe("Nothing to format");
    const none = draw(fake({ edits: [], formatters: 0, bad: false }));
    formatActionsOf(none)?.run(none, false);
    await settle();
    expect(none.dom.querySelector("[role=status]")?.textContent).toBe("No formatter for this file");
    expect(none.state.doc.toString()).toBe(TEXT);
  });

  it("tells the view the edits are bad, and drops an answer for a text that moved", async () => {
    const f = fake({ edits: [], formatters: 1, bad: true });
    const view = draw(f);
    formatActionsOf(view)?.run(view, false);
    await settle();
    expect(f.events).toEqual([["error", { code: "bad-edits", message: "The formatter's edits do not fit the text: nothing was changed." }]]);

    let reply: (a: FormatAnswer) => void = () => undefined;
    const slow = fake(null);
    slow.client.format = () => new Promise((r) => { reply = r; });
    const moved = draw(slow);
    formatActionsOf(moved)?.run(moved, false);
    moved.dispatch({ changes: { from: 0, insert: "x" } });
    reply(answer({ from: 0, to: 1, insert: "y" }));
    await settle();
    expect(moved.state.doc.toString()).toBe(`x${TEXT}`);
  });

  it("does nothing in a read-only text, or without the slot, and its keys fall through", () => {
    const ro = draw(fake(answer()), true);
    expect(runScopeHandlers(ro, shiftAltF, "editor")).toBe(false);
    expect(formatEntries(ro)).toEqual([]);
    const without = draw(fake(answer(), []));
    expect(runScopeHandlers(without, shiftAltF, "editor")).toBe(false);
    expect(formatEntries(without)).toEqual([]);
  });

  it("offers Format document in the menu, Format selection while text is selected", () => {
    const view = draw(fake(answer()));
    const real = (entries: MenuEntry[]) => entries.filter((e): e is Extract<MenuEntry, { run: unknown }> => e !== "separator" && "run" in e);
    expect(real(formatEntries(view, false)).map((e) => [e.label, e.keys])).toEqual([["Format document", "Shift Alt F"]]);
    view.dispatch({ selection: { anchor: 0, head: 5 } });
    expect(real(formatEntries(view, false)).map((e) => e.label)).toEqual(["Format document", "Format selection"]);
  });

  it("reads the indentation from the editor", () => {
    expect(indentationOf(draw(fake(null)))).toEqual({ tabSize: 2, insertSpaces: true });
  });
});

describe("the Ctrl+K chords", () => {
  const same = (a: string, b: string) => a === b;

  function draw(f: { asks: unknown[]; client: PlaceClient }): EditorView {
    const view = new EditorView({
      state: EditorState.create({ doc: TEXT, extensions: [extensionField, codeRefactor(f.client, () => undefined), codeFormat(f.client, () => undefined), codeFolding(true)] }),
      parent: document.body,
    });
    views.push(view);
    return view;
  }
  const client = (): { asks: unknown[]; client: PlaceClient } => {
    const asks: unknown[] = [];
    return { asks, client: { path: "a.ts", slotId: (n: string) => (n === "format" ? "files.editor.format" : null), format: (range: unknown) => { asks.push(range); return Promise.resolve({ edits: [], formatters: 1, bad: false }); } } as unknown as PlaceClient };
  };

  it("Ctrl+K Ctrl+F formats the selection, Ctrl+K Ctrl+0 and Ctrl+K Ctrl+J fold and unfold all", async () => {
    const f = client();
    const view = draw(f);
    view.dispatch({ selection: { anchor: 0, head: 5 } });
    armChord(view.contentDOM);
    const run = takeChord("Mod+F", same);
    expect(run).not.toBeNull();
    run?.();
    await settle();
    expect(f.asks).toEqual([{ from: 0, to: 5 }]);
    armChord(view.contentDOM);
    expect(takeChord("Mod+0", same)).not.toBeNull();
    armChord(view.contentDOM);
    expect(takeChord("Mod+J", same)).not.toBeNull();
  });

  it("is over after any key, after a pause, outside an editor, and for a key that is no chord", () => {
    const view = draw(client());
    armChord(view.contentDOM);
    expect(takeChord("Mod+Q", same)).toBeNull();
    expect(takeChord("Mod+F", same)).toBeNull();
    armChord(view.contentDOM, 1000);
    expect(takeChord("Mod+F", same, 1000 + CHORD_MS + 1)).toBeNull();
    armChord(document.body);
    expect(takeChord("Mod+F", same)).toBeNull();
  });

  it("leaves the registry when its view is destroyed, which clears a pending chord", () => {
    const run = vi.fn(() => true);
    const view = new EditorView({ state: EditorState.create({ doc: TEXT, extensions: [chordKeys([{ key: "Mod+F", run }])] }), parent: document.body });
    armChord(view.contentDOM);
    const dom = view.dom;
    view.destroy();
    expect(takeChord("Mod+F", same)).toBeNull();
    document.body.append(dom);
    armChord(dom.querySelector(".cm-content"));
    expect(takeChord("Mod+F", same)).toBeNull();
    expect(run).not.toHaveBeenCalled();
  });
});
