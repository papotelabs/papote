// A row label's `marks` made safe (ui/lib/marks.ts): kept ranges in order, anything hostile skipped
// one range at a time, surrogate pairs never split, and the number drawn bounded.

import { describe, expect, it } from "vitest";
import { MAX_ROW_MARKS } from "@papote/plugin";
import { marksOf, partsOf } from "../src/ui/lib/marks";

const joined = (text: string, marks: unknown) => partsOf(text, marksOf(marks, text) ?? []).map((p) => (p.marked ? `[${p.text}]` : p.text)).join("");

describe("a row's marks", () => {
  it("keeps one range and cuts the label around it", () => {
    expect(marksOf([[4, 9]], "let search = 1")).toEqual([[4, 9]]);
    expect(partsOf("let search = 1", [[4, 10]])).toEqual([
      { text: "let ", marked: false },
      { text: "search", marked: true },
      { text: " = 1", marked: false },
    ]);
  });

  it("keeps several, touching ones and ones at both ends", () => {
    expect(joined("abcdef", [[0, 1], [1, 2], [3, 4], [5, 6]])).toBe("[a][b]c[d]e[f]");
    expect(joined("abc", [[0, 3]])).toBe("[abc]");
  });

  it("answers none for no range, an empty label or what is not a list", () => {
    for (const value of [undefined, null, [], "0,1", 3, { 0: [0, 1] }]) expect(marksOf(value, "abc")).toBeUndefined();
    expect(marksOf([[0, 1]], "")).toBeUndefined();
    expect(partsOf("abc", [])).toEqual([{ text: "abc", marked: false }]);
  });

  it("skips each malformed, empty, out-of-range or overlapping range and keeps the others", () => {
    const hostile: unknown[] = [
      [1, 1], [2, 1], [-1, 1], [0, 99], [0.5, 2], [NaN, 2], [0, Infinity], ["0", "2"], [0], [0, 1, 2], null, {}, "x",
      [0, 2],
      [1, 3], // overlaps [0, 2]
      [4, 5],
      [3, 4], // before the last kept: unsorted
      [5, 6],
    ];
    expect(marksOf(hostile, "abcdef")).toEqual([[0, 2], [4, 5], [5, 6]]);
    expect(joined("abcdef", hostile)).toBe("[ab]cd[e][f]");
  });

  it("never splits a surrogate pair: a range cutting one grows to hold it", () => {
    const text = "a😀b𝒳c"; // a, 😀 at 1-2, b at 3, 𝒳 at 4-5, c at 6
    expect(marksOf([[2, 3]], text)).toEqual([[1, 3]]);
    expect(marksOf([[3, 5]], text)).toEqual([[3, 6]]);
    expect(joined(text, [[2, 5]])).toBe("a[😀b𝒳]c");
    // Grown, the second overlaps the first and is skipped.
    expect(marksOf([[1, 2], [2, 3]], text)).toEqual([[1, 3]]);
    // A lone surrogate is no pair: left as sent.
    expect(marksOf([[1, 2]], "a\uD83Db")).toEqual([[1, 2]]);
  });

  it("draws at most MAX_ROW_MARKS, and looks at a bounded number of entries", () => {
    const text = "x".repeat(200);
    const many = Array.from({ length: 200 }, (_, i) => [i, i + 1]);
    expect(marksOf(many, text)).toHaveLength(MAX_ROW_MARKS);
    const junkFirst = [...Array.from({ length: 100_000 }, () => "junk"), [0, 1]];
    expect(marksOf(junkFirst, text)).toBeUndefined();
  });

  it("leaves out of the parts a range that does not fit the text, so a stale one draws nothing wrong", () => {
    expect(partsOf("abc", [[1, 2], [0, 1], [2, 9], [2, 2]])).toEqual([
      { text: "a", marked: false },
      { text: "b", marked: true },
      { text: "c", marked: false },
    ]);
  });
});
