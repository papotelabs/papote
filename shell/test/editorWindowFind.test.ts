// Window mode's find over the disk (windowFind.ts), on a fake view and a fake backend: the matches
// stream in slice by slice with the backend's cursor, next jumps to a match off the page and
// loads its page, a new query drops the old scan's answers, and a query the backend refuses
// reads as invalid.

import type { TransactionSpec } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { createRoot } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EditorDocument, type Call } from "../src/editor/document";
import { createFindModel, type FindEngine } from "../src/editor/find";
import { lineColOf } from "../src/editor/reveal";
import { loadDocument } from "../src/editor/session";
import { createWindowFind } from "../src/editor/windowFind";

const LINES = 6000;
/** Lines that hold the word, one match each. */
const HITS = [9, 120, 4500, 5900];
/** Lines one `.find` answer scans. */
const SLICE = 1000;

function backend(log: Record<string, unknown>[]) {
  const call: Call = async (handler, args) => {
    await Promise.resolve();
    if (handler === "ed.open") return { version: "v1", size: 99_000_000, lines: LINES, eol: "\n", encoding: "utf-8", mode: "window" };
    if (handler === "ed.read") {
      const from = Number(args.from);
      const to = Math.min(Number(args.to), LINES);
      const lines = [];
      for (let n = from; n <= to; n++) lines.push(HITS.includes(n) ? `x needle ${n}` : `line ${n}`);
      return { version: "v1", from, to, text: lines.join("\n") };
    }
    if (handler === "ed.find") {
      log.push(args);
      // A slice of the scan takes a while, as on a real disk.
      await new Promise((resolve) => setTimeout(resolve, 10));
      if (args.query === "(") throw Object.assign(new Error("unclosed group"), { code: "bad-query" });
      const start = typeof args.cursor === "string" ? Number(args.cursor) : 1;
      const end = Math.min(LINES, start + SLICE - 1);
      const matches = HITS.filter((n) => n >= start && n <= end && args.query === "needle").map((line) => ({ line, from: 2, to: 8 }));
      const done = end >= LINES;
      return { version: "v1", matches, done, scanned: end, ...(done ? {} : { cursor: String(end + 1) }) };
    }
    throw new Error(`no ${handler}`);
  };
  return call;
}

/** A view with no DOM: its state, and a dispatch the document lends to `apply`. */
function fakeView(doc: EditorDocument): EditorView {
  const view = {
    get state() {
      if (!doc.state) throw new Error("not loaded");
      return doc.state;
    },
    dispatch(spec: TransactionSpec) {
      if (doc.state) doc.track(doc.state.update(spec));
    },
  };
  doc.dispatcher = (spec) => { view.dispatch(spec); };
  return view as unknown as EditorView;
}

/** Waits for the scan's microtasks and the 200 ms settle. */
async function settle() {
  for (let i = 0; i < 6; i++) {
    await vi.advanceTimersByTimeAsync(250);
    for (let j = 0; j < 30; j++) await Promise.resolve();
  }
}

let dispose: (() => void) | null = null;
afterEach(() => {
  dispose?.();
  dispose = null;
  vi.useRealTimers();
});

async function setUp() {
  vi.useFakeTimers();
  const log: Record<string, unknown>[] = [];
  const doc = new EditorDocument("k", "big.log", "ed", backend(log));
  await loadDocument(doc);
  const view = fakeView(doc);
  const [model, setModel] = createFindModel();
  const finds: unknown[] = [];
  let engine!: FindEngine;
  createRoot((d) => {
    dispose = d;
    engine = createWindowFind({ doc, view, model, selTick: () => 0, onFind: (p) => { finds.push(p); } });
  });
  return { doc, view, model, setModel, engine, log, finds };
}

const where = (view: EditorView) => lineColOf(view.state, view.state.selection.main.from).line;

describe("find over the disk", () => {
  it("streams the matches in with the cursor, then says done", async () => {
    const { setModel, engine, log, finds } = await setUp();
    setModel("query", "needle");
    await settle();
    expect(log.map((a) => a.cursor)).toEqual([undefined, "1001", "2001", "3001", "4001", "5001"]);
    expect(log[0]).toMatchObject({ path: "big.log", version: "v1", query: "needle", options: { caseSensitive: false, wholeWord: false, regexp: false } });
    expect(engine.total()).toBe(4);
    expect(engine.progress()).toBeNull();
    expect(finds.at(-1)).toMatchObject({ query: "needle", count: 4, done: true });
  });

  it("selects the first match, then goes next across pages and wraps; previous goes back", async () => {
    const { doc, view, setModel, engine } = await setUp();
    setModel("query", "needle");
    await settle();
    expect(where(view)).toBe(9);
    expect(engine.current()).toBe(0);
    engine.go(true);
    await settle();
    expect(where(view)).toBe(120);
    engine.go(true);
    await settle();
    expect(where(view)).toBe(4500);
    expect(doc.info.page?.from).toBe(3500);
    engine.go(true);
    engine.go(true);
    await settle();
    expect(where(view)).toBe(9);
    engine.go(false);
    await settle();
    expect(where(view)).toBe(5900);
  });

  it("drops the old scan when the query changes", async () => {
    const { setModel, engine, log } = await setUp();
    setModel("query", "needle");
    // The scan starts after 200 ms; its first slice answers 10 ms later, the second is asked.
    await vi.advanceTimersByTimeAsync(215);
    expect(log).toHaveLength(2);
    setModel("query", "nothing");
    await settle();
    expect(engine.total()).toBe(0);
    expect(log.at(-1)).toMatchObject({ query: "nothing" });
    expect(log.filter((a) => a.query === "needle")).toHaveLength(2);
  });

  it("reads a query the backend refuses as invalid", async () => {
    const { setModel, engine } = await setUp();
    setModel("query", "(");
    await settle();
    expect(engine.invalid()).toBe(true);
    expect(engine.failure()).toBeNull();
  });
});
