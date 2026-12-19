// @vitest-environment jsdom
// The symbols (wiki: Code editor widget, "Extension points"): what the `symbols` and `highlights`
// slots' answers become, the path at the cursor, the filter of Go to symbol, how the document's
// client asks, and the drawn flows: the occurrences marked when the cursor rests and cleared by an
// edit, the breadcrumbs and their sibling lists, Ctrl+Shift+O with its preview, and the event.

import { EditorState, Text } from "@codemirror/state";
import { EditorView, runScopeHandlers } from "@codemirror/view";
import type { SymbolItem } from "@papote/plugin";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { HIGHLIGHT_MS, SYMBOLS_EVENT_MS, codeSymbols, jumpToSymbol } from "../src/editor/codeSymbols";
import { EditorDocument, type Call } from "../src/editor/document";
import { extensionClientOf, type PlaceClient } from "../src/editor/extensionClient";
import { extensionField, setMarks, symbolsOf } from "../src/editor/extensionField";
import { contributorOf, highlightsOf, marksOf, type HighlightMark } from "../src/editor/extensionItems";
import { loadDocument } from "../src/editor/session";
import { crumbsAt, filterSymbols, flatten, itemsOf, matchScore, symbolAt } from "../src/editor/symbolsModel";

const at = (line: number, col: number) => ({ line, col });
const range = (a: [number, number], b: [number, number]) => ({ from: at(...a), to: at(...b) });
const frame = (text: string) => ({ doc: Text.of(text.split("\n")), toBuffer: null });
const symbols = (extra: Record<string, unknown>) => ({ slot: "files.editor.symbols", plugin: "ts", priority: 1, ...extra });
const highlights = (extra: Record<string, unknown>) => ({ slot: "files.editor.highlights", plugin: "ts", priority: 1, ...extra });

const TEXT = "class A {\n  run() {\n    return 1;\n  }\n  stop() {}\n}\nfunction free() {}\nrun(); run();";

const ITEMS: SymbolItem[] = [
  {
    name: "A", kind: "class", range: range([1, 0], [6, 1]), selection: range([1, 6], [1, 7]),
    children: [
      { name: "run", kind: "method", detail: "(): number", range: range([2, 2], [4, 3]), selection: range([2, 2], [2, 5]) },
      { name: "stop", kind: "method", range: range([5, 2], [5, 11]), selection: range([5, 2], [5, 6]) },
    ],
  },
  { name: "free", kind: "function", range: range([7, 0], [7, 17]), selection: range([7, 9], [7, 13]) },
];

/** The marks the symbols slot's answer becomes in `text`. */
function marksFor(items: unknown, text = TEXT) {
  const by = contributorOf(symbols({ items }), true);
  if (!by) throw new Error("no contributor");
  return marksOf(by, items, frame(text));
}

describe("the symbols read from an answer", () => {
  it("nests the symbols and places them in the buffer", () => {
    const [a, free] = marksFor(ITEMS).symbols;
    expect(a).toMatchObject({ name: "A", kind: "class", from: 0, selFrom: 6, selTo: 7 });
    expect(a?.children.map((c) => [c.name, c.detail])).toEqual([["run", "(): number"], ["stop", null]]);
    expect(free).toMatchObject({ name: "free", kind: "function", children: [] });
  });

  it("leaves out what is malformed, falls back on the range for a missing selection and on `variable` for an unknown kind", () => {
    const marks = marksFor([null, "x", { name: "", kind: "class", range: range([1, 0], [1, 1]) }, { name: "n", kind: "class" }, { name: "lone", kind: "weird", range: range([1, 0], [1, 5]) }, { name: "far", kind: "class", range: range([99, 0], [99, 1]) }]);
    expect(marks.symbols.map((s) => [s.name, s.kind, s.selFrom, s.selTo])).toEqual([["lone", "variable", 0, 5]]);
  });

  it("cuts a runaway nesting", () => {
    let item: Record<string, unknown> = { name: "leaf", kind: "class", range: range([1, 0], [1, 1]) };
    for (let i = 0; i < 40; i++) item = { name: `n${i}`, kind: "class", range: range([1, 0], [1, 1]), children: [item] };
    expect(flatten(marksFor([item]).symbols).length).toBeLessThanOrEqual(26);
  });

  it("is empty for the other slots", () => {
    const by = contributorOf({ slot: "files.editor.lens", plugin: "x", items: [] }, true);
    expect(by && marksOf(by, ITEMS, frame(TEXT)).symbols).toEqual([]);
  });
});

describe("the path at the cursor", () => {
  const marks = marksFor(ITEMS).symbols;
  const pos = (line: number, col: number) => Text.of(TEXT.split("\n")).line(line).from + col;

  it("is the symbols the cursor is in, outermost first, each with its siblings", () => {
    const crumbs = crumbsAt(marks, pos(3, 6));
    expect(crumbs.map((c) => c.mark.name)).toEqual(["A", "run"]);
    expect(crumbs[1]?.siblings.map((s) => s.name)).toEqual(["run", "stop"]);
    expect(crumbs[0]?.siblings.map((s) => s.name)).toEqual(["A", "free"]);
  });

  it("is empty outside every symbol, and symbolAt gives the innermost", () => {
    expect(crumbsAt(marks, pos(8, 2))).toEqual([]);
    expect(symbolAt(marks, pos(5, 4))?.name).toBe("stop");
    expect(symbolAt(marks, pos(1, 0))?.name).toBe("A");
  });

  it("follows the symbols through edits", () => {
    const state = EditorState.create({ doc: TEXT, extensions: [extensionField] }).update({ effects: setMarks.of(marksFor(ITEMS)) }).state;
    const edited = state.update({ changes: { from: 0, insert: "// top\n" } }).state;
    expect(symbolsOf(edited)[0]).toMatchObject({ from: 7, selFrom: 13 });
    expect(itemsOf(edited, symbolsOf(edited))[0]?.selection).toEqual(range([2, 6], [2, 7]));
  });
});

describe("the filter of Go to symbol", () => {
  const all = flatten(marksFor(ITEMS).symbols);

  it("lists every symbol, children after their parent, in document order, when nothing is typed", () => {
    expect(filterSymbols(all, "").map((f) => f.mark.name)).toEqual(["A", "run", "stop", "free"]);
    expect(all.map((f) => f.depth)).toEqual([0, 1, 1, 0]);
    expect(all[1]?.parents).toEqual(["A"]);
  });

  it("keeps the names that hold the letters in order, the best first", () => {
    expect(filterSymbols(all, "fr").map((f) => f.mark.name)).toEqual(["free"]);
    expect(filterSymbols(all, "S").map((f) => f.mark.name)).toEqual(["stop"]);
    expect(filterSymbols(all, "zz")).toEqual([]);
    expect(matchScore("runner", "run")).toBeGreaterThan(matchScore("prerun", "run") ?? 0);
    expect(matchScore("abc", "ca")).toBeNull();
  });
});

describe("the occurrences read from an answer", () => {
  it("places the ranges, with their kind, from the best contributor that has any", () => {
    const marks = highlightsOf([
      highlights({ priority: 0, plugin: "low", items: [{ from: at(1, 0), to: at(1, 1) }] }),
      highlights({ priority: 9, plugin: "ts", items: [{ from: at(8, 5), to: at(8, 8), kind: "write" }, { from: at(8, 0), to: at(8, 3), kind: "read" }, { from: at(8, 0), to: at(8, 0) }, "x", { from: at(99, 0), to: at(99, 1) }] }),
    ], frame(TEXT));
    expect(marks.map((m) => [m.kind, m.to - m.from])).toEqual([["read", 3], ["write", 3]]);
  });

  it("is empty when no contributor has any", () => {
    expect(highlightsOf([highlights({ items: [] }), { slot: "files.editor.hover", plugin: "x", items: [{ from: at(1, 0), to: at(1, 1) }] }], frame(TEXT))).toEqual([]);
  });
});

describe("the document's client", () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });
  const settle = async () => { for (let i = 0; i < 10; i++) await Promise.resolve(); };

  it("keeps a pushed answer's symbols in the state, and asks the occurrences at a position", async () => {
    const calls: Record<string, unknown>[] = [];
    const call: Call = (handler, args) => {
      if (handler === "ed.open") return Promise.resolve({ version: "v1", size: TEXT.length, lines: 8, eol: "\n", encoding: "utf-8", mode: "buffer", text: TEXT });
      calls.push(args);
      if (args.slot === "files.editor.symbols") return Promise.resolve({ results: [symbols({ items: ITEMS })] });
      return Promise.resolve({ results: [highlights({ rev: args.rev, items: [{ from: at(8, 0), to: at(8, 3), kind: "read" }] })] });
    };
    const doc = new EditorDocument("k", "a.ts", "ed", call);
    const client = extensionClientOf(doc);
    client.configure({ slots: ["files.editor.symbols", "files.editor.highlights"], debounceMs: 300, maxKB: 1024, readOnly: false });
    await loadDocument(doc);
    await settle();
    expect(doc.state && symbolsOf(doc.state).map((s) => s.name)).toEqual(["A", "free"]);
    expect(calls.some((a) => a.slot === "files.editor.highlights")).toBe(false);
    const marks = await client.highlights(TEXT.indexOf("run();"));
    expect(marks).toEqual([{ from: TEXT.indexOf("run();"), to: TEXT.indexOf("run();") + 3, kind: "read" }]);
    expect(calls.at(-1)).toMatchObject({ slot: "files.editor.highlights", position: at(8, 0) });
  });

  it("asks nothing for a slot the node did not offer", async () => {
    const call: Call = (handler) => Promise.resolve(handler === "ed.open" ? { version: "v1", size: 1, lines: 1, eol: "\n", encoding: "utf-8", mode: "buffer", text: "x" } : { results: [] });
    const doc = new EditorDocument("k", "a.ts", "ed", call);
    const client = extensionClientOf(doc);
    client.configure({ slots: [], debounceMs: 300, maxKB: 1024, readOnly: false });
    await loadDocument(doc);
    expect(await client.highlights(0)).toBeNull();
  });
});

/* ---------- The drawn flows ---------- */

describe("the drawn editor", () => {
  const settle = async () => { for (let i = 0; i < 10; i++) await Promise.resolve(); };

  interface Fake {
    client: PlaceClient;
    events: [string, unknown][];
    asked: number[];
  }

  function fake(marks: HighlightMark[], slots = ["symbols", "highlights"]): Fake {
    const f: Fake = { client: null as unknown as PlaceClient, events: [], asked: [] };
    f.client = {
      path: "src/a.ts",
      slotId: (n: string) => (slots.includes(n) ? `files.editor.${n}` : null),
      highlights: (pos: number) => { f.asked.push(pos); return Promise.resolve(marks); },
    } as unknown as PlaceClient;
    return f;
  }

  const views: EditorView[] = [];
  function draw(f: Fake, panels = true, withSymbols = true): EditorView {
    const view = new EditorView({
      state: EditorState.create({ doc: TEXT, extensions: [extensionField, codeSymbols(f.client, (name, payload) => { f.events.push([name, payload]); }, panels)] }),
      parent: document.body,
    });
    if (withSymbols) view.dispatch({ effects: setMarks.of(marksFor(ITEMS)) });
    views.push(view);
    return view;
  }
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { for (const v of views.splice(0)) v.destroy(); document.body.innerHTML = ""; vi.useRealTimers(); });

  const pos = (line: number, col: number) => Text.of(TEXT.split("\n")).line(line).from + col;
  const cursor = (view: EditorView, p: number) => { view.dispatch({ selection: { anchor: p } }); };
  const press = (el: HTMLElement, key: string) => { el.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true })); };

  it("marks the other uses when the cursor rests, tinted by kind, and not the one it is in", async () => {
    const f = fake([
      { from: pos(8, 0), to: pos(8, 3), kind: "read" },
      { from: pos(8, 7), to: pos(8, 10), kind: "write" },
      { from: pos(2, 2), to: pos(2, 5), kind: "text" },
    ]);
    const view = draw(f);
    cursor(view, pos(2, 3));
    expect(view.dom.querySelector(".cm-sym-use")).toBeNull();
    vi.advanceTimersByTime(HIGHLIGHT_MS - 1);
    expect(f.asked).toEqual([]);
    vi.advanceTimersByTime(1);
    await settle();
    expect(f.asked).toEqual([pos(2, 3)]);
    expect(view.dom.querySelectorAll(".cm-sym-use-read")).toHaveLength(1);
    expect(view.dom.querySelectorAll(".cm-sym-use-write")).toHaveLength(1);
    expect(view.dom.querySelector(".cm-sym-use-text")).toBeNull();
  });

  it("clears them on an edit, and asks again only after the cursor rests", async () => {
    const f = fake([{ from: pos(8, 0), to: pos(8, 3), kind: "read" }]);
    const view = draw(f);
    cursor(view, pos(2, 3));
    vi.advanceTimersByTime(HIGHLIGHT_MS);
    await settle();
    expect(view.dom.querySelectorAll(".cm-sym-use")).toHaveLength(1);
    view.dispatch({ changes: { from: 0, insert: "x" } });
    expect(view.dom.querySelectorAll(".cm-sym-use")).toHaveLength(0);
    expect(f.asked).toHaveLength(1);
  });

  it("drops an answer for a cursor that moved on, and asks nothing off a word or without the slot", async () => {
    const f = fake([{ from: pos(8, 0), to: pos(8, 3), kind: "read" }]);
    const view = draw(f);
    cursor(view, pos(2, 3));
    vi.advanceTimersByTime(HIGHLIGHT_MS);
    cursor(view, pos(7, 3));
    await settle();
    expect(view.dom.querySelectorAll(".cm-sym-use")).toHaveLength(0);
    cursor(view, pos(1, 9)); // On the space before `{`: no word.
    vi.advanceTimersByTime(HIGHLIGHT_MS);
    await settle();
    expect(f.asked).toEqual([pos(2, 3)]);
    const none = fake([], ["symbols"]);
    const other = draw(none);
    cursor(other, pos(2, 3));
    vi.advanceTimersByTime(HIGHLIGHT_MS);
    expect(none.asked).toEqual([]);
  });

  it("draws the breadcrumbs for the cursor, and none when the file has no symbols", () => {
    const f = fake([]);
    const view = draw(f);
    cursor(view, pos(3, 6));
    const crumbs = [...view.dom.querySelectorAll(".cm-crumbs .cm-crumb")];
    expect(crumbs.map((c) => c.textContent)).toEqual(["CA", "mrun"]);
    expect(crumbs.map((c) => c.getAttribute("aria-label"))).toEqual(["A, class", "run, method, A"]);
    expect(view.dom.querySelector(".cm-crumbs")?.getAttribute("aria-label")).toBe("Where you are in src/a.ts");
    cursor(view, pos(8, 2));
    expect(view.dom.querySelector(".cm-crumb-file")?.textContent).toBe("a.ts");
    const bare = draw(fake([]), true, false);
    expect(bare.dom.querySelector(".cm-crumbs")).toBeNull();
  });

  it("lists a crumb's siblings in a menu; choosing one puts the cursor on its name", () => {
    const view = draw(fake([]));
    cursor(view, pos(3, 6));
    const run = view.dom.querySelectorAll<HTMLElement>(".cm-crumb")[1];
    run?.click();
    expect(run?.getAttribute("aria-expanded")).toBe("true");
    const options = [...view.dom.querySelectorAll<HTMLElement>(".cm-crumb-option")];
    expect(options.map((o) => o.getAttribute("aria-label"))).toEqual(["run, method", "stop, method"]);
    expect(options.map((o) => o.getAttribute("aria-selected"))).toEqual(["true", "false"]);
    expect(document.activeElement).toBe(options[0]);
    press(options[0] as HTMLElement, "ArrowDown");
    expect(document.activeElement).toBe(options[1]);
    options[1]?.click();
    expect(view.state.selection.main.head).toBe(pos(5, 2));
    expect(view.dom.querySelector(".cm-crumb-menu")).toBeNull();
  });

  it("closes the sibling menu with Escape, giving the focus back to its crumb", () => {
    const view = draw(fake([]));
    cursor(view, pos(3, 6));
    const first = view.dom.querySelector<HTMLElement>(".cm-crumb");
    first?.click();
    const option = view.dom.querySelector<HTMLElement>(".cm-crumb-option");
    if (option) press(option, "Escape");
    expect(view.dom.querySelector(".cm-crumb-menu")).toBeNull();
    expect(document.activeElement).toBe(first);
  });

  it("has no strip and no Ctrl+Shift+O in a diff side, but still marks the uses", () => {
    const view = draw(fake([]), false);
    expect(view.dom.querySelector(".cm-crumbs")).toBeNull();
    expect(runScopeHandlers(view, new KeyboardEvent("keydown", { key: "O", ctrlKey: true, shiftKey: true }), "editor")).toBe(false);
  });

  const picker = (view: EditorView) => view.dom.querySelector<HTMLInputElement>(".cm-sympick-input");
  const rows = (view: EditorView) => [...view.dom.querySelectorAll<HTMLElement>(".cm-sympick-row")];
  const openPicker = (view: EditorView) => runScopeHandlers(view, new KeyboardEvent("keydown", { key: "o", ctrlKey: true, shiftKey: true }), "editor");

  it("Ctrl+Shift+O lists every symbol with its kind; typing filters; Enter jumps to the name", () => {
    const view = draw(fake([]));
    expect(openPicker(view)).toBe(true);
    const box = picker(view);
    expect(box?.getAttribute("role")).toBe("combobox");
    expect(rows(view).map((r) => r.getAttribute("aria-label"))).toEqual(["A, class", "run, method, A", "stop, method, A", "free, function"]);
    expect(rows(view)[1]?.querySelector(".cm-sympick-detail")?.textContent).toBe("(): number");
    if (!box) return;
    box.value = "fr";
    box.dispatchEvent(new Event("input"));
    expect(rows(view).map((r) => r.getAttribute("aria-label"))).toEqual(["free, function"]);
    press(box, "Enter");
    expect(view.state.selection.main.head).toBe(pos(7, 9));
    expect(picker(view)).toBeNull();
    expect(view.dom.querySelector(".cm-sym-preview")).toBeNull();
  });

  it("says when nothing matches, and Enter then does nothing", () => {
    const view = draw(fake([]));
    openPicker(view);
    const box = picker(view);
    if (!box) return;
    box.value = "zzz";
    box.dispatchEvent(new Event("input"));
    expect(view.dom.querySelector(".cm-sympick-none")?.textContent).toBe("No symbol matches");
    press(box, "Enter");
    expect(picker(view)).not.toBeNull();
  });

  it("previews the active symbol as ↑ ↓ move, and Escape restores the scroll and the cursor", () => {
    const view = draw(fake([]));
    cursor(view, pos(3, 6));
    view.scrollDOM.scrollTop = 40;
    openPicker(view);
    const box = picker(view);
    if (!box) return;
    expect(box.getAttribute("aria-activedescendant")).toBe(rows(view)[0]?.id);
    press(box, "ArrowDown");
    press(box, "ArrowDown");
    expect(rows(view).map((r) => r.getAttribute("aria-selected"))).toEqual(["false", "false", "true", "false"]);
    expect(box.getAttribute("aria-activedescendant")).toBe(rows(view)[2]?.id);
    expect(view.dom.querySelector(".cm-sym-preview")?.textContent).toContain("stop() {}");
    expect(view.state.selection.main.head).toBe(pos(3, 6));
    press(box, "ArrowUp");
    press(box, "ArrowUp");
    press(box, "ArrowUp");
    expect(rows(view)[0]?.getAttribute("aria-selected")).toBe("true");
    press(box, "Escape");
    expect(picker(view)).toBeNull();
    expect(view.scrollDOM.scrollTop).toBe(40);
    expect(view.state.selection.main.head).toBe(pos(3, 6));
  });

  it("does nothing for a file without symbols, and a second press does not stack lists", () => {
    const bare = draw(fake([]), true, false);
    expect(openPicker(bare)).toBe(false);
    const view = draw(fake([]));
    openPicker(view);
    openPicker(view);
    expect(view.dom.querySelectorAll(".cm-sympick")).toHaveLength(1);
  });

  it("closes when the filter loses the focus", () => {
    const view = draw(fake([]));
    openPicker(view);
    picker(view)?.dispatchEvent(new FocusEvent("blur"));
    expect(picker(view)).toBeNull();
  });

  it("tells the view its symbols, nested with lines and columns, once per change", () => {
    const f = fake([]);
    const view = draw(f);
    vi.advanceTimersByTime(SYMBOLS_EVENT_MS);
    const sent = f.events.filter(([n]) => n === "symbols");
    expect(sent).toHaveLength(1);
    const items = (sent[0]?.[1] as { items: SymbolItem[] }).items;
    expect(items.map((i) => i.name)).toEqual(["A", "free"]);
    expect(items[0]?.children?.[0]).toMatchObject({ name: "run", kind: "method", detail: "(): number", selection: range([2, 2], [2, 5]) });
    vi.advanceTimersByTime(1000);
    expect(f.events.filter(([n]) => n === "symbols")).toHaveLength(1);
    view.dispatch({ changes: { from: 0, insert: "\n" } });
    vi.advanceTimersByTime(SYMBOLS_EVENT_MS);
    const next = f.events.filter(([n]) => n === "symbols");
    expect(next).toHaveLength(2);
    expect((next[1]?.[1] as { items: SymbolItem[] }).items[0]?.selection.from.line).toBe(2);
  });

  it("jumpToSymbol puts the cursor on the name", () => {
    const view = draw(fake([]));
    const [a] = symbolsOf(view.state);
    if (a) jumpToSymbol(view, a);
    expect(view.state.selection.main.head).toBe(6);
  });
});
