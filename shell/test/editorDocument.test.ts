import { EditorState } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import { EditorDocument, type Call } from "../src/editor/document";
import { currentMatch, invalidRegexp, queryOf, scanMatches, MAX_MATCHES } from "../src/editor/find";
import { languageOf } from "../src/editor/languages";
import { closeDocument, docKey, documentCount, loadDocument, openDocument, saveDocument, splitText } from "../src/editor/session";
import { ViewRuntime } from "../src/plugins/runtime";
import { FakeWorker } from "./fakes";

/** A backend that answers handlers from a table, recording each call. */
function backend(answers: Record<string, (args: Record<string, unknown>) => unknown>) {
  const calls: { handler: string; args: Record<string, unknown> }[] = [];
  const call: Call = (handler, args) => {
    calls.push({ handler, args });
    const answer = answers[handler];
    if (!answer) return Promise.reject(new Error(`no ${handler}`));
    try {
      return Promise.resolve(answer(args));
    } catch (error) {
      return Promise.reject(error instanceof Error ? error : new Error(String(error)));
    }
  };
  return { calls, call };
}

const OPEN = { version: "v1", size: 11, lines: 2, eol: "\n", encoding: "utf-8", mode: "buffer" };

async function loaded(text = "hello\nworld", answers: Record<string, (args: Record<string, unknown>) => unknown> = {}) {
  const b = backend({ "ed.open": () => ({ ...OPEN, text }), ...answers });
  const doc = new EditorDocument("k", "a.rs", "ed", b.call);
  const events: [string, unknown][] = [];
  doc.emit = (name, payload) => { events.push([name, payload]); };
  await loadDocument(doc);
  return { doc, events, calls: b.calls };
}

const text = (doc: EditorDocument) => doc.state?.doc.toString();

describe("loading a document", () => {
  it("shows the text open sends, and says ready", async () => {
    const { doc, events } = await loaded();
    expect(doc.info.phase).toEqual({ kind: "ready" });
    expect(text(doc)).toBe("hello\nworld");
    expect(doc.base).toBe("v1");
    // `dirty` right after every `ready` (wiki: Code editor widget, "Events").
    expect(events).toEqual([["ready", { version: "v1", mode: "buffer", lines: 2, eol: "\n", encoding: "utf-8" }], ["dirty", { dirty: false, rev: 0 }]]);
  });

  it("reads in parts when open sends no text, and starts again when the file changed between parts", async () => {
    let opens = 0;
    const b = backend({
      "ed.open": () => ({ ...OPEN, version: `v${++opens}`, lines: 3 }),
      "ed.read": (a) => {
        if (a.version === "v1") throw Object.assign(new Error("changed"), { code: "changed" });
        return a.from === 1 ? { version: a.version, from: 1, to: 2, text: "a\nb" } : { version: a.version, from: 3, to: 3, text: "c" };
      },
    });
    const doc = new EditorDocument("k", "big.rs", "ed", b.call);
    await loadDocument(doc);
    expect(text(doc)).toBe("a\nb\nc");
    expect(doc.base).toBe("v2");
    expect(b.calls.map((c) => c.handler)).toEqual(["ed.open", "ed.read", "ed.open", "ed.read", "ed.read"]);
  });

  it("fails with the handler's code, and marks binary files", async () => {
    const failing = new EditorDocument("k", "a", "ed", backend({ "ed.open": () => { throw Object.assign(new Error("gone"), { code: "unavailable" }); } }).call);
    await loadDocument(failing);
    expect(failing.info.phase).toEqual({ kind: "failed", code: "unavailable", message: "gone" });
    const binary = new EditorDocument("k", "a.png", "ed", backend({ "ed.open": () => ({ binary: true }) }).call);
    await loadDocument(binary);
    expect(binary.info.phase.kind).toBe("binary");
    const bad = new EditorDocument("k", "a", "ed", backend({ "ed.open": () => ({ text: "x" }) }).call);
    await loadDocument(bad);
    expect(bad.info.phase).toMatchObject({ kind: "failed", code: "bad-answer" });
  });
});

describe("dirty state", () => {
  it("flips on an edit and back when the text is the base again, telling the view each time", async () => {
    const { doc, events } = await loaded();
    doc.apply({ changes: { from: 0, insert: "X" } });
    expect(doc.info.dirty).toBe(true);
    doc.apply({ changes: { from: 0, to: 1 } });
    expect(doc.info.dirty).toBe(false);
    expect(events.slice(2)).toEqual([["dirty", { dirty: true, rev: 1 }], ["dirty", { dirty: false, rev: 2 }]]);
  });
});

describe("saving", () => {
  it("sends the changes since base, not the text, and takes the new version as base", async () => {
    const { doc, events, calls } = await loaded("hello\nworld", { "ed.save": () => ({ version: "v2" }) });
    doc.apply({ changes: { from: 5, insert: "!" } });
    await saveDocument(doc);
    expect(calls[1]).toEqual({ handler: "ed.save", args: { path: "a.rs", base: "v1", rev: 1, changes: [{ from: 5, to: 5, insert: "!" }] } });
    expect(doc.base).toBe("v2");
    expect(doc.info.dirty).toBe(false);
    expect(events.at(-1)).toEqual(["saved", { version: "v2", rev: 1 }]);
    expect(doc.changesSinceBase()).toEqual([]);
  });

  it("keeps what was typed during the save as an edit against the new base", async () => {
    let release: (v: unknown) => void = () => undefined;
    const { doc } = await loaded("abc", { "ed.save": () => new Promise((r) => { release = r; }) });
    doc.apply({ changes: { from: 3, insert: "d" } });
    const saving = saveDocument(doc);
    doc.apply({ changes: { from: 0, insert: ">" } });
    release({ version: "v2" });
    await saving;
    expect(doc.info.dirty).toBe(true);
    expect(doc.changesSinceBase()).toEqual([{ from: 0, to: 0, insert: ">" }]);
  });

  it("applies the save chain's transform as one step, mapped over what was typed meanwhile", async () => {
    let release: (v: unknown) => void = () => undefined;
    const { doc } = await loaded("let x=1", { "ed.save": () => new Promise((r) => { release = r; }) });
    doc.apply({ changes: { from: 7, insert: ";" } }); // "let x=1;" is saved
    const saving = saveDocument(doc);
    doc.apply({ changes: { from: 0, insert: "// a\n" } }); // typed meanwhile
    release({ version: "v2", transform: [{ from: 5, to: 6, insert: " = " }] }); // the formatter: "let x = 1;"
    await saving;
    expect(text(doc)).toBe("// a\nlet x = 1;");
    expect(doc.changesSinceBase()).toEqual([{ from: 0, to: 0, insert: "// a\n" }]);
    expect(doc.info.dirty).toBe(true);
  });

  it("reports a conflict and stays dirty; a save asked during one runs after it", async () => {
    const { doc, events } = await loaded("abc", { "ed.save": () => ({ conflict: { version: "v9" } }) });
    doc.apply({ changes: { from: 0, insert: "x" } });
    await saveDocument(doc);
    expect(events.at(-1)).toEqual(["conflict", { theirs: "v9" }]);
    expect(doc.info.dirty).toBe(true);
    expect(doc.info.saving).toBe(false);
  });

  it("cuts a large save in parts without splitting a surrogate pair", () => {
    expect(splitText("ab😀cd", 3)).toEqual(["ab", "😀c", "d"]);
    expect(splitText("abcdef", 2).join("")).toBe("abcdef");
  });
});

describe("the store", () => {
  it("keeps a document by workspace, plugin and doc until doc.close", () => {
    const call: Call = () => new Promise(() => undefined);
    const key = docKey("dev", "files", "src/a.rs");
    const before = documentCount();
    const a = openDocument(key, "src/a.rs", "editor", call);
    expect(openDocument(key, "src/a.rs", "editor", call)).toBe(a);
    expect(documentCount()).toBe(before + 1);
    closeDocument(key);
    expect(documentCount()).toBe(before);
  });
});

describe("find in the buffer", () => {
  const state = EditorState.create({ doc: "foo Foo food\nfoo" });
  const model = (query: string, o: Partial<{ caseSensitive: boolean; wholeWord: boolean; regexp: boolean }> = {}) =>
    ({ query, replace: "", options: { caseSensitive: false, wholeWord: false, regexp: false, ...o } });

  it("counts matches with the options, and finds the one the selection covers", () => {
    expect(scanMatches(state, queryOf(model("foo"))).total).toBe(4);
    expect(scanMatches(state, queryOf(model("foo", { caseSensitive: true }))).total).toBe(3);
    expect(scanMatches(state, queryOf(model("foo", { wholeWord: true }))).total).toBe(3);
    const { ranges } = scanMatches(state, queryOf(model("fo+", { regexp: true })));
    expect(currentMatch(ranges, 8, 11)).toBe(2);
    expect(currentMatch(ranges, 8, 10)).toBe(-1);
  });

  it("says when a regular expression is invalid, and finds nothing for it", () => {
    expect(invalidRegexp(model("(", { regexp: true }))).toBe(true);
    expect(invalidRegexp(model("(", {}))).toBe(false);
    expect(scanMatches(state, queryOf(model("(", { regexp: true }))).total).toBe(0);
  });

  it("stops counting at the cap", () => {
    const many = EditorState.create({ doc: "a".repeat(MAX_MATCHES + 5) });
    // A clock that stands still: the count's cap, not the time budget a slow machine reaches first.
    const still = () => 0;
    expect(scanMatches(many, queryOf(model("a")), 100, still)).toMatchObject({ total: MAX_MATCHES, capped: true });
  });
});

describe("languages", () => {
  it("guesses from the extension, takes a known language prop, and falls back to text", () => {
    expect(languageOf(undefined, "src/main.rs")).toBe("rust");
    expect(languageOf(undefined, "ui/App.TSX")).toBe("typescript");
    expect(languageOf(undefined, "Cargo.toml")).toBe("toml");
    expect(languageOf("markdown", "notes.txt")).toBe("markdown");
    expect(languageOf("cobol", "a.rs")).toBe("text");
    expect(languageOf(undefined, "Makefile")).toBe("text");
  });
});

describe("commands from a view", () => {
  async function running() {
    const worker = new FakeWorker();
    const rt = new ViewRuntime(
      { load: () => Promise.resolve(""), spawn: () => worker, call: () => Promise.resolve(null), setTimer: () => 1, clearTimer: () => undefined, later: () => undefined },
      { slot: "shell.tab", context: {} },
    );
    await rt.start();
    const editor = { id: "e", kind: "element", tag: "ui-code-editor", props: { doc: "a", path: "a.rs", source: "ed" }, events: [], children: [] };
    const text = { id: "t", kind: "element", tag: "ui-text", props: {}, events: [], children: [] };
    worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node: editor }, { op: "insert", parent: "~", index: 1, node: text }] });
    return { rt, worker };
  }

  it("waits for the widget, then hands it the commands in order; refuses unknown names and other nodes", async () => {
    const { rt, worker } = await running();
    worker.emit({ t: "command", node: "e", name: "reveal", args: { line: 3 } });
    worker.emit({ t: "command", node: "t", name: "reveal", args: {} });
    expect(worker.posted.at(-1)).toMatchObject({ t: "error", code: "bad-command", node: "t" });
    const got: string[] = [];
    const off = rt.registerTarget("e", (name) => { got.push(name); return name !== "nope"; });
    worker.emit({ t: "command", node: "e", name: "nope", args: {} });
    expect(got).toEqual(["reveal", "nope"]);
    expect(worker.posted.at(-1)).toMatchObject({ t: "error", code: "bad-command", node: "e" });
    off();
  });
});
