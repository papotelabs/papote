// Fixes in shell/src/editor's document store (review S10, 2026-12-07): a rebase that reloads the
// file does not overwrite what is typed while it reads; a document a `ui-diff` side follows is not
// evicted; a failed save does not leave a second save queued; the diff with a whitespace option
// and the buffer's match count are bounded in time; the change bars are worked out for the lines
// drawn only.

import { EditorState, Text } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import { EditorDocument, type Call } from "../src/editor/document";
import { whitespaceChanges } from "../src/editor/diffWhitespace";
import { changesByLine } from "../src/editor/extensionField";
import type { ContributionMarks } from "../src/editor/extensionItems";
import { queryOf, scanMatches } from "../src/editor/find";
import { closeDocument, docKey, documentCount, loadDocument, openDocument, saveDocument, trimDocuments } from "../src/editor/session";
import { rebaseDocument } from "../src/editor/sync";

type Answers = Record<string, (args: Record<string, unknown>) => unknown>;

function backend(answers: Answers) {
  const calls: string[] = [];
  const call: Call = (handler, args) => {
    calls.push(handler);
    const answer = answers[handler];
    return answer ? Promise.resolve(answer(args)) : Promise.reject(new Error(`no ${handler}`));
  };
  return { calls, call };
}

const open = (text: string, version = "v1") => ({ version, size: text.length, lines: text.split("\n").length, eol: "\n", encoding: "utf-8", mode: "buffer", text });

async function loaded(answers: Answers) {
  const b = backend(answers);
  const doc = new EditorDocument("k", "a.rs", "ed", b.call);
  const events: [string, unknown][] = [];
  doc.emit = (name, payload) => { events.push([name, payload]); };
  await loadDocument(doc);
  return { doc, events, calls: b.calls };
}

describe("a rebase that reads the whole file again", () => {
  it("keeps what is typed during the read, and says conflict", async () => {
    let opens = 0;
    let release: () => void = () => undefined;
    const { doc, events } = await loaded({
      "ed.open": () => {
        opens += 1;
        if (opens === 1) return open("a\nb\n");
        return new Promise((resolve) => { release = () => { resolve(open("disk\n", "v2")); }; });
      },
      "ed.changes": () => ({ version: "v2", reload: true }),
    });
    const rebase = rebaseDocument(doc);
    await new Promise((r) => setTimeout(r, 0));
    doc.apply({ changes: { from: 0, insert: "typed " } });
    release();
    await rebase;
    expect(doc.state?.doc.toString()).toBe("typed a\nb\n");
    expect(doc.base).toBe("v1");
    expect(events.filter(([n]) => n === "conflict")).toEqual([["conflict", { theirs: "v2" }]]);
  });

  it("replaces a buffer still clean once read", async () => {
    let opens = 0;
    const { doc } = await loaded({
      "ed.open": () => (++opens === 1 ? open("a\n") : open("disk\n", "v2")),
      "ed.changes": () => ({ version: "v2", reload: true }),
    });
    await rebaseDocument(doc);
    expect(doc.state?.doc.toString()).toBe("disk\n");
    expect(doc.base).toBe("v2");
  });
});

describe("the document store", () => {
  it("keeps a clean document a ui-diff side follows", async () => {
    const call: Call = () => Promise.resolve(open("x"));
    const key = docKey("w", "review", "followed");
    const doc = openDocument(key, "a.rs", "ed", call);
    await new Promise((r) => setTimeout(r, 0));
    const observe = () => undefined;
    doc.observers.add(observe);
    const before = documentCount();
    trimDocuments(undefined, 0);
    expect(documentCount()).toBe(before);
    doc.observers.delete(observe);
    trimDocuments(undefined, 0);
    expect(documentCount()).toBe(before - 1);
    closeDocument(key);
  });

  it("does not save twice after a failed save that had another asked meanwhile", async () => {
    let saves = 0;
    let fail = true;
    const { doc } = await loaded({
      "ed.open": () => open("a"),
      "ed.save": () => {
        saves += 1;
        if (fail) return Promise.reject(new Error("disk full"));
        return { version: `v${String(saves + 1)}` };
      },
    });
    doc.apply({ changes: { from: 1, insert: "!" } });
    const first = saveDocument(doc);
    void saveDocument(doc); // asked while the first runs
    await first;
    expect(doc.saveAgain).toBe(false);
    fail = false;
    saves = 0;
    await saveDocument(doc);
    expect(saves).toBe(1);
  });
});

describe("work on the UI thread", () => {
  it("bounds the whitespace diff of two large, unlike texts in time", () => {
    const lines = (seed: string) => Array.from({ length: 20_000 }, (_, i) => `${seed}${String((i * 7919) % 20_000)} `).join("\n");
    const started = performance.now();
    const changes = whitespaceChanges(lines("a"), lines("b"), "ignore-change");
    expect(changes.length).toBeGreaterThan(0);
    expect(performance.now() - started).toBeLessThan(5_000);
  });

  it("stops counting the buffer's matches when its time is up, as capped", () => {
    const state = EditorState.create({ doc: "a ".repeat(5_000) });
    let clock = 0;
    const list = scanMatches(state, queryOf({ query: "a", replace: "", options: { caseSensitive: false, wholeWord: false, regexp: false } }), 10, () => (clock += 1));
    expect(list.capped).toBe(true);
    expect(list.total).toBeLessThan(5_000);
    expect(list.total).toBe(list.ranges.length);
  });

  it("works out the change bars of the lines drawn only", () => {
    const doc = Text.of(Array.from({ length: 100_000 }, (_, i) => `line ${String(i)}`));
    const marks: ContributionMarks = {
      by: { key: "k", slot: "changes", plugin: "git", priority: 0, live: false },
      gutter: [], diagnostics: [], lens: [],
      changes: [{ kind: "added", from: 0, to: doc.line(doc.lines).from, below: false, title: null }],
      symbols: [], hints: [], folds: [],
    };
    const within = { from: doc.line(500).from, to: doc.line(520).to };
    const lines = changesByLine([marks], doc, within);
    expect(lines.size).toBe(21);
    expect(lines.get(doc.line(500).from)?.bar).toBe("added");
    expect(changesByLine([marks], doc).size).toBe(100_000);
  });
});
