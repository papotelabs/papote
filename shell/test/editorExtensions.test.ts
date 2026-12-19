// Stage E4 of the code editor widget: the extension points (wiki: Code editor widget, "Extension
// points", "Live text for contributors"). A fake source answers `.open`, `.extend` and `.live` as a
// placing plugin would after its `slot.call`; these drive the document store and its client, not
// a drawn view.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { changeMapOf, placeChanges, sameMap } from "../src/editor/changeMap";
import { EditorDocument, type Call } from "../src/editor/document";
import { extensionClientOf, type ExtensionConfig } from "../src/editor/extensionClient";
import { changesByLine, contributionsOf, diagnosticsAt, diagnosticsByLine } from "../src/editor/extensionField";
import { definitionsOf, referencesOf, hoversOf, marksOf, contributorOf, slotNameOf } from "../src/editor/extensionItems";
import { MAX_RULER_MARKS } from "../src/editor/find";
import { loadDocument, saveDocument } from "../src/editor/session";
import { Text } from "@codemirror/state";

type Answer = (args: Record<string, unknown>) => unknown;

const TEXT = "fn main() {\n    let x = 1;\n    run(x);\n}";
const SLOTS = ["files.editor.gutter", "files.editor.diagnostics", "files.editor.lens", "files.editor.hover", "files.editor.definition", "files.editor.type-definition", "files.editor.implementation", "files.editor.references"];

function setup(answers: Record<string, Answer>, config: Partial<ExtensionConfig> = {}) {
  const calls: { handler: string; args: Record<string, unknown> }[] = [];
  const all: Record<string, Answer> = {
    "ed.open": () => ({ version: "v1", size: TEXT.length, lines: 4, eol: "\n", encoding: "utf-8", mode: "buffer", text: TEXT }),
    "ed.extend": () => ({ results: [] }),
    ...answers,
  };
  const call: Call = (handler, args) => {
    calls.push({ handler, args });
    const answer = all[handler];
    if (!answer) return Promise.reject(new Error(`no method ${handler}`));
    return Promise.resolve(answer(args));
  };
  const doc = new EditorDocument("k", "a.rs", "ed", call);
  const events: [string, unknown][] = [];
  doc.emit = (name, payload) => { events.push([name, payload]); };
  const client = extensionClientOf(doc);
  client.configure({ slots: SLOTS, debounceMs: 300, maxKB: 1024, readOnly: false, ...config });
  return { doc, client, calls, events, of: (h: string) => calls.filter((c) => c.handler === h).map((c) => c.args) };
}

/** Lets the answers of the fake source (resolved promises) come back. */
const settle = async () => { for (let i = 0; i < 10; i++) await Promise.resolve(); };
const type = (doc: EditorDocument, from: number, to: number, insert: string) => { doc.apply({ changes: { from, to, insert } }); };
const marks = (doc: EditorDocument) => (doc.state ? contributionsOf(doc.state) : []);

const diag = (line: number, from: number, to: number, message = "no") => ({ from: { line, col: from }, to: { line, col: to }, severity: "error", message });

beforeEach(() => { vi.useFakeTimers(); });
afterEach(() => { vi.useRealTimers(); });

describe("reading what contributors answered", () => {
  it("names the editor's slots by their last segment", () => {
    expect(slotNameOf("files.editor.lens")).toBe("lens");
    expect(slotNameOf("git.editor.gutter")).toBe("gutter");
    expect(slotNameOf("files.editor.completion")).toBe("completion");
    expect(slotNameOf("files.editor.signature")).toBe("signature");
    expect(slotNameOf("files.editor.unknown")).toBeNull();
    expect(slotNameOf("gutter")).toBeNull();
  });

  it("leaves out malformed items, and never throws", () => {
    const by = contributorOf({ slot: "files.editor.diagnostics", plugin: "lint", priority: 3 }, false);
    expect(by).toMatchObject({ slot: "diagnostics", plugin: "lint", priority: 3, live: false });
    if (!by) return;
    const frame = { doc: Text.of(TEXT.split("\n")), toBuffer: null };
    const placed = marksOf(by, [diag(2, 8, 9), { from: { line: 99, col: 0 }, to: { line: 99, col: 1 }, message: "off" }, null, "x", { from: {}, message: "" }], frame);
    expect(placed.diagnostics).toEqual([{ from: 20, to: 21, severity: "error", message: "no", source: null, code: null }]);
    expect(marksOf(by, "not a list", frame).diagnostics).toEqual([]);
    expect(contributorOf({ slot: "files.editor.diagnostics" }, false)).toBeNull();
  });

  it("places change bars, dropping bad items and capping their count", () => {
    expect(slotNameOf("git.editor.changes")).toBe("changes");
    const by = contributorOf({ slot: "files.editor.changes", plugin: "git" }, true);
    if (!by) throw new Error("no contributor");
    const frame = { doc: Text.of(TEXT.split("\n")), toBuffer: null };
    const placed = marksOf(by, [
      { kind: "added", from: 2, to: 3, title: "Added" },
      { kind: "modified", from: 1, to: 1 },
      { kind: "removed", from: 0, to: 0 },
      { kind: "removed", from: 4, to: 4, count: 2 },
      { kind: "added", from: 3, to: 99 },
      { kind: "added", from: 3, to: 2 },
      { kind: "removed", from: 5, to: 5 },
      { kind: "weird", from: 1, to: 1 },
      { kind: "added", from: 0, to: 1 },
      { kind: "added", from: 1.5, to: 2 },
      null,
      "x",
    ], frame);
    expect(placed.changes).toEqual([
      { kind: "added", from: 12, to: 27, below: false, title: "Added" },
      { kind: "modified", from: 0, to: 0, below: false, title: null },
      { kind: "removed", from: 0, to: 0, below: false, title: null },
      { kind: "removed", from: 39, to: 39, below: true, title: null },
      { kind: "added", from: 27, to: 39, below: false, title: null },
    ]);
    expect(marksOf(by, "not a list", frame).changes).toEqual([]);
    expect(marksOf(by, Array.from({ length: 6000 }, () => ({ kind: "added", from: 1, to: 1 })), frame).changes).toHaveLength(5000);
    // Other slots place no change bars.
    const lens = contributorOf({ slot: "files.editor.lens", plugin: "x" }, false);
    if (lens) expect(marksOf(lens, [{ kind: "added", from: 1, to: 1 }], frame).changes).toEqual([]);
  });

  it("draws change bars per line: modified over added, wedges apart", () => {
    const by = contributorOf({ slot: "files.editor.changes", plugin: "git" }, true);
    if (!by) throw new Error("no contributor");
    const doc = Text.of(TEXT.split("\n"));
    const placed = marksOf(by, [
      { kind: "added", from: 1, to: 2 },
      { kind: "modified", from: 2, to: 2, title: "Changed" },
      { kind: "removed", from: 2, to: 2 },
      { kind: "removed", from: 0, to: 0 },
    ], { doc, toBuffer: null });
    const lines = changesByLine([placed], doc);
    expect(lines.get(0)).toEqual({ bar: "added", removedBelow: false, removedAbove: true, title: null });
    expect(lines.get(12)).toEqual({ bar: "modified", removedBelow: true, removedAbove: false, title: "Changed" });
    expect(lines.size).toBe(2);
  });

  it("maps change ranges along the scroll bar: line / lines, touching runs joined, by kind then place", () => {
    expect(placeChanges([
      { kind: "modified", first: 50, last: 50 },
      { kind: "added", first: 21, last: 30 },
      { kind: "added", first: 11, last: 20 },
      { kind: "added", first: 1, last: 1 },
      { kind: "removed", first: 100, last: 100 },
      { kind: "removed", first: 0, last: 0 },
      { kind: "removed", first: 100, last: 100 },
      { kind: "removed", first: 99, last: 99 },
    ], 100)).toEqual([
      { kind: "added", at: 0, size: 0.01 },
      { kind: "added", at: 0.1, size: 0.2 },
      { kind: "modified", at: 0.49, size: 0.01 },
      { kind: "removed", at: 0, size: 0 },
      { kind: "removed", at: 0.99, size: 0 },
      { kind: "removed", at: 1, size: 0 },
    ]);
    // A modified run over an added one stays apart (drawn over it); nothing lands off the track.
    expect(placeChanges([{ kind: "added", first: 1, last: 10 }, { kind: "modified", first: 5, last: 5 }], 10)).toEqual([
      { kind: "added", at: 0, size: 1 },
      { kind: "modified", at: 0.4, size: 0.1 },
    ]);
    expect(placeChanges([{ kind: "added", first: 5, last: 99 }, { kind: "removed", first: 42, last: 42 }], 10)).toEqual([
      { kind: "added", at: 0.4, size: 0.6 },
      { kind: "removed", at: 1, size: 0 },
    ]);
    expect(placeChanges([{ kind: "modified", first: 1, last: 1 }], 0)).toEqual([{ kind: "modified", at: 0, size: 1 }]);
    expect(placeChanges([], 100)).toEqual([]);
    // A runaway contributor: no more marks than the find bar draws.
    const many = Array.from({ length: 3000 }, (_, i) => ({ kind: "added" as const, first: i * 3 + 1, last: i * 3 + 1 }));
    expect(placeChanges(many, 10_000)).toHaveLength(MAX_RULER_MARKS);
  });

  it("makes the map from the change marks by their ends, wedges on their edge, and none without marks", () => {
    const by = contributorOf({ slot: "files.editor.changes", plugin: "git" }, true);
    if (!by) throw new Error("no contributor");
    const doc = Text.of(TEXT.split("\n"));
    const placed = marksOf(by, [
      { kind: "added", from: 2, to: 3 },
      { kind: "modified", from: 1, to: 1 },
      { kind: "removed", from: 4, to: 4 },
      { kind: "removed", from: 0, to: 0 },
    ], { doc, toBuffer: null });
    const map = changeMapOf([placed], doc);
    expect(map).toEqual([
      { kind: "added", at: 0.25, size: 0.5 },
      { kind: "modified", at: 0, size: 0.25 },
      { kind: "removed", at: 0, size: 0 },
      { kind: "removed", at: 1, size: 0 },
    ]);
    expect(sameMap(map, changeMapOf([placed], doc))).toBe(true);
    expect(sameMap(map, map.slice(1))).toBe(false);
    expect(changeMapOf([marksOf(by, [], { doc, toBuffer: null })], doc)).toEqual([]);
    expect(changeMapOf([], doc)).toEqual([]);
    // A whole file added is one mark, whatever its length.
    const big = Text.of(Array.from({ length: 100_000 }, (_, i) => `line ${String(i)}`));
    const whole = marksOf(by, [{ kind: "added", from: 1, to: 100_000 }], { doc: big, toBuffer: null });
    expect(changeMapOf([whole], big)).toEqual([{ kind: "added", at: 0, size: 1 }]);
  });

  it("merges definitions by priority, one per place", () => {
    const defs = definitionsOf([
      { slot: "files.editor.definition", plugin: "ts", priority: 1, items: [{ path: "b.ts", line: 3 }, { path: "c.ts", line: 9, col: 2, title: "run" }] },
      { slot: "files.editor.definition", plugin: "rust", priority: 9, items: [{ path: "b.ts", line: 3 }, { path: "", line: 1 }] },
    ]);
    expect(defs).toEqual([
      { plugin: "rust", path: "b.ts", line: 3, col: null, title: null },
      { plugin: "ts", path: "c.ts", line: 9, col: 2, title: "run" },
    ]);
  });

  it("reads definitions of the slot asked, not of the others", () => {
    const results = [
      { slot: "files.editor.definition", plugin: "a", priority: 0, items: [{ path: "d.ts", line: 1 }] },
      { slot: "files.editor.type-definition", plugin: "a", priority: 0, items: [{ path: "t.ts", line: 2 }] },
      { slot: "files.editor.implementation", plugin: "a", priority: 0, items: [{ path: "i.ts", line: 3 }, { path: "j.ts", line: 4 }] },
    ];
    expect(definitionsOf(results).map((d) => d.path)).toEqual(["d.ts"]);
    expect(definitionsOf(results, "typeDefinition").map((d) => d.path)).toEqual(["t.ts"]);
    expect(definitionsOf(results, "implementation").map((d) => d.path)).toEqual(["i.ts", "j.ts"]);
    expect(slotNameOf("files.editor.type-definition")).toBe("typeDefinition");
    expect(slotNameOf("files.editor.references")).toBe("references");
  });

  it("merges references by priority, one per place, keeping the line's text", () => {
    const refs = referencesOf([
      { slot: "files.editor.references", plugin: "ts", priority: 1, items: [{ path: "b.ts", line: 3, text: "old" }, { path: "c.ts", line: 9, col: 2, text: "x".repeat(300) }] },
      { slot: "files.editor.references", plugin: "rust", priority: 9, items: [{ path: "b.ts", line: 3, text: "run(x);" }, { path: "", line: 1 }, { path: "z", line: 0 }, null] },
      { slot: "files.editor.definition", plugin: "other", priority: 99, items: [{ path: "no.ts", line: 1 }] },
    ]);
    expect(refs).toEqual([
      { plugin: "rust", path: "b.ts", line: 3, col: null, text: "run(x);" },
      { plugin: "ts", path: "c.ts", line: 9, col: 2, text: "x".repeat(200) },
    ]);
    expect(referencesOf([])).toEqual([]);
  });

  it("orders hover sections by priority and places their range", () => {
    const frame = { doc: Text.of(TEXT.split("\n")), toBuffer: null };
    const sections = hoversOf([
      { slot: "files.editor.hover", plugin: "a", priority: 1, items: [{ markdown: "low" }] },
      { slot: "files.editor.hover", plugin: "b", priority: 5, items: [{ markdown: "**high**", range: { from: { line: 3, col: 4 }, to: { line: 3, col: 7 } } }] },
    ], frame);
    expect(sections.map((s) => [s.plugin, s.from, s.to])).toEqual([["b", 31, 34], ["a", null, null]]);
  });
});

describe(".extend: the saved text", () => {
  it("asks each pushed slot once loaded, and draws what comes back", async () => {
    const { doc, of } = setup({
      "ed.extend": (a) => a.slot === "files.editor.diagnostics"
        ? { results: [{ slot: a.slot, plugin: "lint", contribution: "check", priority: 2, items: [diag(2, 8, 9, "unused x")] }] }
        : a.slot === "files.editor.gutter"
          ? { results: [{ slot: a.slot, plugin: "runner", priority: 0, items: [{ line: 1, icon: "circle-play", tone: "success", title: "Run", action: { link: "/w/dev/runner" } }] }] }
          : { results: [{ slot: a.slot, plugin: "runner", priority: 0, items: [{ line: 1, items: [{ title: "▶ Run" }] }] }] },
    });
    await loadDocument(doc);
    await settle();
    expect(of("ed.extend").map((a) => a.slot).sort()).toEqual(["files.editor.diagnostics", "files.editor.gutter", "files.editor.lens"]);
    expect(of("ed.extend")[0]).toMatchObject({ path: "a.rs", version: "v1", rev: 0, dirty: false });
    const state = doc.state;
    if (!state) throw new Error("not loaded");
    expect(diagnosticsAt(state, 20).map((d) => d.message)).toEqual(["unused x"]);
    expect(diagnosticsByLine(state).get(12)).toMatchObject({ severity: "error", count: 1 });
    expect(marks(doc).map((m) => m.by.slot).sort()).toEqual(["diagnostics", "gutter", "lens"]);
  });

  it("maps an answer about the saved text through what was typed meanwhile", async () => {
    let answer: (v: unknown) => void = () => undefined;
    const { doc } = setup({ "ed.extend": (a) => (a.slot === "files.editor.diagnostics" ? new Promise((r) => { answer = r; }) : { results: [] }) });
    await loadDocument(doc);
    type(doc, 0, 0, "// hi\n"); // Line 2 is now line 3.
    answer({ results: [{ slot: "files.editor.diagnostics", plugin: "lint", priority: 0, items: [diag(2, 8, 9)] }] });
    await settle();
    const d = marks(doc)[0]?.diagnostics[0];
    expect(d && doc.state?.doc.sliceString(d.from, d.to)).toBe("x");
  });

  it("drops an answer for a base that moved, and asks again", async () => {
    let first = true;
    const { doc, of } = setup({
      "ed.extend": (a) => {
        if (a.slot !== "files.editor.diagnostics") return { results: [] };
        const stale = first;
        first = false;
        return { results: [{ slot: a.slot, plugin: "lint", priority: 0, items: [diag(1, 0, 2, stale ? "old" : "new")] }] };
      },
      "ed.save": () => ({ version: "v2" }),
    });
    await loadDocument(doc);
    type(doc, 0, 0, " ");
    await saveDocument(doc); // The base moves to v2: the slots are asked again.
    await settle();
    expect(of("ed.extend").filter((a) => a.slot === "files.editor.diagnostics").map((a) => a.version)).toEqual(["v1", "v2"]);
    expect(marks(doc)[0]?.diagnostics.map((d) => d.message)).toEqual(["new"]);
  });

  it("takes out contributors gone from the newest answer, and slots no longer asked", async () => {
    let plugins = ["a", "b"];
    const { doc, client } = setup({
      "ed.extend": (a) => ({ results: a.slot === "files.editor.gutter" ? plugins.map((plugin) => ({ slot: a.slot, plugin, priority: 0, items: [{ line: 1, icon: "x", title: plugin }] })) : [] }),
    });
    await loadDocument(doc);
    await settle();
    expect(marks(doc).map((m) => m.by.plugin).sort()).toEqual(["a", "b"]);
    plugins = ["b"];
    await client.refresh(["files.editor.gutter"]);
    expect(marks(doc).map((m) => m.by.plugin)).toEqual(["b"]);
    client.configure({ slots: ["files.editor.lens"], debounceMs: 300, maxKB: 1024, readOnly: false });
    await settle();
    expect(marks(doc)).toEqual([]);
  });

  it("tells the view once when the handler is missing, and keeps the buffer usable", async () => {
    const { doc, events } = setup({ "ed.extend": () => Promise.reject(new Error("no method ed.extend")) });
    await loadDocument(doc);
    await settle();
    expect(events.filter(([n]) => n === "error")).toHaveLength(1);
    expect(doc.info.phase.kind).toBe("ready");
  });
});

describe(".live: the unsaved text", () => {
  const liveAnswer = (rev: unknown, message = "live") => ({ results: [{ slot: "files.editor.diagnostics", plugin: "ra", contribution: "diag", priority: 1, rev, items: [diag(1, 0, 2, message)] }] });

  it("waits for a pause, sends the whole text first, then the changes since the rev sent", async () => {
    const { doc, of } = setup({ "ed.live": (a) => liveAnswer(a.rev) });
    await loadDocument(doc);
    type(doc, 0, 0, "a");
    type(doc, 1, 1, "b");
    expect(of("ed.live")).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(300);
    expect(of("ed.live")).toEqual([{ path: "a.rs", base: "v1", rev: 2, slots: ["files.editor.gutter", "files.editor.diagnostics", "files.editor.lens"], text: `ab${TEXT}` }]);
    type(doc, 2, 2, "c");
    await vi.advanceTimersByTimeAsync(300);
    expect(of("ed.live")[1]).toEqual({ path: "a.rs", base: "v1", rev: 3, slots: ["files.editor.gutter", "files.editor.diagnostics", "files.editor.lens"], since: 2, changes: [{ from: 2, to: 2, insert: "c" }] });
    expect(marks(doc).find((m) => m.by.live)?.diagnostics[0]?.message).toBe("live");
  });

  it("draws an answer only for the buffer's rev now", async () => {
    let reply: (v: unknown) => void = () => undefined;
    const { doc } = setup({ "ed.live": () => new Promise((r) => { reply = r; }) });
    await loadDocument(doc);
    type(doc, 0, 0, "a");
    await vi.advanceTimersByTimeAsync(300);
    type(doc, 0, 0, "b"); // rev 2: the answer for rev 1 is stale.
    reply(liveAnswer(1));
    await settle();
    expect(marks(doc).filter((m) => m.by.live)).toEqual([]);
  });

  it("sends one at a time and merges what was typed meanwhile into the next", async () => {
    const replies: ((v: unknown) => void)[] = [];
    const { doc, of } = setup({ "ed.live": () => new Promise((r) => { replies.push(r); }) });
    await loadDocument(doc);
    type(doc, 0, 0, "a");
    await vi.advanceTimersByTimeAsync(300);
    type(doc, 1, 1, "b");
    await vi.advanceTimersByTimeAsync(300);
    type(doc, 2, 2, "c");
    await vi.advanceTimersByTimeAsync(300);
    expect(of("ed.live")).toHaveLength(1);
    replies[0]?.({ results: [] });
    await settle();
    expect(of("ed.live")).toHaveLength(2);
    expect(of("ed.live")[1]).toMatchObject({ since: 1, rev: 3, changes: [{ from: 1, to: 1, insert: "bc" }] });
  });

  it("sends the whole text again when the backend asks to resync", async () => {
    let n = 0;
    const { doc, of } = setup({ "ed.live": () => (++n === 2 ? { resync: true } : { results: [] }) });
    await loadDocument(doc);
    type(doc, 0, 0, "a");
    await vi.advanceTimersByTimeAsync(300);
    type(doc, 1, 1, "b");
    await vi.advanceTimersByTimeAsync(300);
    await settle();
    const sent = of("ed.live");
    expect(sent).toHaveLength(3);
    expect(sent[1]).toHaveProperty("changes");
    expect(sent[2]).toMatchObject({ rev: 2, text: `ab${TEXT}` });
  });

  it("keeps a live answer over the saved text's while the buffer differs", async () => {
    const { doc, client } = setup({
      "ed.live": (a) => liveAnswer(a.rev),
      "ed.extend": (a) => ({ results: a.slot === "files.editor.diagnostics" ? [{ slot: a.slot, plugin: "ra", contribution: "diag", priority: 1, items: [diag(2, 0, 1, "saved")] }] : [] }),
    });
    await loadDocument(doc);
    await settle();
    type(doc, 0, 0, "a");
    await vi.advanceTimersByTimeAsync(300);
    await client.refresh();
    expect(marks(doc).map((m) => m.diagnostics[0]?.message)).toEqual(["live"]);
  });

  it("sends nothing for a read-only node or a buffer over the limit", async () => {
    const ro = setup({ "ed.live": () => ({ results: [] }) }, { readOnly: true });
    await loadDocument(ro.doc);
    type(ro.doc, 0, 0, "a");
    await vi.advanceTimersByTimeAsync(300);
    expect(ro.of("ed.live")).toHaveLength(0);
    const big = setup({ "ed.live": () => ({ results: [] }) }, { maxKB: 0 });
    await loadDocument(big.doc);
    type(big.doc, 0, 0, "a");
    await vi.advanceTimersByTimeAsync(300);
    expect(big.of("ed.live")).toHaveLength(0);
  });
});

describe("hover and definition", () => {
  it("send the place and the rev, after the typing not yet sent", async () => {
    const { doc, client, calls } = setup({
      "ed.live": () => ({ results: [] }),
      "ed.extend": (a) => (a.slot === "files.editor.hover"
        ? { results: [{ slot: a.slot, plugin: "ra", priority: 0, rev: a.rev, items: [{ markdown: "`let x: i32`" }] }] }
        : { results: [] }),
    });
    await loadDocument(doc);
    type(doc, 0, 0, "a");
    const sections = await client.hover(21);
    const order = calls.map((c) => c.handler === "ed.extend" ? `extend:${String(c.args.slot)}` : c.handler).filter((h) => h === "ed.live" || h === "extend:files.editor.hover");
    expect(order).toEqual(["ed.live", "extend:files.editor.hover"]);
    expect(calls.at(-1)?.args).toMatchObject({ slot: "files.editor.hover", rev: 1, dirty: true, position: { line: 2, col: 8 } });
    expect(sections.map((s) => s.markdown)).toEqual(["`let x: i32`"]);
  });

  it("ask each placed slot with the position", async () => {
    const { doc, client, of } = setup({
      "ed.extend": (a) => ({ results: [{ slot: a.slot, plugin: "ra", priority: 0, rev: a.rev, items: [{ path: "b.rs", line: 7, text: "t" }] }] }),
    });
    await loadDocument(doc);
    await settle();
    expect(await client.places("typeDefinition", 21)).toMatchObject([{ path: "b.rs", line: 7 }]);
    expect(await client.places("implementation", 21)).toMatchObject([{ path: "b.rs", line: 7 }]);
    expect(await client.references(21)).toMatchObject([{ path: "b.rs", line: 7, text: "t" }]);
    const asked = of("ed.extend").filter((a) => typeof a.position === "object");
    expect(asked.map((a) => a.slot)).toEqual(["files.editor.type-definition", "files.editor.implementation", "files.editor.references"]);
    expect(asked.every((a) => JSON.stringify(a.position) === JSON.stringify({ line: 2, col: 9 }))).toBe(true);
  });

  it("answer nothing for a slot the node did not ask for", async () => {
    const { doc, client } = setup({}, { slots: ["files.editor.definition"] });
    await loadDocument(doc);
    expect(client.slotId("references")).toBeNull();
    expect(await client.references(3)).toBeNull();
    expect(await client.places("implementation", 3)).toEqual([]);
  });

  it("drop an answer when the buffer moved meanwhile", async () => {
    let reply: (v: unknown) => void = () => undefined;
    const { doc, client } = setup({ "ed.extend": (a) => (a.slot === "files.editor.definition" ? new Promise((r) => { reply = r; }) : { results: [] }) });
    await loadDocument(doc);
    await settle();
    const asked = client.definition(5);
    await settle();
    type(doc, 0, 0, "a");
    reply({ results: [{ slot: "files.editor.definition", plugin: "ra", priority: 0, items: [{ path: "b.rs", line: 1 }] }] });
    await expect(asked).resolves.toEqual([]);
  });
});
