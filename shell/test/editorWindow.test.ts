// Window mode (stage E2): a huge file read a page at a time, its line numbers the file's, the page
// moved for a far line with the older answer dropped, and the pure parts of the disk find and
// of the file's scroll bar.

import { describe, expect, it } from "vitest";
import { EditorDocument, type Call } from "../src/editor/document";
import { lineOffset, stateLine } from "../src/editor/page";
import { lineColOf, offsetOf } from "../src/editor/reveal";
import { hasLongLine, LONG_LINE, loadDocument, pageStart, WINDOW_LINES } from "../src/editor/session";
import { EDGE_LINES, lineAtFraction, nextPageCentre, thumbOf, withLines } from "../src/editor/window";
import { matchAt, nextMatch, previousMatch, readFind } from "../src/editor/windowFind";

const LINES = 5000;
/** Lines one `.read` gives at most here, so a page takes several. */
const PER_READ = 700;

/** A backend for a file of `LINES` lines, `L1` to `L5000`; `delay` holds a read's answer by line. */
function hugeFile(opts: { version?: () => string; delay?: (from: number) => Promise<void>; mode?: "buffer" | "window" } = {}) {
  const calls: { handler: string; args: Record<string, unknown> }[] = [];
  const version = opts.version ?? (() => "v1");
  const call: Call = async (handler, args) => {
    calls.push({ handler, args });
    if (handler === "ed.open") return { version: version(), size: 99_000_000, lines: LINES, eol: "\n", encoding: "utf-8", mode: opts.mode ?? "window", readOnly: true };
    if (handler === "ed.read") {
      const from = Number(args.from);
      const to = Math.min(Number(args.to), from + PER_READ - 1, LINES);
      await opts.delay?.(from);
      if (args.version !== version()) throw Object.assign(new Error("changed"), { code: "changed" });
      const lines = [];
      for (let n = from; n <= to; n++) lines.push(`L${n}`);
      return { version: version(), from, to, text: lines.join("\n") };
    }
    throw new Error(`no ${handler}`);
  };
  return { calls, call };
}

async function opened(opts: Parameters<typeof hugeFile>[0] = {}) {
  const b = hugeFile(opts);
  const doc = new EditorDocument("k", "big.log", "ed", b.call);
  const events: [string, unknown][] = [];
  doc.emit = (name, payload) => { events.push([name, payload]); };
  await loadDocument(doc);
  return { doc, events, calls: b.calls };
}

const lineText = (doc: EditorDocument, fileLine: number) => {
  const state = doc.state;
  if (!state) throw new Error("not loaded");
  return state.doc.line(stateLine(state, fileLine)).text;
};

describe("opening a huge file", () => {
  it("loads the first page in reads of at most 1 MiB, read-only, and says ready with the file's lines", async () => {
    const { doc, events, calls } = await opened();
    expect(doc.info.phase).toEqual({ kind: "ready" });
    expect(doc.info.mode).toBe("window");
    expect(doc.info.readOnly).toBe(true);
    expect(doc.info.page).toEqual({ from: 1, to: WINDOW_LINES, lines: LINES, long: false });
    expect(doc.state?.doc.lines).toBe(WINDOW_LINES);
    expect(calls.filter((c) => c.handler === "ed.read").map((c) => c.args.from)).toEqual([1, 701, 1401]);
    expect(events).toEqual([["ready", { version: "v1", mode: "window", lines: LINES, eol: "\n", encoding: "utf-8" }], ["dirty", { dirty: false, rev: 0 }]]);
  });

  it("opens a window for a node that asks for one, whatever open says", async () => {
    const b = hugeFile({ mode: "buffer" });
    const doc = new EditorDocument("k", "big.log", "ed", b.call);
    doc.wantWindow = true;
    await loadDocument(doc);
    expect(doc.info.mode).toBe("window");
    expect(doc.info.page?.to).toBe(WINDOW_LINES);
  });

  it("marks a page with a very long line", () => {
    expect(hasLongLine(`a\n${"x".repeat(LONG_LINE + 1)}\nb`)).toBe(true);
    expect(hasLongLine(`a\n${"x".repeat(LONG_LINE)}`)).toBe(false);
    expect(hasLongLine("")).toBe(false);
  });
});

describe("moving the page", () => {
  it("centres a page on a far line, keeps it inside the file", () => {
    expect(pageStart(1, LINES)).toBe(1);
    expect(pageStart(2500, LINES)).toBe(1500);
    expect(pageStart(4990, LINES)).toBe(LINES - WINDOW_LINES + 1);
    expect(pageStart(40, 100)).toBe(1);
  });

  it("loads the page around a line off it: numbers are the file's, no edit, the view hears change", async () => {
    const { doc, events } = await opened();
    let ran = false;
    await withLines(doc, 4000, 4000, () => { ran = true; });
    expect(ran).toBe(true);
    expect(doc.info.page).toMatchObject({ from: 3000, to: 4999 });
    const state = doc.state;
    if (!state) throw new Error("not loaded");
    expect(lineOffset(state)).toBe(2999);
    expect(lineText(doc, 4000)).toBe("L4000");
    expect(lineColOf(state, offsetOf(state, { line: 4000, col: 2 }))).toEqual({ line: 4000, col: 2 });
    expect(doc.rev).toBe(0);
    expect(doc.info.dirty).toBe(false);
    expect(events.at(-1)).toEqual(["change", { rev: 0, lines: LINES }]);
  });

  it("runs at once, with no read, for a line the page holds", async () => {
    const { doc, calls } = await opened();
    const reads = calls.length;
    let ran = false;
    await withLines(doc, 10, 12, () => { ran = true; });
    expect(ran).toBe(true);
    expect(calls).toHaveLength(reads);
  });

  it("drops a load a newer one replaced", async () => {
    let release: (() => void) | null = null;
    const gate = new Promise<void>((resolve) => { release = resolve; });
    let holding = false;
    const { doc } = await opened({ delay: async (from) => { if (holding && from < 3000) await gate; } });
    holding = true;
    const done: number[] = [];
    const first = withLines(doc, 2500, 2500, () => { done.push(2500); });
    const second = withLines(doc, 4500, 4500, () => { done.push(4500); });
    await second;
    (release as (() => void) | null)?.();
    await first;
    expect(done).toEqual([4500]);
    expect(doc.info.page?.from).toBe(3001);
  });

  it("opens the file again when it changed under the page", async () => {
    let version = "v1";
    const { doc, calls } = await opened({ version: () => version });
    version = "v2";
    await withLines(doc, 4000, 4000, () => undefined);
    // The reload runs on its own: wait for it.
    for (let i = 0; i < 20 && doc.base !== "v2"; i++) await new Promise((r) => setTimeout(r, 0));
    expect(calls.filter((c) => c.handler === "ed.open")).toHaveLength(2);
    expect(doc.base).toBe("v2");
    expect(doc.info.page?.from).toBe(1);
  });

  it("asks for the next page only near an edge that is not the file's", () => {
    const page = { from: 1001, to: 3000, lines: LINES, long: false };
    expect(nextPageCentre(page, 2000, 2040)).toBeNull();
    expect(nextPageCentre(page, 3000 - EDGE_LINES + 10, 3000 - EDGE_LINES + 50)).toBe(3000 - EDGE_LINES + 30);
    expect(nextPageCentre(page, 1010, 1050)).toBe(1030);
    expect(nextPageCentre({ ...page, from: 1 }, 5, 45)).toBeNull();
    expect(nextPageCentre({ ...page, from: 3001, to: LINES }, 4980, 5000)).toBeNull();
  });
});

describe("the find over the disk", () => {
  const matches = [
    { line: 3, from: 4, to: 7 },
    { line: 3, from: 10, to: 13 },
    { line: 900, from: 0, to: 3 },
  ];

  it("finds the next and previous match from a place, strictly", () => {
    expect(nextMatch(matches, { line: 1, col: 0 })).toBe(0);
    expect(nextMatch(matches, { line: 3, col: 4 })).toBe(1);
    expect(nextMatch(matches, { line: 900, col: 0 })).toBe(-1);
    expect(previousMatch(matches, { line: 900, col: 0 })).toBe(1);
    expect(previousMatch(matches, { line: 3, col: 4 })).toBe(-1);
  });

  it("knows the match the selection is on", () => {
    expect(matchAt(matches, { line: 3, col: 10 }, { line: 3, col: 13 })).toBe(1);
    expect(matchAt(matches, { line: 3, col: 10 }, { line: 3, col: 12 })).toBe(-1);
    expect(matchAt(matches, { line: 3, col: 4 }, { line: 4, col: 7 })).toBe(-1);
    expect(matchAt([], { line: 1, col: 0 }, { line: 1, col: 0 })).toBe(-1);
  });

  it("checks find's answer", () => {
    expect(readFind({ version: "v", matches: [{ line: 1, from: 0, to: 2 }, { line: 0, from: 0, to: 1 }], done: false, cursor: "c", scanned: 40 }))
      .toEqual({ version: "v", matches: [{ line: 1, from: 0, to: 2 }], done: false, cursor: "c", scanned: 40 });
    expect(() => readFind({ version: "v", matches: [], done: false, scanned: 1 })).toThrow(/cursor/);
    expect(() => readFind({ matches: [] })).toThrow(/version/);
  });
});

describe("the file's scroll bar", () => {
  it("puts the thumb where the screen is in the file", () => {
    expect(thumbOf(1, 40, 4000)).toEqual({ at: 0, size: 0.01 });
    expect(thumbOf(3961, 4000, 4000).at).toBe(1);
    expect(thumbOf(1, 40, 20)).toEqual({ at: 0, size: 1 });
  });

  it("turns a place on the track into the first line on screen", () => {
    expect(lineAtFraction(0, 40, 4000)).toBe(1);
    expect(lineAtFraction(0.5, 40, 4000)).toBe(1981);
    expect(lineAtFraction(1, 40, 4000)).toBe(3961);
  });
});
