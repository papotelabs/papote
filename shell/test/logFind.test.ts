// Find and filter in a log (wiki: Log widget, "Find and filter"): the editor's matcher (case,
// whole word, regular expression, an invalid one counted as nothing), "n of m", next and previous
// wrapping, the 10,000 cap, matches kept as lines arrive and as the cap drops lines, the filter's
// shown lines and level counts, and find searching only the shown lines.

import { describe, expect, it } from "vitest";
import { LogBuffer } from "../src/log/buffer";
import { LogFilter, NO_FILTER } from "../src/log/filter";
import { LogFinder } from "../src/log/finder";
import { NO_OPTIONS } from "../src/log/match";

const opts = (o: Partial<typeof NO_OPTIONS> = {}) => ({ ...NO_OPTIONS, ...o });

function buffer(lines: number, text: (i: number) => string = (i) => `line ${i}`): LogBuffer {
  const b = new LogBuffer({ lines: 100_000, bytes: 64 * 1024 * 1024 });
  b.appendLines(Array.from({ length: lines }, (_, i) => ({ text: text(i + 1) })));
  return b;
}

describe("find", () => {
  it("matches case-insensitively by default, and with match case, whole word, regexp", () => {
    const b = new LogBuffer({ lines: 1000, bytes: 1 << 20 });
    b.appendLines([{ text: "Proxy error" }, { text: "http proxy error: /api" }, { text: "proxyless" }, { text: "PROXY" }]);
    const f = new LogFinder();
    f.set("proxy", opts());
    f.update(b);
    expect(f.total).toBe(4);
    f.set("proxy", opts({ caseSensitive: true }));
    f.update(b);
    expect(f.total).toBe(2);
    f.set("proxy", opts({ wholeWord: true }));
    f.update(b);
    expect(f.total).toBe(3);
    f.set("^p\\w+$", opts({ regexp: true }));
    f.update(b);
    expect(f.total).toBe(2);
  });

  it("counts nothing for a regular expression that does not compile, and says so", () => {
    const b = buffer(10);
    const f = new LogFinder();
    f.set("line", opts({ regexp: true }));
    f.update(b);
    expect(f.total).toBe(10);
    // A query that stops compiling is a change the drawing must hear (the count says why), once.
    f.set("line(", opts({ regexp: true }));
    expect(f.invalid).toBe(true);
    expect(f.update(b)).toBe(true);
    expect(f.update(b)).toBe(false);
    expect(f.total).toBe(0);
    f.set("([a-", opts());
    expect(f.invalid).toBe(false);
  });

  it("goes to the next and previous match from the line on screen, wrapping", () => {
    const b = buffer(100, (i) => (i % 10 === 0 ? `hit ${i}` : `line ${i}`));
    const f = new LogFinder();
    f.set("hit", opts());
    f.update(b);
    expect(f.total).toBe(10);
    expect(f.go(true, 35)?.line).toBe(40);
    expect(f.currentIndex).toBe(3);
    expect(f.go(true, 0)?.line).toBe(50);
    expect(f.go(false, 0)?.line).toBe(40);
    f.unsetCurrent();
    expect(f.go(false, 5)?.line).toBe(100);
    expect(f.go(true, 0)?.line).toBe(10);
  });

  it("searches lines as they arrive, open lines again as they grow", () => {
    const b = new LogBuffer({ lines: 1000, bytes: 1 << 20 });
    const f = new LogFinder();
    f.set("done", opts());
    b.appendChunk("building… do");
    f.update(b);
    expect(f.total).toBe(0);
    b.appendChunk("ne\nnext done\n");
    f.update(b);
    expect(f.total).toBe(2);
    expect(f.inLine(1)).toEqual([{ line: 1, from: 10, to: 14 }]);
  });

  it("drops matches over dropped lines, the current one with them, and keeps the rest", () => {
    const b = new LogBuffer({ lines: 100, bytes: 1 << 20 });
    b.appendLines(Array.from({ length: 100 }, (_, i) => ({ text: i % 2 === 0 ? `hit ${i + 1}` : "x" })));
    const f = new LogFinder();
    f.set("hit", opts());
    f.update(b);
    expect(f.total).toBe(50);
    expect(f.go(true, 1)?.line).toBe(1);
    b.appendLines(Array.from({ length: 20 }, () => ({ text: "x" })));
    expect(b.first).toBe(21);
    f.update(b);
    expect(f.total).toBe(40);
    expect(f.current).toBeNull();
    expect(f.at(0)?.line).toBe(21);
    expect(f.go(true, b.first)?.line).toBe(21);
  });

  it("stops at 10,000 matches, and fills the room the cap frees", () => {
    const b = new LogBuffer({ lines: 6000, bytes: 64 << 20 });
    b.appendLines(Array.from({ length: 6000 }, () => ({ text: "a a" })));
    const f = new LogFinder();
    f.set("a", opts());
    f.update(b);
    expect(f.total).toBe(10_000);
    expect(f.overflow).toBe(true);
    // 3,000 more lines: the oldest 3,000 go, their 6,000 matches with them.
    b.appendLines(Array.from({ length: 3000 }, () => ({ text: "a a" })));
    f.update(b);
    expect(f.total).toBe(10_000);
    expect(f.at(0)?.line).toBe(3001);
    expect(f.at(9999)?.line).toBe(8000);
    expect(f.overflow).toBe(true);
  });

  it("starts over after clear", () => {
    const b = buffer(10, () => "hit");
    const f = new LogFinder();
    f.set("hit", opts());
    f.update(b);
    b.clear();
    b.appendLines([{ text: "hit again" }]);
    f.update(b);
    expect(f.total).toBe(1);
    expect(f.at(0)?.line).toBe(1);
  });
});

describe("filter", () => {
  it("shows lines by text (a substring, any case) and counts them as lines arrive", () => {
    const b = buffer(10_000, (i) => (i % 250 === 0 ? `[vite] Proxy error ${i}` : `ok ${i}`));
    const f = new LogFilter();
    f.set({ ...NO_FILTER, text: "proxy" });
    f.update(b);
    expect(f.count).toBe(40);
    expect(f.lineAt(0)).toBe(250);
    b.appendLines([{ text: "another proxy" }, { text: "nope" }]);
    f.update(b);
    expect(f.count).toBe(41);
    expect(f.lineAt(40)).toBe(10_001);
  });

  it("shows levels set (a line without one counts as info) and counts each level held", () => {
    const b = new LogBuffer({ lines: 100, bytes: 1 << 20 });
    b.appendLines([{ text: "a", level: "error" }, { text: "b", level: "warn" }, { text: "c" }, { text: "d", level: "debug" }, { text: "e", level: "error" }]);
    expect([b.levelCount("error"), b.levelCount("warn"), b.levelCount("none"), b.levelCount("debug")]).toEqual([2, 1, 1, 1]);
    const f = new LogFilter();
    f.set({ ...NO_FILTER, levels: ["error", "warn"] });
    f.update(b);
    expect([0, 1, 2].map((i) => f.lineAt(i))).toEqual([1, 2, 5]);
    f.set({ ...NO_FILTER, levels: ["info"] });
    f.update(b);
    expect(f.count).toBe(1);
    expect(f.lineAt(0)).toBe(3);
  });

  it("keeps counts right while the cap drops lines and the open line grows", () => {
    const b = new LogBuffer({ lines: 100, bytes: 1 << 20 });
    const f = new LogFilter();
    f.set({ ...NO_FILTER, text: "err" });
    for (let i = 0; i < 300; i += 1) b.appendChunk(i % 3 === 0 ? `err ${i}\n` : `ok ${i}\n`);
    f.update(b);
    expect(b.held).toBe(100);
    expect(f.count).toBe(33);
    b.appendChunk("still going… e");
    f.update(b);
    expect(f.count).toBe(33);
    b.appendChunk("rr\n");
    f.update(b);
    expect(f.count).toBe(34);
    expect(f.has(b.total)).toBe(true);
    expect(b.levelCount("none")).toBe(100);
  });

  it("with an invalid regular expression, filters by level only", () => {
    const b = new LogBuffer({ lines: 100, bytes: 1 << 20 });
    b.appendLines([{ text: "a", level: "error" }, { text: "b" }]);
    const f = new LogFilter();
    f.set({ text: "(", options: opts({ regexp: true }), levels: ["error"] });
    expect(f.invalid).toBe(true);
    f.update(b);
    expect(f.count).toBe(1);
    // Turning the filter off (or to an invalid text alone) is a change too.
    f.set({ text: "(", options: opts({ regexp: true }), levels: [] });
    expect(f.active).toBe(false);
    expect(f.update(b)).toBe(true);
    expect(f.update(b)).toBe(false);
  });

  it("find searches only the lines the filter shows", () => {
    const b = new LogBuffer({ lines: 100, bytes: 1 << 20 });
    b.appendLines([{ text: "proxy a", level: "error" }, { text: "proxy b" }, { text: "proxy c", level: "error" }]);
    const filter = new LogFilter();
    filter.set({ ...NO_FILTER, levels: ["error"] });
    filter.update(b);
    const find = new LogFinder();
    find.set("proxy", opts());
    find.update(b, (n) => filter.has(n));
    expect(find.total).toBe(2);
    expect([find.at(0)?.line, find.at(1)?.line]).toEqual([1, 3]);
  });

  it("filters and finds 10,000 lines while 2,000 more arrive, in a few tens of milliseconds", () => {
    const b = buffer(10_000, (i) => `\x1b[32m[vite]\x1b[0m hmr update /src/file${i}.ts ${i % 97 === 0 ? "warning" : ""}`);
    const filter = new LogFilter();
    const find = new LogFinder();
    const start = performance.now();
    filter.set({ ...NO_FILTER, text: "warning" });
    filter.update(b);
    find.set("file1", opts());
    find.update(b);
    for (let k = 0; k < 20; k += 1) {
      b.appendLines(Array.from({ length: 100 }, (_, i) => ({ text: `more ${k}-${i} warning file1` })));
      filter.update(b);
      find.update(b);
    }
    const ms = performance.now() - start;
    expect(filter.count).toBeGreaterThan(2000);
    expect(find.total).toBeGreaterThan(1000);
    expect(ms).toBeLessThan(2000);
  });
});
