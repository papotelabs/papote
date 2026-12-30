// The Git family of the UI lib: the commits and blame a view sends, the graph's lanes, the conflicts
// of a file and the text a set of choices makes, and the whitespace option of `ui-diff`.

import { Chunk } from "@codemirror/merge";
import { Text } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import { normalizeLine, whitespaceChanges, whitespaceOverride, WORDS_BUDGET_MS } from "../src/editor/diffWhitespace";
import { contextOf } from "../src/ui/lib/git/Conflict";
import {
  blameLines,
  blameRowsOf,
  commitsOf,
  conflictCount,
  graphLayout,
  graphWidth,
  joinConflicts,
  parseConflicts,
  shortHash,
} from "../src/ui/lib/git/gitModel";

const hashes = (n: number) => Array.from({ length: n }, (_, i) => `${i}`.padStart(40, "0"));

describe("commitsOf", () => {
  it("keeps the well-formed rows, once each, and cleans their fields", () => {
    const [a, b] = hashes(2);
    const rows = commitsOf([
      { hash: a, parents: [b, 7], subject: "One", author: "Ann", at: 5, refs: [{ name: "main", kind: "head" }, { name: "x", kind: "nope" }, { name: "" }], tone: "primary" },
      { hash: a, subject: "Again" },
      { subject: "No hash" },
      "text",
      { hash: b, subject: 3, tone: "loud" },
    ]);
    expect(rows.map((r) => r.hash)).toEqual([a, b]);
    expect(rows[0]).toMatchObject({ parents: [b], subject: "One", author: "Ann", at: 5, tone: "primary" });
    expect(rows[0]?.refs).toEqual([{ name: "main", kind: "head" }, { name: "x", kind: "branch" }]);
    expect(rows[1]).toMatchObject({ subject: "", tone: undefined });
  });

  it("reads anything that is no array as none", () => {
    expect(commitsOf(undefined)).toEqual([]);
    expect(commitsOf({})).toEqual([]);
    expect(shortHash("abcdef0123456")).toBe("abcdef0");
  });
});

describe("graphLayout", () => {
  const row = (hash: string, ...parents: string[]) => ({ hash, parents, subject: hash });

  it("keeps a straight history in one lane", () => {
    const layout = graphLayout([row("c", "b"), row("b", "a"), row("a")]);
    expect(layout.map((r) => r.lane)).toEqual([0, 0, 0]);
    expect(layout[0]).toMatchObject({ through: [], incoming: [], outgoing: [0] });
    expect(layout[1]).toMatchObject({ incoming: [0], outgoing: [0] });
    expect(layout[2]).toMatchObject({ incoming: [0], outgoing: [] });
    expect(graphWidth(layout)).toBe(1);
  });

  it("opens a lane for a merge's second parent and closes it where it joins", () => {
    // m merges b (first parent) and c; both come from a.
    const layout = graphLayout([row("m", "b", "c"), row("b", "a"), row("c", "a"), row("a")]);
    expect(layout[0]).toMatchObject({ lane: 0, outgoing: [0, 1] });
    expect(layout[1]).toMatchObject({ lane: 0, through: [1], outgoing: [0] });
    // c stands in lane 1; a is already waited for in lane 0, so c's line goes there.
    expect(layout[2]).toMatchObject({ lane: 1, through: [0], incoming: [1], outgoing: [0] });
    expect(layout[3]).toMatchObject({ lane: 0, incoming: [0] });
    expect(graphWidth(layout)).toBe(2);
  });

  it("starts a new lane for a second tip and ends a line at a parent outside the list", () => {
    const layout = graphLayout([row("x", "p"), row("y", "p")]);
    expect(layout[0]?.lane).toBe(0);
    expect(layout[1]).toMatchObject({ lane: 1, through: [0], outgoing: [0] });
    expect(graphLayout([row("only", "elsewhere")])[0]?.outgoing).toEqual([0]);
  });

  it("handles a thousand commits", () => {
    const list = hashes(1000).map((h, i, all) => row(h, ...(all[i + 1] ? [all[i + 1] as string] : [])));
    expect(graphLayout(list)).toHaveLength(1000);
  });
});

describe("blame", () => {
  it("reads rows in order and drops overlaps and nonsense", () => {
    const rows = blameRowsOf([
      { from: 4, to: 5, hash: "b" },
      { from: 1, to: 3, hash: "a", author: "Ann", at: 9, tone: "primary" },
      { from: 3, to: 4, hash: "c" },
      { from: 0, to: 2, hash: "z" },
      { from: 2.5, to: 3, hash: "z" },
      "no",
    ]);
    expect(rows.map((r) => [r.from, r.to, r.hash])).toEqual([[1, 3, "a"], [4, 5, "b"]]);
    expect(rows[0]).toMatchObject({ author: "Ann", at: 9, tone: "primary" });
  });

  it("gives each line its run, and marks the first of each", () => {
    const rows = blameRowsOf([{ from: 1, to: 2, hash: "a" }, { from: 4, to: 4, hash: "b" }]);
    const { lines, cut } = blameLines("one\r\ntwo\nthree\nfour\n", rows);
    expect(cut).toBe(0);
    expect(lines.map((l) => [l.text, l.row?.hash ?? null, l.first])).toEqual([
      ["one", "a", true],
      ["two", "a", false],
      ["three", null, false],
      ["four", "b", true],
    ]);
  });

  it("says how many lines it cut", () => {
    const text = Array.from({ length: 20005 }, (_, i) => `l${i}`).join("\n");
    const { lines, cut } = blameLines(text, []);
    expect(lines).toHaveLength(20000);
    expect(cut).toBe(5);
    expect(blameLines("", []).lines).toEqual([]);
  });
});

describe("conflicts", () => {
  const file = ["top", "<<<<<<< HEAD", "mine 1", "mine 2", "=======", "theirs", ">>>>>>> feature", "middle", "<<<<<<< HEAD", "x", "||||||| base", "o", "=======", "y", ">>>>>>> feature", "end", ""].join("\n");

  it("finds the conflicts with their sides and names", () => {
    const parts = parseConflicts(file);
    expect(conflictCount(parts)).toBe(2);
    const [, first, , second] = parts;
    expect(first).toMatchObject({ kind: "conflict", ours: ["mine 1", "mine 2"], theirs: ["theirs"], base: null, oursName: "HEAD", theirsName: "feature" });
    expect(second).toMatchObject({ kind: "conflict", ours: ["x"], base: ["o"], theirs: ["y"], baseName: "base" });
  });

  it("gives the text back as it was when nothing is chosen, CRLF included", () => {
    expect(joinConflicts(parseConflicts(file), new Map())).toBe(file);
    const crlf = file.replace(/\n/g, "\r\n");
    expect(joinConflicts(parseConflicts(crlf), new Map())).toBe(crlf);
  });

  it("puts a choice in place of its conflict, the others untouched", () => {
    const parts = parseConflicts(file);
    expect(joinConflicts(parts, new Map([[0, "ours"]]))).toBe(["top", "mine 1", "mine 2", "middle", "<<<<<<< HEAD", "x", "||||||| base", "o", "=======", "y", ">>>>>>> feature", "end", ""].join("\n"));
    expect(joinConflicts(parts, new Map([[0, "theirs"], [1, "both"]]))).toBe(["top", "theirs", "middle", "x", "y", "end", ""].join("\n"));
  });

  it("leaves a marker without its partners as text", () => {
    const lone = "a\n<<<<<<< x\nb\n=======\nc\n";
    expect(conflictCount(parseConflicts(lone))).toBe(0);
    expect(joinConflicts(parseConflicts(lone), new Map())).toBe(lone);
    const nested = "<<<<<<< a\n<<<<<<< b\n1\n=======\n2\n>>>>>>> b\n";
    expect(conflictCount(parseConflicts(nested))).toBe(1);
    expect(joinConflicts(parseConflicts(nested), new Map([[0, "ours"]]))).toBe("<<<<<<< a\n1\n");
  });

  it("shows only a few lines of the text between conflicts", () => {
    const lines = Array.from({ length: 12 }, (_, i) => `l${i}`);
    expect(contextOf(lines, false, false)).toBe("l0\nl1\nl2\n…\nl9\nl10\nl11");
    expect(contextOf(lines, true, false)).toBe("…\nl9\nl10\nl11");
    expect(contextOf(["a", "b"], false, false)).toBe("a\nb");
  });
});

describe("ui-diff's whitespace option", () => {
  const chunksOf = (a: string, b: string, mode: Parameters<typeof whitespaceChanges>[2]) => {
    const changes = whitespaceChanges(a, b, mode);
    return Chunk.build(Text.of(a.split("\n")), Text.of(b.split("\n")), { override: () => changes }).map((c) => [c.fromA, c.toA, c.fromB, c.toB]);
  };

  it("reads a line as each option does", () => {
    expect(normalizeLine("a \t b  \r", "ignore-change")).toBe("a b");
    expect(normalizeLine("  a b", "ignore-change")).toBe(" a b");
    expect(normalizeLine(" a  b\t", "ignore-all")).toBe("ab");
    expect(normalizeLine("a \r", "ignore-cr-at-eol")).toBe("a ");
    expect(normalizeLine("a\r", "all")).toBe("a\r");
  });

  it("has no override when whitespace counts", () => {
    expect(whitespaceOverride(undefined)).toBeUndefined();
    expect(whitespaceOverride("all")).toBeUndefined();
    expect(whitespaceOverride("ignore-all")).toBeTypeOf("function");
  });

  it("finds no change in lines that differ in whitespace only", () => {
    expect(whitespaceChanges("a\nb  c\nd\n", "a\nb c\nd\n", "ignore-change")).toEqual([]);
    expect(whitespaceChanges("a\r\nb\r\n", "a\nb\n", "ignore-cr-at-eol")).toEqual([]);
    expect(whitespaceChanges("a b\n", "ab\n", "ignore-change")).not.toEqual([]);
    expect(whitespaceChanges("a b\n", "ab\n", "ignore-all")).toEqual([]);
  });

  it("gives the changes that remain in the real texts' positions, narrowed to what differs inside the lines", () => {
    const changes = whitespaceChanges("a\nb  c\nd\ne\n", "a\nb c\nD\ne\n", "ignore-change");
    expect(changes.map((c) => [c.fromA, c.toA, c.fromB, c.toB])).toEqual([[7, 8, 6, 7]]);
    // The hunk is still the whole line, as when whitespace counts.
    expect(chunksOf("a\nb  c\nd\ne\n", "a\nb c\nD\ne\n", "ignore-change")).toEqual([[7, 9, 6, 8]]);
  });

  it("marks the changed words of a changed line, not the whole line", () => {
    const a = "keep\nconst total = price * count;\nkeep\n";
    const b = "keep\nconst total = price * quantity;\nkeep\n";
    const changes = whitespaceChanges(a, b, "ignore-all");
    expect(changes.length).toBeGreaterThan(0);
    for (const c of changes) {
      expect(c.fromA).toBeGreaterThanOrEqual(a.indexOf("count"));
      expect(c.toA).toBeLessThanOrEqual(a.indexOf(";"));
      expect(c.fromB).toBeGreaterThanOrEqual(b.indexOf("quantity"));
      expect(c.toB).toBeLessThanOrEqual(b.indexOf(";"));
    }
    expect(chunksOf(a, b, "ignore-all")).toHaveLength(1);
  });

  it("leaves the runs as whole lines once marking the words has taken its time", () => {
    const a = "one\nx\ntwo\ny\n";
    const b = "ONE\nx\nTWO\ny\n";
    // A clock that jumps past the budget after the first run.
    let reads = 0;
    const clock = () => (reads++ < 2 ? 0 : WORDS_BUDGET_MS + 1);
    expect(whitespaceChanges(a, b, "ignore-all", clock).map((c) => [c.fromA, c.toA, c.fromB, c.toB])).toEqual([[0, 3, 0, 3], [6, 10, 6, 10]]);
  });

  it("finds an inserted and a removed line", () => {
    expect(whitespaceChanges("a\nc\n", "a\nb\nc\n", "ignore-all").map((c) => [c.fromA, c.toA, c.fromB, c.toB])).toEqual([[2, 2, 2, 4]]);
    expect(whitespaceChanges("a\nb", "a", "ignore-all").map((c) => [c.fromA, c.toA, c.fromB, c.toB])).toEqual([[2, 3, 1, 1]]);
  });
});
