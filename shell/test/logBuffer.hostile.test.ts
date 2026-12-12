// The log widget's buffer, a view's `append`, find and filter, when what reaches them is hostile:
// a flood of a million lines, a line of ten million characters, caps that are NaN or negative,
// arguments that are not what they say, queries a million characters long.

import { LOG_LINE_MAX_CHARS } from "@papote/plugin";
import { describe, expect, it } from "vitest";
import { appendOpOf, dividerOf, jsonBytes } from "../src/log/args";
import { PLAIN } from "../src/log/ansi";
import { LogBuffer } from "../src/log/buffer";
import { LogFilter } from "../src/log/filter";
import { LogFinder } from "../src/log/finder";
import { compile, isQuery, NO_OPTIONS } from "../src/log/match";
import { linesCap, maxLinesOf } from "../src/log/store";

const big = { lines: 10_000, bytes: 64 * 1024 * 1024 };
const texts = (b: LogBuffer) => Array.from({ length: b.held }, (_, i) => b.line(b.first + i)?.text);

/** Milliseconds `fn` took. */
function took(fn: () => void): number {
  const start = performance.now();
  fn();
  return performance.now() - start;
}

describe("the buffer: floods and very long lines", () => {
  it("takes a million lines in one chunk and keeps only the newest ten thousand", () => {
    const b = new LogBuffer(big);
    expect(took(() => { b.appendChunk("a line of log output\n".repeat(1_000_000)); })).toBeLessThan(10_000);
    expect([b.held, b.first, b.total, b.dropped]).toEqual([10_000, 990_001, 1_000_000, 990_000]);
    expect(b.line(1_000_000)?.text).toBe("a line of log output");
    expect(b.line(990_000)).toBeUndefined();
    expect(b.takeDropped()).toBe(990_000);
  });

  it("takes a million one-line chunks, as a program that flushes every line", () => {
    const b = new LogBuffer({ lines: 1000, bytes: 64 * 1024 * 1024 });
    let heard = 0;
    b.listen(() => { heard += 1; });
    expect(took(() => { for (let i = 0; i < 1_000_000; i += 1) b.appendChunk(`${i}\n`); })).toBeLessThan(15_000);
    expect([b.held, b.total, heard]).toEqual([1000, 1_000_000, 1_000_000]);
    expect(b.line(1_000_000)?.text).toBe("999999");
  });

  it("keeps a flood under the byte cap, whatever the line count", () => {
    const b = new LogBuffer({ lines: 5_000_000, bytes: 1_000_000 });
    b.appendChunk("0123456789".repeat(10).concat("\n").repeat(100_000));
    expect(b.bytes).toBeLessThanOrEqual(1_000_000);
    expect(b.held).toBeGreaterThan(0);
  });

  it("cuts a line of ten million characters at the cap and counts what it cut", () => {
    const b = new LogBuffer(big);
    b.appendChunk("x".repeat(10_000_000));
    const line = b.line(1);
    expect(line?.text).toHaveLength(LOG_LINE_MAX_CHARS);
    expect(line?.cut).toBe(10_000_000 - LOG_LINE_MAX_CHARS);
    expect(b.bytes).toBeLessThan(LOG_LINE_MAX_CHARS + 1000);
  });

  it("keeps one open line cut as twenty one-million-character chunks add to it", () => {
    const b = new LogBuffer(big);
    for (let i = 0; i < 20; i += 1) b.appendChunk("y".repeat(1_000_000));
    expect(b.held).toBe(1);
    expect(b.line(1)?.text).toHaveLength(LOG_LINE_MAX_CHARS);
    expect(b.line(1)?.cut).toBe(20_000_000 - LOG_LINE_MAX_CHARS);
  });

  it("rewrites a line a million carriage returns long without growing", () => {
    const b = new LogBuffer(big);
    b.appendChunk(`${"progress\r".repeat(200_000)}done\n`);
    expect(b.line(1)?.text).toBe("done");
  });

  it("holds lines made of nothing but newlines and returns", () => {
    const b = new LogBuffer(big);
    b.appendChunk("\n".repeat(50_000));
    b.appendChunk("\r\n".repeat(50_000));
    expect(b.total).toBe(100_000);
    expect(texts(b).every((t) => t === "")).toBe(true);
  });

  it("takes 100,000 lines the view built, each with a hostile level, stream and time", () => {
    const b = new LogBuffer(big);
    const lines = Array.from({ length: 100_000 }, (_, i) => ({ text: `line ${i}\nsecond`, ts: Number.NaN }));
    expect(took(() => { b.appendLines(lines); })).toBeLessThan(10_000);
    expect(b.total).toBe(200_000);
  });

  it("detects a level from a line's start without being slowed by a line of ten thousand words", () => {
    const b = new LogBuffer(big);
    b.detectLevel = true;
    b.appendChunk(`${"ERROR ".repeat(10_000)}\n${"   ".repeat(100_000)}warn\n`);
    expect(b.line(1)?.level).toBe("error");
    expect(b.line(2)?.level).toBeUndefined();
  });

  it("holds a cap of zero, negative, NaN or infinite without losing the newest line or growing without bound", () => {
    for (const lines of [0, -5, Number.NaN, Number.NEGATIVE_INFINITY]) {
      const b = new LogBuffer({ lines, bytes: 64 * 1024 * 1024 });
      b.appendChunk("a\nb\nc\nd\n");
      expect([b.held, b.line(b.total)?.text], String(lines)).toEqual([1, "d"]);
    }
    for (const bytes of [0, -1, Number.NaN, Number.NEGATIVE_INFINITY]) {
      const b = new LogBuffer({ lines: 1000, bytes });
      b.appendChunk("a\nb\nc\nd\n");
      expect([b.held, b.line(b.total)?.text], String(bytes)).toEqual([1, "d"]);
    }
    const open = new LogBuffer({ lines: Number.POSITIVE_INFINITY, bytes: Number.POSITIVE_INFINITY });
    open.appendChunk("a\nb\n");
    expect(open.held).toBe(2);
    open.setCaps({ lines: Number.NaN, bytes: Number.NaN });
    expect(open.held).toBe(1);
  });

  it("shrinks to a ceiling that is zero, negative, NaN or infinite", () => {
    const make = () => {
      const b = new LogBuffer(big);
      b.appendChunk("a\nb\nc\n");
      return b;
    };
    for (const ceiling of [0, -1, Number.NaN]) {
      const b = make();
      b.shrinkTo(ceiling);
      expect(b.held, String(ceiling)).toBe(0);
    }
    const kept = make();
    kept.shrinkTo(Number.POSITIVE_INFINITY);
    expect(kept.held).toBe(3);
  });

  it("clears in the middle of a flood and numbers from 1 again", () => {
    const b = new LogBuffer(big);
    b.appendChunk("a\nb\nopen");
    b.clear();
    b.appendChunk(" rest\nnext\n");
    expect(texts(b)).toEqual([" rest", "next"]);
    expect([b.first, b.total, b.dropped]).toEqual([1, 2, 0]);
  });

  it("lets a listener that subscribes or unsubscribes while it is told change nothing for this change", () => {
    const b = new LogBuffer(big);
    const order: string[] = [];
    let stopB = () => {};
    const stopA = b.listen(() => {
      order.push("a");
      stopA();
      b.listen(() => { order.push("late"); });
    });
    stopB = b.listen(() => { order.push("b"); stopB(); });
    b.appendChunk("x\n");
    expect(order).toEqual(["a", "b"]);
  });
});

describe("what a view's append may carry", () => {
  it("refuses what is not an object, and an object over the size", () => {
    for (const bad of [null, undefined, 1, "text", [], [{ text: "x" }], true]) {
      expect(appendOpOf(bad), JSON.stringify(bad)).toMatchObject({ code: "bad-args" });
    }
    expect(appendOpOf({ text: "x".repeat(2000) }, 1000)).toMatchObject({ code: "too-large" });
    expect(appendOpOf({ lines: [] }, 1)).toMatchObject({ code: "too-large" });
  });

  it("counts an object that has no JSON text as over any size, not as zero", () => {
    const loop: Record<string, unknown> = {};
    loop.self = loop;
    expect(jsonBytes(loop)).toBe(Number.POSITIVE_INFINITY);
    expect(appendOpOf(loop)).toMatchObject({ code: "too-large" });
    expect(jsonBytes({ n: 10n })).toBe(Number.POSITIVE_INFINITY);
  });

  it("takes only known levels and streams, whatever the names of Object's own properties", () => {
    const op = appendOpOf({ text: "x", level: "__proto__", stream: "constructor", ts: Number.NaN });
    expect(op).toEqual({ kind: "chunk", text: "x" });
    for (const word of ["toString", "hasOwnProperty", "__proto__", "valueOf"]) {
      expect(appendOpOf({ text: "x", level: word, stream: word })).toEqual({ kind: "chunk", text: "x" });
    }
    expect(appendOpOf({ text: "x", ts: Number.POSITIVE_INFINITY })).toEqual({ kind: "chunk", text: "x" });
    expect(appendOpOf({ text: "x", ts: -5 })).toEqual({ kind: "chunk", text: "x", ts: -5 });
  });

  it("leaves out the lines that are not objects with a text, and keeps the rest in order", () => {
    const op = appendOpOf({ lines: [null, 1, "s", [], { text: 5 }, { text: "ok", level: "warn" }, { nope: 1 }, { text: "two", stream: "stderr", ts: Number.NaN }] });
    expect(op).toEqual({ kind: "lines", lines: [{ text: "ok", level: "warn" }, { text: "two", stream: "stderr" }] });
  });

  it("does not let a `__proto__` key in the arguments change what a line is", () => {
    const parsed: unknown = JSON.parse('{"lines":[{"text":"x","__proto__":{"level":"error"}}]}');
    const op = appendOpOf(parsed);
    expect(op).toEqual({ kind: "lines", lines: [{ text: "x" }] });
    expect(({} as Record<string, unknown>).level).toBeUndefined();
  });

  it("reads close, whatever stream it names", () => {
    expect(appendOpOf({ close: true, stream: "stderr" })).toEqual({ kind: "close", stream: "stderr" });
    expect(appendOpOf({ close: true, stream: "__proto__" })).toEqual({ kind: "close" });
    expect(appendOpOf({ close: "yes", text: "x" })).toEqual({ kind: "chunk", text: "x" });
  });

  it("makes a divider's label one line of at most 500 characters", () => {
    expect(dividerOf({ label: `a\r\n\n\r${"b".repeat(10_000)}` })?.label).toHaveLength(500);
    expect(dividerOf({ label: "x\ny" })?.label).toBe("x y");
    expect(dividerOf({ label: 1 })).toBeNull();
    expect(dividerOf({ label: "x", tone: "__proto__" })?.tone).toBe("neutral");
  });

  it("reads a line cap that is NaN, negative or infinite as the setting's, or the floor", () => {
    expect(maxLinesOf(Number.NaN)).toBeNull();
    expect(maxLinesOf(-1)).toBeNull();
    expect(maxLinesOf(0)).toBeNull();
    expect(maxLinesOf(Number.POSITIVE_INFINITY)).toBeNull();
    expect(maxLinesOf("500")).toBeNull();
    expect(maxLinesOf(500)).toBe(500);
    expect(linesCap(Number.NaN, 5000)).toBe(5000);
    expect(linesCap(null, 5000)).toBe(5000);
    expect(linesCap(-10, 5000)).toBe(100);
    expect(linesCap(Number.NEGATIVE_INFINITY, 5000)).toBe(100);
    expect(linesCap(Number.POSITIVE_INFINITY, 5000)).toBe(5000);
    expect(linesCap(10 ** 15, 5000)).toBe(5000);
    expect(linesCap(150.9, 5000)).toBe(150);
  });
});

describe("find and filter over hostile lines and queries", () => {
  const line = (n: number, text: string) => ({ text, stream: "stdout" as const, entry: PLAIN, cut: 0, level: n % 2 === 0 ? ("error" as const) : undefined });

  it("compiles no query for an empty text, and calls a regular expression that does not compile invalid", () => {
    expect(compile("", NO_OPTIONS)).toBeNull();
    for (const bad of ["(", "[", "*", "a{2,1}", "\\", "(?<n", "(?<=a"]) {
      expect(compile(bad, { ...NO_OPTIONS, regexp: true }), bad).toBe("invalid");
    }
    expect(isQuery(compile("(", NO_OPTIONS))).toBe(true);
  });

  it("finds a query of a million characters in a line that cannot hold it", () => {
    const b = new LogBuffer(big);
    b.appendChunk("short line\n");
    const finder = new LogFinder(() => true);
    finder.set("z".repeat(1_000_000), NO_OPTIONS);
    expect(finder.update(b)).toBe(true);
    expect(finder.update(b)).toBe(false);
    expect(finder.total).toBe(0);
    expect(finder.go(true, 1)).toBeNull();
  });

  it("stops at ten thousand matches of a flood and says there are more", () => {
    const b = new LogBuffer({ lines: 100_000, bytes: 64 * 1024 * 1024 });
    b.appendChunk("hit hit hit\n".repeat(20_000));
    const finder = new LogFinder(() => true);
    finder.set("hit", NO_OPTIONS);
    finder.update(b);
    expect(finder.total).toBeGreaterThan(9990);
    expect(finder.total).toBeLessThanOrEqual(10_000);
    expect(finder.overflow).toBe(true);
  });

  it("goes round the matches, forward and back, with a current match that was dropped", () => {
    const b = new LogBuffer({ lines: 3, bytes: 64 * 1024 * 1024 });
    b.appendChunk("a hit\nb hit\nc hit\n");
    const finder = new LogFinder(() => true);
    finder.set("hit", NO_OPTIONS);
    finder.update(b);
    expect(finder.go(true, 1)?.line).toBe(1);
    b.appendChunk("d hit\ne hit\n");
    finder.update(b);
    expect(finder.current).toBeNull();
    expect(finder.go(false, 1)?.line).toBe(5);
    expect(finder.go(true, 1)?.line).toBe(3);
  });

  it("keeps a filter's index right as a flood drops lines from the front", () => {
    const b = new LogBuffer({ lines: 5000, bytes: 64 * 1024 * 1024 });
    const filter = new LogFilter(() => true);
    filter.set({ text: "needle", options: NO_OPTIONS, levels: [] });
    for (let i = 0; i < 100; i += 1) {
      b.appendChunk(Array.from({ length: 1000 }, (_, k) => (k % 10 === 0 ? "needle here" : "hay")).join("\n").concat("\n"));
      filter.update(b);
    }
    expect(filter.count).toBe(500);
    expect(filter.lineAt(0)).toBeGreaterThanOrEqual(b.first);
    expect(filter.has(b.total - 9)).toBe(true);
    expect(filter.has(b.first - 1)).toBe(false);
  });

  it("filters by levels named like Object's properties without throwing", () => {
    const filter = new LogFilter(() => true);
    filter.set({ text: "", options: NO_OPTIONS, levels: ["__proto__", "constructor", "toString"] as never });
    expect(filter.passes("error", "x")).toBe(false);
    expect(filter.passes(undefined, "x")).toBe(false);
    const level = line(2, "x").level;
    expect(filter.passes(level, "x")).toBe(false);
  });

  it("tests a single line against an invalid filter by its levels alone", () => {
    const filter = new LogFilter(() => true);
    filter.set({ text: "(", options: { ...NO_OPTIONS, regexp: true }, levels: ["error"] });
    expect(filter.invalid).toBe(true);
    expect(filter.passes("error", "anything")).toBe(true);
    expect(filter.passes("info", "anything")).toBe(false);
  });
});
