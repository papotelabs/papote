// @vitest-environment jsdom
// Completion and signature help (wiki: Code editor widget, "Extension points"): what the slots'
// answers become (items, triggers, snippets, ranges, the active parameter), and that a stale
// answer is dropped. The list and the tooltip themselves are CodeMirror's.

import { CompletionContext } from "@codemirror/autocomplete";
import { EditorState, Text } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { completionOf, completionSource, wordBefore } from "../src/editor/codeAssist";
import { EditorDocument, type Call } from "../src/editor/document";
import { extensionClientOf, type PlaceClient } from "../src/editor/extensionClient";
import { callOpen, completionsOf, isCompletionTrigger, placeOf, signatureParts, signaturesOf, snippetTemplate, type CompletionList } from "../src/editor/assistItems";
import { loadDocument } from "../src/editor/session";

const frame = (text: string) => ({ doc: Text.of(text.split("\n")), toBuffer: null });
const result = (extra: Record<string, unknown>) => ({ slot: "files.editor.completion", plugin: "ra", priority: 1, ...extra });

describe("wordBefore", () => {
  const at = (doc: string, pos: number) => wordBefore({ state: EditorState.create({ doc }), pos });

  it("returns the identifier before the cursor, on its line", () => {
    expect(at("let a\nfoo.bar_1$", 16)).toEqual({ from: 10, to: 16, text: "bar_1$" });
    expect(at("foo bar", 2)).toEqual({ from: 0, to: 2, text: "fo" });
  });

  it("returns null without a word", () => {
    expect(at("foo ", 4)).toBeNull();
    expect(at("a\n", 2)).toBeNull();
    expect(at("", 0)).toBeNull();
  });

  it("takes non-ASCII letters and surrogate pairs", () => {
    expect(at("x é", 3)).toEqual({ from: 2, to: 3, text: "é" });
    expect(at("a 𝒳y", 5)).toEqual({ from: 2, to: 5, text: "𝒳y" });
    expect(at("a 😀", 4)).toBeNull();
  });
});

describe("completion items", () => {
  it("reads kind, detail, documentation, filter and sort text, and defaults the rest", () => {
    const list = completionsOf([
      result({
        incomplete: true,
        items: [
          { label: "push", kind: "method", detail: "fn(&mut self, T)", documentation: "Adds **one**.", sortText: "b" },
          { label: "len", kind: "nonsense", insertText: "len()", filterText: "length", sortText: "a" },
          { label: "" },
          "x",
        ],
      }),
    ], frame("v."));
    expect(list.answered).toBe(true);
    expect(list.incomplete).toBe(true);
    expect(list.options.map((o) => o.label)).toEqual(["len", "push"]);
    expect(list.options[0]).toMatchObject({ kind: "text", insertText: "len()", filterText: "length", detail: null, documentation: null, snippet: false, from: null });
    expect(list.options[1]).toMatchObject({ kind: "method", insertText: "push", filterText: "push", detail: "fn(&mut self, T)", documentation: "Adds **one**." });
  });

  it("says nothing was answered when no completion contributor is in the results", () => {
    expect(completionsOf([], frame("a"))).toEqual({ options: [], incomplete: false, answered: false });
    expect(completionsOf([{ slot: "files.editor.hover", plugin: "x", items: [{ label: "a" }] }], frame("a")).answered).toBe(false);
    expect(completionsOf([result({ items: [] })], frame("a")).answered).toBe(true);
  });

  it("keeps a proposal two contributors make once, the better one's", () => {
    const list = completionsOf([
      result({ plugin: "low", priority: 0, items: [{ label: "a", detail: "low" }] }),
      result({ plugin: "high", priority: 5, items: [{ label: "a", detail: "high" }] }),
    ], frame("a"));
    expect(list.options.map((o) => o.detail)).toEqual(["high"]);
  });

  it("places a range in the buffer, and applies it relative to the word", () => {
    const text = "let s = foo.ba";
    const list = completionsOf([result({ items: [{ label: "bar", range: { from: { line: 1, col: 8 }, to: { line: 1, col: 14 } } }, { label: "bad", range: { from: { line: 9, col: 0 }, to: { line: 9, col: 1 } } }] })], frame(text));
    const [bad, bar] = list.options;
    expect(bar).toMatchObject({ from: 8, to: 14 });
    expect(bad).toMatchObject({ from: null, to: null }); // Off the text: the word.
    if (!bar) throw new Error("no option");
    // Asked with the word `ba` at 12..14; since then `r` was typed (cursor 15).
    expect(placeOf(bar, { from: 12, to: 15 }, { from: 12, at: 14 }, 30)).toEqual({ from: 8, to: 15 });
    expect(placeOf({ from: null, to: null }, { from: 12, to: 15 }, { from: 12, at: 14 }, 30)).toEqual({ from: 12, to: 15 });
  });

  it("types a CodeMirror completion: label matched on filterText, icon type, boost by rank", () => {
    const [o] = completionsOf([result({ items: [{ label: "length()", kind: "field", filterText: "length", detail: "usize", documentation: "docs" }] })], frame("")).options;
    if (!o) throw new Error("no option");
    const c = completionOf(o, { from: 0, at: 0 }, 0);
    expect(c).toMatchObject({ label: "length", displayLabel: "length()", type: "property", detail: "usize", boost: 99 });
    expect(typeof c.info).toBe("function");
    expect(completionOf(o, { from: 0, at: 0 }, 5).boost).toBe(94);
  });
});

describe("snippets", () => {
  it("turns LSP placeholders into CodeMirror's template", () => {
    expect(snippetTemplate("foo($1, ${2:bar})$0")).toBe("foo(${1}, ${2:bar})${9999}");
    expect(snippetTemplate("${1|a,b|} \\$x ${TM_FILENAME:f} $name end")).toBe("${1:a} $x f  end");
    expect(snippetTemplate("plain text")).toBe("plain text");
  });

  it("puts a snippet in with its placeholder selected, and the range honoured", () => {
    const [o] = completionsOf([result({ items: [{ label: "fn", insertText: "fn ${1:name}() {\n\t$0\n}", snippet: true, kind: "snippet" }] })], frame("f")).options;
    if (!o) throw new Error("no option");
    let state = EditorState.create({ doc: "f" });
    const view = { get state() { return state; }, dispatch: (tr: { state: EditorState }) => { state = tr.state; } } as unknown as EditorView;
    const c = completionOf(o, { from: 0, at: 1 }, 0);
    if (typeof c.apply !== "function") throw new Error("a snippet applies by a function");
    c.apply(view, c, 0, 1);
    expect(state.doc.toString()).toMatch(/^fn name\(\) \{\n\s+\n\}$/);
    expect(state.sliceDoc(state.selection.main.from, state.selection.main.to)).toBe("name");
  });
});

describe("triggers and the completion source", () => {
  it("knows the trigger characters", () => {
    expect([".", ":", "<", "\"", "'", "/", "@"].every(isCompletionTrigger)).toBe(true);
    expect(isCompletionTrigger("a")).toBe(false);
    expect(isCompletionTrigger(" ")).toBe(false);
  });

  const fake = (list: CompletionList | null, slot: string | null = "files.editor.completion") => {
    const asks: { pos: number; trigger: string | undefined }[] = [];
    const client = {
      slotId: (n: string) => (n === "completion" ? slot : null),
      completion: (pos: number, trigger?: string) => { asks.push({ pos, trigger }); return Promise.resolve(list); },
    } as unknown as PlaceClient;
    return { asks, source: completionSource(client) };
  };
  const answered: CompletionList = completionsOf([result({ items: [{ label: "push" }] })], frame(""));
  const at = (doc: string, pos = doc.length, explicit = false) => new CompletionContext(EditorState.create({ doc }), pos, explicit);

  it("sends the trigger character typed, and none for a word or Ctrl+Space", async () => {
    const { asks, source } = fake(answered);
    await source(at("v."));
    await source(at("v.pu"));
    await source(at("v.", 2, true));
    expect(asks).toEqual([{ pos: 2, trigger: "." }, { pos: 4, trigger: undefined }, { pos: 2, trigger: undefined }]);
  });

  it("asks nothing after a character that is neither a word nor a trigger, unless asked for", async () => {
    const { asks, source } = fake(answered);
    expect(await source(at("a "))).toBeNull();
    expect(asks).toHaveLength(0);
    await source(at("a ", 2, true));
    expect(asks).toHaveLength(1);
  });

  it("offers the contributors' options from the word's start, valid while it grows unless incomplete", async () => {
    const full = await fake(answered).source(at("v.pu"));
    expect(full?.from).toBe(2);
    expect(full?.options.map((o) => o.label)).toEqual(["push"]);
    expect(full?.validFor).toBeDefined();
    const partial = await fake({ ...answered, incomplete: true }).source(at("v.pu"));
    expect(partial?.validFor).toBeUndefined();
  });

  it("falls back to the buffer's words only when no contributor answered", async () => {
    const none: CompletionList = { options: [], incomplete: false, answered: false };
    const words = await fake(none).source(at("hello help he"));
    expect(words?.options.map((o) => o.label)).toEqual(expect.arrayContaining(["hello", "help"]));
    expect(await fake({ ...none, answered: true }).source(at("hello help he"))).toBeNull();
    expect(await fake(none).source(at("hello ", 6))).toBeNull();
  });

  it("offers nothing for a stale answer, a slot not offered, or a read-only text", async () => {
    expect(await fake(null).source(at("v.pu"))).toBeNull();
    expect(await fake(answered, null).source(at("v.pu"))).toBeNull();
    const ro = new CompletionContext(EditorState.create({ doc: "v.pu", extensions: EditorState.readOnly.of(true) }), 4, false);
    expect(await fake(answered).source(ro)).toBeNull();
  });
});

/* ---------- The document's client: trigger sent, stale answer dropped ---------- */

describe("the document's client", () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });

  const TEXT = "let v = vec![];\nv.";
  const SLOTS = ["files.editor.diagnostics", "files.editor.completion", "files.editor.signature"];
  const settle = async () => { for (let i = 0; i < 10; i++) await Promise.resolve(); };

  function setup(answer: (args: Record<string, unknown>) => unknown, readOnly = false) {
    const calls: { handler: string; args: Record<string, unknown> }[] = [];
    const call: Call = (handler, args) => {
      calls.push({ handler, args });
      if (handler === "ed.open") return Promise.resolve({ version: "v1", size: TEXT.length, lines: 2, eol: "\n", encoding: "utf-8", mode: "buffer", text: TEXT });
      if (handler === "ed.extend") return Promise.resolve(answer(args));
      return Promise.resolve({ results: [] });
    };
    const doc = new EditorDocument("k", "a.rs", "ed", call);
    const client = extensionClientOf(doc);
    client.configure({ slots: SLOTS, debounceMs: 300, maxKB: 1024, readOnly });
    return { doc, client, calls };
  }

  it("asks with the position and the trigger, and reads the options", async () => {
    const { doc, client, calls } = setup((a) => ({ results: [{ slot: a.slot, plugin: "ra", priority: 0, rev: a.rev, items: [{ label: "push" }] }], }));
    await loadDocument(doc);
    await settle();
    const list = await client.completion(18, ".");
    expect(list?.options.map((o) => o.label)).toEqual(["push"]);
    expect(calls.at(-1)?.args).toMatchObject({ slot: "files.editor.completion", position: { line: 2, col: 2 }, trigger: "." });
    await client.completion(18);
    expect(calls.at(-1)?.args).not.toHaveProperty("trigger");
  });

  it("drops an answer for a buffer that moved (a wrong rev)", async () => {
    let reply: (v: unknown) => void = () => undefined;
    const { doc, client } = setup((a) => (a.slot === "files.editor.completion" ? new Promise((r) => { reply = r; }) : { results: [] }));
    await loadDocument(doc);
    await settle();
    const asked = client.completion(18, ".");
    await settle();
    doc.apply({ changes: { from: 18, to: 18, insert: "p" } });
    reply({ results: [{ slot: "files.editor.completion", plugin: "ra", priority: 0, items: [{ label: "push" }] }] });
    await expect(asked).resolves.toBeNull();
  });

  it("drops a result that names another rev than the buffer's", async () => {
    const { doc, client } = setup((a) => ({ results: [{ slot: a.slot, plugin: "ra", priority: 0, rev: 99, items: [{ label: "push" }] }] }));
    await loadDocument(doc);
    await settle();
    const list = await client.completion(18, ".");
    expect(list).toEqual({ options: [], incomplete: false, answered: false });
  });

  it("asks nothing of a read-only text", async () => {
    const { doc, client, calls } = setup(() => ({ results: [] }), true);
    await loadDocument(doc);
    await settle();
    const before = calls.length;
    expect(await client.completion(18, ".")).toBeNull();
    expect(await client.signature(18)).toBeNull();
    expect(calls).toHaveLength(before);
  });

  it("reads a signature answer: none is `help: null`", async () => {
    const { doc, client } = setup((a) => ({ results: [{ slot: a.slot, plugin: "ra", priority: 0, rev: a.rev, items: [] }] }));
    await loadDocument(doc);
    await settle();
    expect(await client.signature(18)).toEqual({ help: null });
  });
});

describe("signature help", () => {
  it("marks the active parameter, given as a text or as offsets", () => {
    const label = "fn push(&mut self, value: T)";
    expect(signatureParts(label, [{ label: "&mut self" }, { label: "value: T" }], 1)).toEqual([
      { text: "fn push(&mut self, ", active: false },
      { text: "value: T", active: true },
      { text: ")", active: false },
    ]);
    expect(signatureParts(label, [{ label: [8, 17] }, { label: [19, 27] }], 0)).toEqual([
      { text: "fn push(", active: false },
      { text: "&mut self", active: true },
      { text: ", value: T)", active: false },
    ]);
  });

  it("marks none for an index out of range, offsets off the label, or a missing parameter", () => {
    const label = "f(a, b)";
    for (const [params, active] of [[[{ label: "a" }], 1], [[{ label: [5, 99] }], 0], [[{ label: "zz" }], 0], [undefined, 0], [[{ label: "a" }], undefined]] as const) {
      expect(signatureParts(label, params, active)).toEqual([{ text: label, active: false }]);
    }
  });

  it("finds a repeated parameter name after the previous one", () => {
    expect(signatureParts("f(x, x)", [{ label: "x" }, { label: "x" }], 1).filter((p) => p.active)).toEqual([{ text: "x", active: true }]);
    expect(signatureParts("f(x, x)", [{ label: "x" }, { label: "x" }], 1)[0]?.text).toBe("f(x, ");
  });

  it("takes the best contributor's signatures and the active one it names", () => {
    const sig = { slot: "files.editor.signature", plugin: "ts", priority: 2, activeSignature: 1 };
    const help = signaturesOf([
      { ...sig, plugin: "low", priority: 0, items: [{ label: "low()" }] },
      { ...sig, items: [{ label: "a(x)", parameters: [{ label: "x", documentation: "the x" }], activeParameter: 0, documentation: "doc" }, { label: "a(x, y)" }] },
    ]);
    expect(help?.plugin).toBe("ts");
    expect(help?.active).toBe(1);
    expect(help?.signatures[0]).toMatchObject({ documentation: "doc", parameterDocumentation: "the x" });
    expect(help?.signatures[0]?.parts.find((p) => p.active)?.text).toBe("x");
    expect(signaturesOf([{ ...sig, activeSignature: 7, items: [{ label: "a()" }] }])?.active).toBe(0);
    expect(signaturesOf([{ ...sig, items: [] }, { ...sig, items: [{ label: "" }] }])).toBeNull();
    expect(signaturesOf([])).toBeNull();
  });

  it("finds the call the cursor is in, and none once a `)` closed it", () => {
    const doc = Text.of(["f(a, g(b), c"]);
    expect(callOpen(doc, doc.length)).toBe(1);
    expect(callOpen(doc, 8)).toBe(6); // After `g(b`.
    expect(callOpen(Text.of(["f(a)"]), 4)).toBeNull();
    expect(callOpen(Text.of(["x = 1"]), 5)).toBeNull();
  });
});
