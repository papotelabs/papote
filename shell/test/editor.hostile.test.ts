// The code editor's pure parts and its document loading, when the file or the backend is hostile:
// huge files, binary content, answers that lie about lines and versions, sizes that are NaN or
// negative, and diffs of documents that do not match.

import { searchedChars } from "./steps";
import { ChangeSet, Text } from "@codemirror/state";
import { describe, expect, it, vi } from "vitest";
import { EditorDocument, type Call } from "../src/editor/document";
import { checkSides, DIFF_MAX_CHARS, overLimit, readSide, sideOf, textFrom, type SideSpec } from "../src/editor/diffSides";
import { changeSetOf, changedLinesAfter, diffChanges, planRebase, spansMeet, touchedLines, type LineSpan } from "../src/editor/merge";
import { lineColArg, num } from "../src/editor/reveal";
import { hasLongLine, LONG_LINE, loadDocument, pageStart, readOpen, readPart, splitText, WINDOW_LINES } from "../src/editor/session";
import { lineAtFraction, nextPageCentre, pageHolds, thumbOf } from "../src/editor/window";

/** Milliseconds `fn` took. */
function took(fn: () => void): number {
  const start = performance.now();
  fn();
  return performance.now() - start;
}

const LONE_HIGH = String.fromCharCode(0xd800);
const GRIN = String.fromCodePoint(0x1f600);

describe("answers of a backend that lies", () => {
  it("refuses an `open` whose numbers are NaN, negative, fractional or text", () => {
    const ok = { version: "v1", size: 5, lines: 2, mode: "buffer" };
    expect(readOpen(ok)).toMatchObject({ version: "v1", lines: 2, mode: "buffer", eol: "\n", encoding: "utf-8" });
    for (const lines of [Number.NaN, -1, 1.5, "2", null, undefined, Number.POSITIVE_INFINITY]) {
      expect(() => readOpen({ ...ok, lines }), String(lines)).toThrow(/open's answer/);
    }
    for (const mode of ["__proto__", "constructor", "", "Buffer", 1, null]) expect(() => readOpen({ ...ok, mode }), String(mode)).toThrow();
    for (const bad of [null, undefined, 5, "x", []]) expect(() => readOpen(bad), JSON.stringify(bad)).toThrow(/no object/);
    expect(readOpen({ ...ok, size: Number.NaN })).toMatchObject({ size: 0 });
    expect(readOpen({ ...ok, size: -5 })).toMatchObject({ size: 0 });
    expect(readOpen({ ...ok, eol: 5, encoding: {} })).toMatchObject({ eol: "\n", encoding: "utf-8" });
    expect(() => readOpen({ ...ok, text: 5 })).toThrow();
  });

  it("answers a binary file as binary whatever else the answer holds", () => {
    expect(readOpen({ binary: true })).toEqual({ binary: true });
    expect(readOpen({ binary: true, version: 5, lines: Number.NaN })).toEqual({ binary: true });
    expect(() => readOpen({ binary: "true", version: "v" })).toThrow();
  });

  it("refuses a `read` whose from, to or text are not what they must be", () => {
    expect(readPart({ version: "v", from: 1, to: 3, text: "a\nb\nc" })).toEqual({ version: "v", from: 1, to: 3, text: "a\nb\nc" });
    for (const bad of [{ version: "v", from: -1, to: 3, text: "" }, { version: "v", from: 1, to: Number.NaN, text: "" }, { version: "v", from: 1.5, to: 2, text: "" }, { version: "v", from: 1, to: 2 }, { version: 1, from: 1, to: 2, text: "" }, null, []]) {
      expect(() => readPart(bad), JSON.stringify(bad)).toThrow();
    }
  });

  it("splits text into pieces that join back to it, whatever the piece size, never splitting a pair", () => {
    const text = `${GRIN.repeat(500)}ab${LONE_HIGH}${GRIN}`;
    const isHigh = (unit: number) => unit >= 0xd800 && unit <= 0xdbff;
    const isLow = (unit: number) => unit >= 0xdc00 && unit <= 0xdfff;
    for (const size of [2, 3, 4, 5, 7, 100, 1e9, Number.POSITIVE_INFINITY]) {
      const pieces = splitText(text, size);
      expect(pieces.join(""), String(size)).toBe(text);
      let at = 0;
      for (const piece of pieces) {
        if (size < 1e9) expect(piece.length).toBeLessThanOrEqual(size);
        at += piece.length;
        expect(isHigh(text.charCodeAt(at - 1)) && isLow(text.charCodeAt(at)), `${size} split a pair at ${at}`).toBe(false);
      }
    }
  });

  it("ends for a piece size that is zero, negative, one, NaN or fractional, rather than looping for ever", () => {
    const text = `${GRIN.repeat(100)}text`;
    for (const size of [0, -1, -1e9, 1, 0.5, 1.9, Number.NaN, Number.NEGATIVE_INFINITY]) {
      const pieces = splitText(text, size);
      expect(pieces.join(""), String(size)).toBe(text);
      expect(pieces.length, String(size)).toBeLessThanOrEqual(text.length);
    }
    expect(splitText("", 0)).toEqual([]);
    expect(splitText("", Number.NaN)).toEqual([]);
  });

  it("splits ten million characters into pieces in linear time: one read and one slice a piece", () => {
    // Steps, not time: a split that cut the rest again for each piece, or read each character,
    // would slice the text many times over or call once a character.
    const text = "é".repeat(10_000_000);
    const split = () => {
      const slice = vi.spyOn(String.prototype, "slice");
      const codePointAt = vi.spyOn(String.prototype, "codePointAt");
      try {
        const out = splitText(text, 262_144);
        return { pieces: out, calls: slice.mock.calls.length + codePointAt.mock.calls.length, sliced: slice.mock.results.reduce((sum, r) => sum + String(r.value).length, 0) };
      } finally {
        slice.mockRestore();
        codePointAt.mockRestore();
      }
    };
    const { pieces, calls, sliced } = split();
    expect(pieces).toHaveLength(Math.ceil(10_000_000 / 262_144));
    expect(calls).toBeLessThanOrEqual(2 * pieces.length);
    expect(sliced).toBe(text.length);
  });

  it("finds a long line in a file of fifty million characters in linear time", () => {
    // Characters searched, not time: each line's end is searched for from the line's start.
    const lines = `${"short line\n".repeat(100_000)}${"x".repeat(LONG_LINE + 1)}`;
    let long = false;
    expect(searchedChars(() => { long = hasLongLine(lines); })).toBeLessThanOrEqual(lines.length);
    expect(long).toBe(true);
    expect(hasLongLine(`${"short line\n".repeat(4_500_000)}${"x".repeat(LONG_LINE + 1)}`)).toBe(true);
    expect(hasLongLine(`${"x".repeat(LONG_LINE)}\n${"y".repeat(LONG_LINE)}`)).toBe(false);
    expect(hasLongLine("\n".repeat(1_000_000))).toBe(false);
    expect(hasLongLine("")).toBe(false);
  });
});

describe("loading a document from a backend", () => {
  function document(call: Call) {
    const doc = new EditorDocument("k", "f.txt", "ed", call);
    const events: [string, unknown][] = [];
    doc.emit = (name, payload) => { events.push([name, payload]); };
    return { doc, events };
  }

  it("shows a binary file as binary, and says so once", async () => {
    const { doc, events } = document(() => Promise.resolve({ binary: true }));
    await loadDocument(doc);
    expect(doc.info.phase.kind).toBe("binary");
    expect(events).toEqual([["error", { code: "binary", message: "The file is not text." }]]);
  });

  it("loads a text of ten million characters sent whole, and one read in a thousand parts", async () => {
    const whole = `${"0123456789".repeat(99)}\n`.repeat(10_000);
    const a = document(() => Promise.resolve({ version: "v", size: whole.length, lines: 10_001, mode: "buffer", text: whole }));
    await loadDocument(a.doc);
    expect(a.doc.info.phase.kind).toBe("ready");
    expect(a.events.map((e) => e[0])).toEqual(["ready", "dirty"]);
    const parts = (from: number) => Array.from({ length: 10 }, (_, i) => `line ${from + i}`).join("\n");
    const b = document((handler, args) => {
      if (handler === "ed.open") return Promise.resolve({ version: "v", size: 1, lines: 10_000, mode: "buffer" });
      const from = Number(args.from);
      return Promise.resolve({ version: "v", from, to: from + 9, text: parts(from) });
    });
    await loadDocument(b.doc);
    expect(b.doc.info.phase.kind).toBe("ready");
    expect(b.doc.state?.doc.lines).toBe(10_000);
  });

  it("fails, and does not loop, for a backend whose answers do not move on", async () => {
    let reads = 0;
    const { doc, events } = document((handler) => {
      if (handler === "ed.open") return Promise.resolve({ version: "v", size: 1, lines: 100, mode: "buffer" });
      reads += 1;
      return Promise.resolve({ version: "v", from: 1, to: 1, text: "same" });
    });
    await loadDocument(doc);
    expect(doc.info.phase).toMatchObject({ kind: "failed", code: "bad-answer" });
    expect(reads).toBe(2);
    expect(events.at(-1)).toEqual(["error", expect.objectContaining({ code: "bad-answer" })]);
  });

  it("fails after three tries for a file that changes under every read", async () => {
    let opens = 0;
    const { doc } = document((handler) => {
      if (handler === "ed.open") {
        opens += 1;
        return Promise.resolve({ version: `v${opens}`, size: 1, lines: 2, mode: "buffer" });
      }
      return Promise.resolve({ version: "other", from: 1, to: 2, text: "a\nb" });
    });
    await loadDocument(doc);
    expect(doc.info.phase).toMatchObject({ kind: "failed", code: "changed" });
    expect(opens).toBeLessThanOrEqual(5);
  });

  it("fails, with the backend's own code, when it throws something that is not an Error", async () => {
    for (const thrown of ["text", 5, null, undefined, { code: "x" }, { message: 5 }]) {
      // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors -- a backend may throw anything
      const { doc } = document(() => Promise.reject(thrown));
      await loadDocument(doc);
      expect(doc.info.phase.kind, JSON.stringify(thrown)).toBe("failed");
    }
  });

  it("holds a file claiming a hundred million lines as a window, not as a buffer", async () => {
    const { doc } = document((handler, args) => {
      if (handler === "ed.open") return Promise.resolve({ version: "v", size: 4e9, lines: 100_000_000, mode: "window", readOnly: true });
      const from = Number(args.from);
      const to = Math.min(Number(args.to), from + 99);
      return Promise.resolve({ version: "v", from, to, text: Array.from({ length: to - from + 1 }, (_, i) => `L${from + i}`).join("\n") });
    });
    await loadDocument(doc);
    expect(doc.info.phase.kind).toBe("ready");
    expect(doc.info.page?.lines).toBe(100_000_000);
    expect(doc.info.page?.to).toBeLessThanOrEqual(WINDOW_LINES);
  });
});

describe("windows and scroll bars with numbers that are not numbers", () => {
  it("keeps the thumb inside its track for NaN, negative and infinite lines", () => {
    const odd = [Number.NaN, -5, 0, 1e18, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY];
    for (const first of odd) {
      for (const last of odd) {
        for (const lines of odd) {
          const thumb = thumbOf(first, last, lines);
          expect(Number.isFinite(thumb.at) && Number.isFinite(thumb.size), `${first} ${last} ${lines}`).toBe(true);
          expect(thumb.at).toBeGreaterThanOrEqual(0);
          expect(thumb.at).toBeLessThanOrEqual(1);
          expect(thumb.size).toBeGreaterThan(0);
          expect(thumb.size).toBeLessThanOrEqual(1);
        }
      }
    }
  });

  it("answers a line inside the file for a pointer at NaN, infinite or far outside the track", () => {
    for (const fraction of [Number.NaN, -1, 2, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY]) {
      const line = lineAtFraction(fraction, 40, 100_000);
      expect(Number.isInteger(line), String(fraction)).toBe(true);
      expect(line).toBeGreaterThanOrEqual(1);
      expect(line).toBeLessThanOrEqual(100_000 - 40 + 1);
    }
    expect(lineAtFraction(0.5, 40, 100)).toBe(31);
    expect(lineAtFraction(0.5, 500, 100)).toBe(1);
  });

  it("starts a page inside the file for any line, and asks for no page where the page holds enough", () => {
    for (const line of [-1e9, -1, 0, 0.4, 1e9, 1e18]) expect(pageStart(line, 1_000_000), String(line)).toBeGreaterThanOrEqual(1);
    expect(pageStart(10, 100)).toBe(1);
    expect(pageStart(1e9, 100_000)).toBe(100_000 - WINDOW_LINES + 1);
    const page = { from: 1, to: 100_000, lines: 100_000, long: false };
    expect(nextPageCentre(page, 40_000, 40_040)).toBeNull();
    expect(nextPageCentre({ from: 1, to: 100, lines: 100, long: false }, 1, 100)).toBeNull();
    expect(pageHolds(page, 5, 4)).toBe(true);
    expect(pageHolds(page, 0)).toBe(false);
  });

  it("reads a reveal's numbers only when they are finite", () => {
    for (const bad of [Number.NaN, Number.POSITIVE_INFINITY, "5", null, undefined, {}, [], 5n]) expect(num(bad), typeof bad).toBeNull();
    expect(num(-3)).toBe(-3);
    expect(lineColArg({ line: Number.NaN })).toBeNull();
    expect(lineColArg({ line: 3, col: Number.POSITIVE_INFINITY })).toEqual({ line: 3, col: 0 });
    expect(lineColArg("3")).toBeNull();
    expect(lineColArg(null)).toBeNull();
  });
});

describe("diffs of documents that do not match", () => {
  const text = (...lines: string[]) => Text.of(lines);

  it("makes a change set that turns one text into another, however unlike they are", () => {
    const a = text("one", "two", "three");
    const b = text("completely", "different", "text", "here");
    expect(diffChanges(a, b).apply(a).toString()).toBe(b.toString());
    expect(diffChanges(a, a).empty).toBe(true);
    expect(diffChanges(text(""), b).apply(text("")).toString()).toBe(b.toString());
    expect(diffChanges(a, text("")).apply(a).toString()).toBe("");
  });

  it("diffs two unrelated texts of a megabyte each, within the diff's own time limit", () => {
    const line = (seed: number, i: number) => ((seed * 7919 + i * 104_729) % 1_000_003).toString(36).repeat(5);
    const a = Text.of(Array.from({ length: 40_000 }, (_, i) => line(1, i)));
    const b = Text.of(Array.from({ length: 40_000 }, (_, i) => line(2, i)));
    const sets: ChangeSet[] = [];
    expect(took(() => { sets.push(diffChanges(a, b)); })).toBeLessThan(15_000);
    expect(sets[0]?.apply(a).toString()).toBe(b.toString());
  });

  it("diffs a text with itself shifted, with lone surrogates, and with an astral character cut", () => {
    const a = text(`x${LONE_HIGH}y`, GRIN.repeat(2));
    const b = text(`x${LONE_HIGH}z`, GRIN);
    expect(diffChanges(a, b).apply(a).toString()).toBe(b.toString());
  });

  it("makes a change set only of changes that fit the text: sorted, inside it, whole numbers", () => {
    const fits = [{ from: 0, to: 1, insert: "x" }, { from: 2, to: 2, insert: "y" }];
    expect(changeSetOf(fits, 5)?.apply(text("hello")).toString()).toBe("xeylllo".slice(0, 0) + "xeyllo");
    expect(changeSetOf([], 5)?.empty).toBe(true);
    const bad: { from: number; to: number; insert: string }[][] = [
      [{ from: -1, to: 1, insert: "" }],
      [{ from: 3, to: 2, insert: "" }],
      [{ from: 0, to: 6, insert: "" }],
      [{ from: 2, to: 3, insert: "" }, { from: 0, to: 1, insert: "" }],
      [{ from: 0, to: 3, insert: "" }, { from: 2, to: 4, insert: "" }],
      [{ from: Number.NaN, to: 1, insert: "" }],
      [{ from: 0, to: Number.POSITIVE_INFINITY, insert: "" }],
      [{ from: 0.5, to: 1.5, insert: "" }],
    ];
    for (const changes of bad) expect(changeSetOf(changes, 5), JSON.stringify(changes)).toBeNull();
  });

  it("plans a rebase of edits made against a text that is not the one the disk's changes start from", () => {
    const base = text("a", "b", "c");
    const mine = changeSetOf([{ from: 0, to: 1, insert: "A" }], base.length);
    expect(mine).not.toBeNull();
    const disk = diffChanges(base, text("a", "b", "c", "d"));
    const plan = planRebase(base, mine ?? ChangeSet.empty(0), disk);
    expect(plan.kind).toBe("merge");
    const mismatched = ChangeSet.of([{ from: 0, to: 1, insert: "q" }], 500);
    expect(planRebase(base, mismatched, disk)).toEqual({ kind: "conflict" });
    expect(planRebase(base, mine ?? ChangeSet.empty(0), mismatched)).toEqual({ kind: "conflict" });
    expect(planRebase(text("shorter"), mine ?? ChangeSet.empty(0), disk)).toEqual({ kind: "conflict" });
  });

  it("finds an overlap by line, however many ranges there are", () => {
    expect(spansMeet([], [[1, 2]])).toBe(false);
    expect(spansMeet([[1, 2]], [[2, 3]])).toBe(true);
    expect(spansMeet([[1, 1]], [[2, 2]])).toBe(false);
    // Steps, not time: each step reads one span of each list and moves past one of them, so two
    // lists of 25,000 take at most 100,000 reads, where comparing every pair would take 625 million.
    let reads = 0;
    const counted = (spans: LineSpan[]): LineSpan[] =>
      new Proxy(spans, {
        get(target, key, receiver) {
          if (typeof key === "string" && Number.isInteger(Number(key))) reads += 1;
          return Reflect.get(target, key, receiver) as unknown;
        },
      });
    const many = counted(Array.from({ length: 25_000 }, (_, i) => [i * 4 + 1, i * 4 + 2] as const));
    const others = counted(Array.from({ length: 25_000 }, (_, i) => [i * 4 + 3, i * 4 + 4] as const));
    expect(spansMeet(many, others)).toBe(false);
    expect(reads).toBeLessThanOrEqual(2 * (25_000 + 25_000));
  });

  it("counts the changed lines of a set that touches every line of a big text", () => {
    const doc = Text.of(Array.from({ length: 100_000 }, (_, i) => `line ${i}`));
    const starts = Array.from({ length: 100_000 }, (_, i) => doc.line(i + 1).from);
    const set = ChangeSet.of(starts.map((from) => ({ from, to: from + 1, insert: "L" })), doc.length);
    const after = set.apply(doc);
    const changed = changedLinesAfter(set, after, 100);
    expect(changed.count).toBe(100_000);
    expect(changed.lines).toHaveLength(100);
    expect(touchedLines(set, doc).length).toBeGreaterThan(0);
    expect(changedLinesAfter(set, after, 0).lines).toEqual([]);
    expect(changedLinesAfter(set, after, Number.NaN).lines).toEqual([]);
  }, 30_000);
});

describe("the diff's sides", () => {
  const source = (over: Partial<Extract<SideSpec, { kind: "source" }>> = {}): Extract<SideSpec, { kind: "source" }> => ({ kind: "source", label: "L", source: "ed", args: {}, ...over });

  it("reads a side that is not a side as none, whatever it holds", () => {
    for (const bad of [null, 5, "x", [], {}, { doc: "" }, { doc: 5 }, { source: "has space" }, { source: "../x" }, { source: "__proto__.x;" }, { source: "ed", args: [] }, { source: "ed", args: "x" }]) {
      expect(sideOf(bad), JSON.stringify(bad)).toBeNull();
    }
    expect(sideOf({ label: { toString: () => "x" }, doc: "d" })).toEqual({ kind: "doc", label: "", doc: "d" });
    expect(sideOf({ label: "L", source: "ed", args: JSON.parse('{"__proto__":{"polluted":1}}') as unknown })).toMatchObject({ kind: "source", source: "ed" });
    expect(({} as { polluted?: unknown }).polluted).toBeUndefined();
  });

  it("asks for sides both given, and for a document to resolve into", () => {
    const doc: SideSpec = { kind: "doc", label: "d", doc: "x" };
    expect(checkSides(null, doc, false)).toMatchObject({ code: "bad-side" });
    expect(checkSides(doc, null, false)).toMatchObject({ code: "bad-side" });
    expect(checkSides(doc, source(), true)).toMatchObject({ code: "bad-side" });
    expect(checkSides(source(), doc, true)).toBeNull();
    expect(checkSides(source(), source(), false)).toBeNull();
  });

  it("refuses a binary side, a window, and a size over the limit, however the size is written", async () => {
    await expect(readSide(() => Promise.resolve({ binary: true }), source())).rejects.toMatchObject({ code: "binary" });
    await expect(readSide(() => Promise.resolve({ version: "v", size: 1, lines: 1, mode: "window" }), source())).rejects.toMatchObject({ code: "too-large" });
    await expect(readSide(() => Promise.resolve({ version: "v", size: DIFF_MAX_CHARS + 1, lines: 1, mode: "buffer" }), source())).rejects.toMatchObject({ code: "too-large" });
    await expect(readSide(() => Promise.resolve({ version: "v", size: Number.NaN, lines: 1, mode: "buffer", text: "ok" }), source())).resolves.toBeInstanceOf(Text);
  });

  it("gives up a side that changes under every read, and one whose parts do not line up", async () => {
    let n = 0;
    const changing: Parameters<typeof readSide>[0] = (handler) => {
      if (handler === "ed.open") return Promise.resolve({ version: `v${(n += 1)}`, size: 1, lines: 1, mode: "buffer" });
      return Promise.resolve({ version: "stale", from: 1, to: 1, text: "x" });
    };
    await expect(readSide(changing, source())).rejects.toMatchObject({ code: "changed" });
    expect(n).toBeLessThanOrEqual(4);
    const skewed: Parameters<typeof readSide>[0] = (handler) =>
      handler === "ed.open" ? Promise.resolve({ version: "v", size: 1, lines: 5, mode: "buffer" }) : Promise.resolve({ version: "v", from: 3, to: 5, text: "a\nb\nc" });
    await expect(readSide(skewed, source())).rejects.toMatchObject({ code: "bad-answer" });
  });

  it("counts a pair of sides over the limit by their length together", () => {
    const half = textFrom("x".repeat(DIFF_MAX_CHARS / 2));
    expect(overLimit(half, half)).toBe(false);
    expect(overLimit(half, textFrom("xy".repeat(1)))).toBe(false);
    expect(overLimit(half, textFrom("x".repeat(DIFF_MAX_CHARS / 2 + 1)))).toBe(true);
    expect(overLimit(textFrom(""), textFrom(""))).toBe(false);
  });
});
