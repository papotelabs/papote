// @vitest-environment jsdom
// Rename and code actions (wiki: Code editor widget, "Extension points"): what the `rename` and
// `actions` slots' answers become (the symbol, the edits, the ordered actions, the split of edits
// between the shown file and the others), how the document's client asks, and the drawn flows: F2's
// inline input, the lightbulb, Ctrl+. and the list, the note when there is nothing to rename.

import { history, undo } from "@codemirror/commands";
import { EditorState, Text } from "@codemirror/state";
import { EditorView, runScopeHandlers } from "@codemirror/view";
import type { FileEdit } from "@papote/plugin";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { BULB_MS, applyFileEdits, codeRefactor, refactorActionsOf, refactorEntries } from "../src/editor/codeRefactor";
import { EditorDocument, type Call } from "../src/editor/document";
import { extensionClientOf, type PlaceClient } from "../src/editor/extensionClient";
import { actionsOf, renameEditsOf, renamePlaceOf, splitEdits, type CodeAction, type RenameEdits, type RenamePlace } from "../src/editor/refactorItems";
import { loadDocument } from "../src/editor/session";
import type { MenuEntry } from "../src/ui/lib/contextMenu";

/** The items of a menu, without its separators. */
const real = (entries: MenuEntry[]) => entries.filter((e): e is Extract<MenuEntry, { run: unknown }> => e !== "separator" && "run" in e);

const frame = (text: string) => ({ doc: Text.of(text.split("\n")), toBuffer: null });
const rename = (extra: Record<string, unknown>) => ({ slot: "files.editor.rename", plugin: "ra", priority: 1, ...extra });
const actions = (extra: Record<string, unknown>) => ({ slot: "files.editor.actions", plugin: "ra", priority: 1, ...extra });
const at = (line: number, col: number) => ({ line, col });
const change = (line: number, from: number, to: number, insert: string) => ({ from: at(line, from), to: at(line, to), insert });
const edit = (path: string, ...changes: ReturnType<typeof change>[]): FileEdit => ({ path, changes });

const TEXT = "let foo = 1;\nuse(foo);";

describe("the symbol to rename", () => {
  it("places the range in the buffer and keeps the placeholder", () => {
    const place = renamePlaceOf([rename({ items: [{ range: { from: at(1, 4), to: at(1, 7) }, placeholder: "foo" }] })], frame(TEXT));
    expect(place).toEqual({ from: 4, to: 7, placeholder: "foo" });
  });

  it("is null for no item, a malformed one, a range off the text, or another slot", () => {
    expect(renamePlaceOf([rename({ items: [] })], frame(TEXT))).toBeNull();
    expect(renamePlaceOf([rename({ items: [{ range: { from: at(1, 4), to: at(1, 7) } }, { placeholder: "x" }, null, "x"] })], frame(TEXT))).toBeNull();
    expect(renamePlaceOf([rename({ items: [{ range: { from: at(9, 0), to: at(9, 1) }, placeholder: "x" }] })], frame(TEXT))).toBeNull();
    expect(renamePlaceOf([{ slot: "files.editor.hover", plugin: "x", items: [{ range: { from: at(1, 0), to: at(1, 1) }, placeholder: "x" }] }], frame(TEXT))).toBeNull();
  });

  it("takes the better contributor's symbol", () => {
    const item = (placeholder: string) => ({ range: { from: at(1, 4), to: at(1, 7) }, placeholder });
    expect(renamePlaceOf([rename({ priority: 0, items: [item("low")] }), rename({ priority: 5, plugin: "ts", items: [item("high")] })], frame(TEXT))?.placeholder).toBe("high");
  });
});

describe("the edits of a rename", () => {
  it("reads the best contributor's edits and its `partial`", () => {
    const edits = renameEditsOf([
      rename({ priority: 0, plugin: "low", items: [edit("a.ts", change(1, 4, 7, "low"))] }),
      rename({ priority: 4, plugin: "ts", partial: true, items: [edit("a.ts", change(1, 4, 7, "bar")), edit("b.ts", change(3, 0, 3, "bar"))] }),
    ]);
    expect(edits?.plugin).toBe("ts");
    expect(edits?.partial).toBe(true);
    expect(edits?.edits.map((e) => e.path)).toEqual(["a.ts", "b.ts"]);
  });

  it("is null when no contributor has an edit, and drops a whole answer with one malformed change", () => {
    expect(renameEditsOf([rename({ items: [] })])).toBeNull();
    expect(renameEditsOf([rename({ items: [{ path: "a.ts", changes: [] }] })])).toBeNull();
    expect(renameEditsOf([rename({ items: [edit("a.ts", change(1, 0, 1, "x")), { path: "b.ts", changes: [{ from: at(0, 0), to: at(1, 0), insert: "x" }] }] })])).toBeNull();
    // A lower contributor's good answer still stands.
    expect(renameEditsOf([rename({ priority: 9, items: [{ path: "", changes: [] }] }), rename({ priority: 1, items: [edit("a.ts", change(1, 0, 1, "x"))] })])?.edits).toHaveLength(1);
  });

  it("normalizes a Windows path", () => {
    expect(renameEditsOf([rename({ items: [edit("src\\a.ts", change(1, 0, 1, "x"))] })])?.edits[0]?.path).toBe("src/a.ts");
  });
});

describe("the actions", () => {
  const fix = (title: string, extra: Record<string, unknown> = {}) => ({ title, edits: [edit("a.ts", change(1, 0, 0, "x"))], ...extra });

  it("lists preferred first, then quick fixes before refactorings, then by contributor", () => {
    const list = actionsOf([
      actions({ priority: 1, items: [fix("Extract", { kind: "refactor" }), fix("Other"), fix("Fix import", { kind: "quickfix" })] }),
      actions({ priority: 5, plugin: "ts", items: [fix("Inline", { kind: "refactor" }), fix("Add await", { kind: "quickfix" }), fix("Best", { kind: "refactor", preferred: true })] }),
    ]);
    expect(list.map((a) => a.title)).toEqual(["Best", "Add await", "Fix import", "Inline", "Extract", "Other"]);
    expect(list[0]).toMatchObject({ preferred: true, kind: "refactor", plugin: "ts" });
  });

  it("filters by kind, keeps a title of one kind once, and leaves out an action with no or bad edits", () => {
    const results = [actions({ items: [
      fix("A", { kind: "quickfix" }),
      fix("A", { kind: "quickfix" }),
      fix("B", { kind: "refactor" }),
      { title: "No edits", edits: [] },
      { title: "Bad", edits: [{ path: "a.ts", changes: [{ from: at(1, 0), to: at(1, 0) }] }] },
      { title: "", edits: [edit("a.ts", change(1, 0, 0, "x"))] },
      fix("Unknown kind", { kind: "weird", diagnostic: "unused" }),
    ] })];
    expect(actionsOf(results).map((a) => a.title)).toEqual(["A", "B", "Unknown kind"]);
    expect(actionsOf(results, "quickfix").map((a) => a.title)).toEqual(["A"]);
    expect(actionsOf(results).find((a) => a.title === "Unknown kind")).toMatchObject({ kind: null, diagnostic: "unused" });
  });
});

describe("splitting the edits between the shown file and the others", () => {
  const doc = Text.of(TEXT.split("\n"));

  it("turns the shown file's changes into offsets, sorted, and groups the other files'", () => {
    const split = splitEdits(doc, "a.ts", [edit("b.ts", change(1, 0, 1, "x")), edit("a.ts", change(2, 4, 7, "bar")), edit("a.ts", change(1, 4, 7, "bar")), edit("b.ts", change(2, 0, 1, "y"))]);
    expect(split?.here).toEqual([{ from: 4, to: 7, insert: "bar" }, { from: 17, to: 20, insert: "bar" }]);
    expect(split?.others).toEqual([edit("b.ts", change(1, 0, 1, "x"), change(2, 0, 1, "y"))]);
  });

  it("refuses overlapping changes, a place off the text, and a column past the line's end", () => {
    expect(splitEdits(doc, "a.ts", [edit("a.ts", change(1, 4, 7, "x"), change(1, 6, 8, "y"))])).toBeNull();
    expect(splitEdits(doc, "a.ts", [edit("a.ts", change(5, 0, 5, "x"))])).toBeNull();
    expect(splitEdits(doc, "a.ts", [edit("a.ts", change(1, 4, 99, "x"))])).toBeNull();
    expect(splitEdits(doc, "a.ts", [edit("a.ts", { from: at(2, 3), to: at(1, 0), insert: "" })])).toBeNull();
  });

  it("keeps two insertions at one place in the order given", () => {
    expect(splitEdits(doc, "a.ts", [edit("a.ts", change(1, 0, 0, "a"), change(1, 0, 0, "b"))])?.here.map((c) => c.insert)).toEqual(["a", "b"]);
  });
});

/* ---------- The document's client ---------- */

describe("the document's client", () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });

  const SLOTS = ["files.editor.rename", "files.editor.actions"];
  const settle = async () => { for (let i = 0; i < 10; i++) await Promise.resolve(); };

  function setup(answer: (args: Record<string, unknown>) => unknown, readOnly = false) {
    const calls: { handler: string; args: Record<string, unknown> }[] = [];
    const call: Call = (handler, args) => {
      calls.push({ handler, args });
      if (handler === "ed.open") return Promise.resolve({ version: "v1", size: TEXT.length, lines: 2, eol: "\n", encoding: "utf-8", mode: "buffer", text: TEXT });
      if (handler === "ed.extend") return Promise.resolve(answer(args));
      return Promise.resolve({ results: [] });
    };
    const doc = new EditorDocument("k", "a.ts", "ed", call);
    const client = extensionClientOf(doc);
    client.configure({ slots: SLOTS, debounceMs: 300, maxKB: 1024, readOnly });
    return { doc, client, calls };
  }

  it("asks to prepare without a name, then with it, and reads both", async () => {
    const { doc, client, calls } = setup((a) => ({
      results: [rename({ rev: a.rev, items: a.newName === undefined ? [{ range: { from: at(1, 4), to: at(1, 7) }, placeholder: "foo" }] : [edit("a.ts", change(1, 4, 7, typeof a.newName === "string" ? a.newName : ""))] })],
    }));
    await loadDocument(doc);
    await settle();
    const prepared = await client.prepareRename(5);
    expect(prepared?.place).toEqual({ from: 4, to: 7, placeholder: "foo" });
    expect(calls.at(-1)?.args).toMatchObject({ slot: "files.editor.rename", position: { line: 1, col: 5 } });
    expect(calls.at(-1)?.args).not.toHaveProperty("newName");
    const renamed = await client.rename(5, "bar");
    expect(renamed?.edits?.edits).toEqual([edit("a.ts", change(1, 4, 7, "bar"))]);
    expect(calls.at(-1)?.args).toMatchObject({ newName: "bar", position: { line: 1, col: 5 } });
  });

  it("asks the actions for a range, with the kind wanted", async () => {
    const { doc, client, calls } = setup((a) => ({ results: [actions({ rev: a.rev, items: [{ title: "Fix", kind: "quickfix", edits: [edit("a.ts", change(1, 0, 0, "x"))] }] })] }));
    await loadDocument(doc);
    await settle();
    expect((await client.actions({ from: 4, to: 7 }))?.map((a) => a.title)).toEqual(["Fix"]);
    expect(calls.at(-1)?.args).toMatchObject({ slot: "files.editor.actions", range: { from: at(1, 4), to: at(1, 7) } });
    expect(calls.at(-1)?.args).not.toHaveProperty("only");
    expect(await client.actions({ from: 0, to: 0 }, "refactor")).toEqual([]);
    expect(calls.at(-1)?.args).toMatchObject({ only: "refactor", range: { from: at(1, 0), to: at(1, 0) } });
  });

  it("asks nothing of a read-only text, and drops an answer for a buffer that moved", async () => {
    const ro = setup(() => ({ results: [] }), true);
    await loadDocument(ro.doc);
    await settle();
    const before = ro.calls.length;
    expect(await ro.client.prepareRename(5)).toBeNull();
    expect(await ro.client.rename(5, "x")).toBeNull();
    expect(await ro.client.actions({ from: 0, to: 0 })).toBeNull();
    expect(ro.calls).toHaveLength(before);

    let reply: (v: unknown) => void = () => undefined;
    const { doc, client } = setup((a) => (a.slot === "files.editor.rename" ? new Promise((r) => { reply = r; }) : { results: [] }));
    await loadDocument(doc);
    await settle();
    const asked = client.prepareRename(5);
    await settle();
    doc.apply({ changes: { from: 0, to: 0, insert: "x" } });
    reply({ results: [rename({ items: [{ range: { from: at(1, 4), to: at(1, 7) }, placeholder: "foo" }] })] });
    await expect(asked).resolves.toBeNull();
  });
});

/* ---------- The drawn flows ---------- */

describe("the drawn editor", () => {
  const settle = async () => { for (let i = 0; i < 10; i++) await Promise.resolve(); };

  interface Fake {
    client: PlaceClient;
    events: [string, unknown][];
    renames: string[];
    asks: { only?: string; range: { from: number; to: number } }[];
  }

  function fake(options: { place?: RenamePlace | null; renamed?: RenameEdits | null; actions?: CodeAction[]; slots?: string[] } = {}): Fake {
    const slots = new Set(options.slots ?? ["rename", "actions"]);
    const f: Fake = { client: null as unknown as PlaceClient, events: [], renames: [], asks: [] };
    f.client = {
      path: "a.ts",
      slotId: (n: string) => (slots.has(n) ? `files.editor.${n}` : null),
      prepareRename: () => Promise.resolve({ place: options.place === undefined ? { from: 4, to: 7, placeholder: "foo" } : options.place }),
      rename: (_pos: number, name: string) => {
        f.renames.push(name);
        return Promise.resolve({ edits: options.renamed === undefined ? null : options.renamed });
      },
      actions: (range: { from: number; to: number }, only?: string) => {
        f.asks.push({ range, ...(only === undefined ? {} : { only }) });
        return Promise.resolve(options.actions ?? []);
      },
    } as unknown as PlaceClient;
    return f;
  }

  const views: EditorView[] = [];
  function draw(f: Fake, readOnly = false, text = TEXT): EditorView {
    const view = new EditorView({
      state: EditorState.create({ doc: text, extensions: [history(), EditorState.readOnly.of(readOnly), codeRefactor(f.client, (name, payload) => { f.events.push([name, payload]); })] }),
      parent: document.body,
    });
    // jsdom does not focus a contenteditable: the cursor "rests" in a focused editor.
    Object.defineProperty(view, "hasFocus", { get: () => true });
    views.push(view);
    return view;
  }
  afterEach(() => { for (const v of views.splice(0)) v.destroy(); document.body.innerHTML = ""; vi.useRealTimers(); });

  const renamed: RenameEdits = { plugin: "ra", partial: false, edits: [edit("a.ts", change(1, 4, 7, "bar"), change(2, 4, 7, "bar")), edit("b.ts", change(3, 0, 3, "bar"))] };

  const input = (view: EditorView) => view.dom.querySelector<HTMLInputElement>(".cm-rename-input");
  const press = (el: HTMLElement, key: string) => { el.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true })); };

  it("F2 opens an input over the symbol with its name; Enter renames across files in one undo step", async () => {
    const f = fake({ renamed });
    const view = draw(f);
    expect(runScopeHandlers(view, new KeyboardEvent("keydown", { key: "F2" }), "editor")).toBe(true);
    await settle();
    const box = input(view);
    expect(box?.value).toBe("foo");
    expect(box?.getAttribute("aria-label")).toBe("New name for foo");
    if (!box) return;
    box.value = "bar";
    press(box, "Enter");
    await settle();
    expect(f.renames).toEqual(["bar"]);
    expect(view.state.doc.toString()).toBe("let bar = 1;\nuse(bar);");
    expect(input(view)).toBeNull();
    // The other file's edit goes to the view; the shown file's is not repeated.
    expect(f.events).toEqual([["edits", { label: "Renamed to \"bar\"", edits: [edit("b.ts", change(3, 0, 3, "bar"))], here: true }]]);
    undo(view);
    expect(view.state.doc.toString()).toBe(TEXT);
  });

  it("carries `partial` to the view, even when only the shown file changed", async () => {
    const f = fake({ renamed: { plugin: "ra", partial: true, edits: [edit("a.ts", change(1, 4, 7, "bar"))] } });
    const view = draw(f);
    refactorActionsOf(view)?.rename(view, 5);
    await settle();
    const box = input(view);
    if (!box) throw new Error("no input");
    box.value = "bar";
    press(box, "Enter");
    await settle();
    expect(f.events).toEqual([["edits", { label: "Renamed to \"bar\"", edits: [], here: true, partial: true }]]);
  });

  it("Escape cancels, and the same or an empty name asks nothing", async () => {
    const f = fake({ renamed });
    const view = draw(f);
    for (const [value, key] of [["bar", "Escape"], ["foo", "Enter"], ["  ", "Enter"]] as const) {
      refactorActionsOf(view)?.rename(view, 5);
      await settle();
      const box = input(view);
      if (!box) throw new Error("no input");
      box.value = value;
      press(box, key);
      await settle();
      expect(input(view)).toBeNull();
    }
    expect(f.renames).toEqual([]);
    expect(view.state.doc.toString()).toBe(TEXT);
  });

  it("says \"Nothing to rename here\" when prepare finds nothing, and says so when the rename has no edits", async () => {
    const f = fake({ place: null });
    const view = draw(f);
    refactorActionsOf(view)?.rename(view, 5);
    await settle();
    expect(view.dom.querySelector("[role=status]")?.textContent).toBe("Nothing to rename here");
    expect(input(view)).toBeNull();
    // Typing takes the note away.
    view.dispatch({ changes: { from: 0, to: 0, insert: " " } });
    expect(view.dom.querySelector("[role=status]")).toBeNull();

    const g = fake({ renamed: null });
    const second = draw(g);
    refactorActionsOf(second)?.rename(second, 5);
    await settle();
    const box = input(second);
    if (!box) throw new Error("no input");
    box.value = "bar";
    press(box, "Enter");
    await settle();
    expect(second.dom.querySelector("[role=status]")?.textContent).toBe("Nothing was renamed");
  });

  it("drops a rename answered after the text changed", async () => {
    const f = fake({ renamed });
    const view = draw(f);
    refactorActionsOf(view)?.rename(view, 5);
    await settle();
    const box = input(view);
    if (!box) throw new Error("no input");
    box.value = "bar";
    press(box, "Enter");
    view.dispatch({ changes: { from: 0, to: 0, insert: "// " } }); // Typed while the backend works.
    await settle();
    expect(view.state.doc.toString()).toBe(`// ${TEXT}`);
    expect(f.events).toEqual([]);
  });

  it("does nothing in a read-only text or when the slot is not offered, and the menu has no items", async () => {
    const f = fake({ renamed });
    const ro = draw(f, true);
    expect(refactorActionsOf(ro)?.rename(ro, 5)).toBe(false);
    expect(refactorActionsOf(ro)?.actions(ro)).toBe(false);
    expect(runScopeHandlers(ro, new KeyboardEvent("keydown", { key: "F2" }), "editor")).toBe(true); // F2 is swallowed, not the browser's.
    await settle();
    expect(input(ro)).toBeNull();
    expect(refactorEntries(ro, 0)).toEqual([]);

    const none = draw(fake({ slots: [] }));
    expect(refactorActionsOf(none)?.rename(none, 5)).toBe(false);
    expect(refactorEntries(none, 0)).toEqual([]);
  });

  it("offers Rename symbol, Quick fix… and Refactor… in the menu, each when its slot is", () => {
    const view = draw(fake());
    expect(real(refactorEntries(view, 0, false)).map((e) => [e.id, e.label, e.keys])).toEqual([
      ["editor.rename", "Rename symbol", "F2"],
      ["editor.quick-fix", "Quick fix…", "Ctrl ."],
      ["editor.refactor", "Refactor…", undefined],
    ]);
    const only = draw(fake({ slots: ["actions"] }));
    expect(real(refactorEntries(only, 0, false)).map((e) => e.id)).toEqual(["editor.quick-fix", "editor.refactor"]);
  });

  /* The lightbulb and the list */

  const quickfix: CodeAction = { plugin: "ra", priority: 1, title: "Add semicolon", kind: "quickfix", preferred: true, diagnostic: null, edits: [edit("a.ts", change(2, 8, 8, ";"))] };
  const refactor: CodeAction = { plugin: "ra", priority: 1, title: "Extract variable", kind: "refactor", preferred: false, diagnostic: null, edits: [edit("a.ts", change(1, 0, 0, "// x\n")), edit("c.ts", change(1, 0, 0, "x"))] };

  const bulb = (view: EditorView) => view.dom.querySelector<HTMLButtonElement>(".cm-bulb-gutter button.cm-bulb[aria-label]");
  const items = (view: EditorView) => Array.from(view.dom.querySelectorAll<HTMLButtonElement>(".cm-ext-def"));

  it("draws a lightbulb on the cursor's line once it rests, and opens the list from it", async () => {
    vi.useFakeTimers();
    const f = fake({ actions: [quickfix, refactor] });
    const view = draw(f);
    view.dispatch({ selection: { anchor: 3 } });
    expect(bulb(view)).toBeNull(); // Not asked before the cursor rests.
    vi.advanceTimersByTime(BULB_MS - 1);
    expect(f.asks).toEqual([]);
    vi.advanceTimersByTime(1);
    await settle();
    expect(f.asks).toEqual([{ range: { from: 3, to: 3 } }]);
    expect(bulb(view)?.title).toBe("Quick fixes and refactorings (Ctrl .)");
    bulb(view)?.click();
    await settle();
    expect(items(view).map((b) => b.firstElementChild?.textContent)).toEqual(["Add semicolon", "Extract variable"]);
    expect(items(view)[0]?.textContent).toContain("preferred");
  });

  it("debounces a moving cursor, and the bulb goes with the line or an edit", async () => {
    vi.useFakeTimers();
    const f = fake({ actions: [quickfix] });
    const view = draw(f);
    for (const anchor of [1, 2, 3]) {
      view.dispatch({ selection: { anchor } });
      vi.advanceTimersByTime(BULB_MS - 50);
    }
    vi.advanceTimersByTime(50);
    await settle();
    expect(f.asks).toHaveLength(1);
    expect(bulb(view)).not.toBeNull();
    view.dispatch({ selection: { anchor: 15 } }); // Another line.
    expect(bulb(view)).toBeNull();
    vi.advanceTimersByTime(BULB_MS);
    await settle();
    expect(bulb(view)).not.toBeNull();
    view.dispatch({ changes: { from: 0, to: 0, insert: " " } });
    expect(bulb(view)).toBeNull();
  });

  it("draws no bulb when there is nothing, in a read-only text, or when the slot is not offered", async () => {
    vi.useFakeTimers();
    const empty = fake({ actions: [] });
    const a = draw(empty);
    a.dispatch({ selection: { anchor: 2 } });
    vi.advanceTimersByTime(BULB_MS);
    await settle();
    expect(empty.asks).toHaveLength(1);
    expect(bulb(a)).toBeNull();

    const ro = fake({ actions: [quickfix] });
    const b = draw(ro, true);
    b.dispatch({ selection: { anchor: 2 } });
    vi.advanceTimersByTime(BULB_MS);
    await settle();
    expect(ro.asks).toEqual([]);

    const none = fake({ actions: [quickfix], slots: ["rename"] });
    const c = draw(none);
    c.dispatch({ selection: { anchor: 2 } });
    vi.advanceTimersByTime(BULB_MS);
    await settle();
    expect(none.asks).toEqual([]);
    expect(c.dom.querySelector(".cm-bulb-gutter")).toBeNull();
  });

  it("Ctrl+. lists the actions, quick fixes first; choosing one applies it as one undo step and tells the view of the other files", async () => {
    const f = fake({ actions: [quickfix, refactor] });
    const view = draw(f);
    view.dispatch({ selection: { anchor: 5 } });
    expect(runScopeHandlers(view, new KeyboardEvent("keydown", { key: ".", ctrlKey: true }), "editor")).toBe(true);
    await settle();
    expect(f.asks.at(-1)).toEqual({ range: { from: 5, to: 5 } });
    expect(items(view)).toHaveLength(2);
    items(view)[1]?.click();
    await settle();
    expect(view.state.doc.toString()).toBe("// x\nlet foo = 1;\nuse(foo);");
    expect(f.events).toEqual([["edits", { label: "Extract variable", edits: [edit("c.ts", change(1, 0, 0, "x"))], here: true }]]);
    expect(items(view)).toHaveLength(0);
    undo(view);
    expect(view.state.doc.toString()).toBe(TEXT);
  });

  it("the menu's Quick fix… asks for quick fixes and Refactor… for refactorings; the list moves with the arrows and closes on Escape", async () => {
    const f = fake({ actions: [quickfix, refactor] });
    const view = draw(f);
    const [, quick, refac] = real(refactorEntries(view, 0, false));
    quick?.run();
    await settle();
    expect(f.asks.at(-1)).toMatchObject({ only: "quickfix" });
    expect(view.dom.querySelector("fieldset")?.getAttribute("aria-label")).toBe("Quick fixes");
    const list = items(view);
    list[0]?.focus();
    view.dom.querySelector("fieldset")?.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true, cancelable: true }));
    expect(document.activeElement).toBe(list[1]);
    view.dom.querySelector("fieldset")?.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true, cancelable: true }));
    expect(document.activeElement).toBe(list[0]);
    view.dom.querySelector("fieldset")?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    expect(items(view)).toHaveLength(0);
    refac?.run();
    await settle();
    expect(f.asks.at(-1)).toMatchObject({ only: "refactor" });
  });

  it("says there is nothing to fix when the list is empty", async () => {
    const view = draw(fake({ actions: [] }));
    refactorActionsOf(view)?.actions(view);
    await settle();
    expect(view.dom.querySelector("[role=status]")?.textContent).toBe("No quick fix or refactoring here");
  });
});

describe("applying edits", () => {
  it("changes nothing and tells the view when the edits do not fit the text", () => {
    const events: [string, unknown][] = [];
    const view = new EditorView({ state: EditorState.create({ doc: TEXT }), parent: document.body });
    expect(applyFileEdits(view, view.state.doc, "a.ts", [edit("a.ts", change(1, 0, 99, "x"))], "Fix", false, (n, p) => { events.push([n, p]); })).toBe(false);
    expect(view.state.doc.toString()).toBe(TEXT);
    expect(events).toEqual([["error", { code: "bad-edits", message: "The edits do not fit the text: nothing was changed." }]]);
    // A text that moved on since is left alone, with no word.
    events.length = 0;
    const old = view.state.doc;
    view.dispatch({ changes: { from: 0, to: 0, insert: "x" } });
    expect(applyFileEdits(view, old, "a.ts", [edit("a.ts", change(1, 0, 0, "y"))], "Fix", false, (n, p) => { events.push([n, p]); })).toBe(false);
    expect(events).toEqual([]);
    view.destroy();
  });
});
