// A line row's label and marks (views/searchLabel.ts): the backend's ranges shifted for the
// trimmed spaces and the "line: " prefix, the text cut before a first match out of view, and
// ranges an answer should not hold.

import { describe, expect, it } from "vitest";
import { MAX_ROW_MARKS } from "@papote/plugin";
import { LABEL_ROOM, MIN_TEXT_ROOM, cleanMarks, cutBefore, lineLabel, trimmed } from "../views/searchLabel.ts";
import { strings, type Strings } from "../views/strings.ts";

const s = strings("en");

/** The parts of `label` its marks cover. */
const marked = (r: { label: string; marks: [number, number][] }) => r.marks.map(([f, t]) => r.label.slice(f, t));

/** The row of `line` whose `text` holds `query` once, marked. */
const row = (line: number, text: string, query: string) => {
  const from = text.indexOf(query);
  return lineLabel(s, line, text, [[from, from + query.length]]);
};

describe("lineLabel", () => {
  it("shifts the ranges for the trimmed spaces and the line's number", () => {
    const r = lineLabel(s, 3, "  let main = main;  ", [[6, 10], [13, 17]]);
    expect(r.label).toBe("3: let main = main;");
    expect(r.marks).toEqual([[7, 11], [14, 18]]);
    expect(marked(r)).toEqual(["main", "main"]);
  });

  it("finds the text in the words wherever a language puts it, and the number as it is written", () => {
    const after: Strings = { ...s, t: (_key, vars) => `${String(vars?.text)} (${String(vars?.line)})` };
    expect(lineLabel(after, 9, "ab", [[0, 1]])).toEqual({ label: "ab (9)", marks: [[0, 1]] });
    const r = lineLabel(s, 12345, "x y", [[2, 3]]);
    expect(r.label).toBe("12,345: x y");
    expect(marked(r)).toEqual(["y"]);
    const none: Strings = { ...s, t: () => "a line" };
    expect(lineLabel(none, 1, "ab", [[0, 1]])).toEqual({ label: "a line", marks: [] });
  });

  it("has no marks when the answer had none", () => {
    expect(lineLabel(s, 1, "  x", undefined)).toEqual({ label: "1: x", marks: [] });
    expect(lineLabel(s, 1, "x", [])).toEqual({ label: "1: x", marks: [] });
  });

  it("cuts the text before a first match that would fall out of view, at a word's start", () => {
    const r = row(97, "    /// The manifest's `maximum` of `searchMaxMatches`.", "searchMaxMatches");
    expect(r.label).toBe("97: …of `searchMaxMatches`.");
    expect(marked(r)).toEqual(["searchMaxMatches"]);
  });

  it("counts the line's number in the room: 26 units after \"97: \", 22 after \"12,345: \"", () => {
    const text = "one two three four needle and more"; // "needle" ends at 25.
    expect(row(97, text, "needle").label).toBe(`97: ${text}`);
    const r = row(12345, text, "needle");
    expect(r.label).toBe("12,345: …three four needle and more");
    expect(marked(r)).toEqual(["needle"]);
  });

  it("keeps a 16-unit match at columns 14 to 30 wholly in view, after a 1-digit and a 3-digit number", () => {
    const text = 'assert_eq!(s["searchMaxMatches"], json!(64));';
    expect(text.indexOf("searchMaxMatches")).toBe(14);
    for (const line of [9, 232]) {
      const r = row(line, text, "searchMaxMatches");
      expect(r.label).toBe(`${line}: …(s["searchMaxMatches"], json!(64));`);
      expect(marked(r)).toEqual(["searchMaxMatches"]);
    }
  });

  it("brings the whole first match within the label's room on the rows seen cut", () => {
    const rows: [number, string, string][] = [
      [110, '<input value="searchMaxMatches" type="number">', "searchMaxMatches"],
      [130, 'assert_eq!(html.matches_count("<mark>searchMaxMatches</mark>"), 1);', "searchMaxMatches"],
      [131, 'let tx = format!("<span class="tx">("<mark>searchMaxMatches</mark>");', "searchMaxMatches"],
      [323, 'const KEYS = ["maxOpenMB", "searchMaxMatches", "other"];', "searchMaxMatches"],
      [12345, "x".repeat(60) + "searchMaxMatches", "searchMaxMatches"],
    ];
    for (const [line, text, query] of rows) {
      const r = row(line, text, query);
      expect(marked(r)).toEqual([query]);
      expect(r.marks[0]?.[1]).toBeLessThanOrEqual(LABEL_ROOM);
    }
  });

  it("cuts after a character that is no letter, digit or _ when no word starts before the match", () => {
    const r = row(159, "pub struct Waiting(TaskMask(Mutex<QueueMarks>);", "Marks");
    expect(r.label).toBe("159: …Mutex<QueueMarks>);");
    expect(marked(r)).toEqual(["Marks"]);
  });

  it("never gives the text less than MIN_TEXT_ROOM units, however long the words around it", () => {
    const long: Strings = { ...s, t: (_key, vars) => `Line ${String(vars?.line)} of the file reads: ${String(vars?.text)}` };
    const text = "abc def ghi jkl mnop qrst";
    expect(lineLabel(long, 1, text, [[MIN_TEXT_ROOM - 4, MIN_TEXT_ROOM]]).label).toBe(`Line 1 of the file reads: ${text}`);
    const r = lineLabel(long, 1, text, [[16, 20]]);
    expect(r.label).toBe("Line 1 of the file reads: …jkl mnop qrst");
    expect(marked(r)).toEqual(["mnop"]);
  });
});

describe("cutBefore", () => {
  it("leaves a text whose first match shows, or whose cut would drop no more than it adds", () => {
    const text = "x".repeat(40);
    expect(cutBefore(text, [[26, 30]], 30)).toEqual({ text, marks: [[26, 30]] });
    // A match longer than the room from column 1: the cut would drop one unit for one "…".
    const long = `a${"M".repeat(30)}`;
    expect(cutBefore(long, [[1, 31]], 20)).toEqual({ text: long, marks: [[1, 31]] });
    expect(cutBefore("", [], 20)).toEqual({ text: "", marks: [] });
  });

  it("starts a match longer than the room right after the \"…\"", () => {
    const text = `${"a".repeat(10)}-${"M".repeat(30)}tail`;
    const r = cutBefore(text, [[11, 41]], 20);
    expect(r).toEqual({ text: `…${"M".repeat(30)}tail`, marks: [[1, 31]] });
  });

  it("keeps more than LEAD before the match when little text follows it, so the text fills the room", () => {
    const r = cutBefore("xxxxxxxxx yy zzzzzzzzzzzz(Marks);", [[26, 31]], 24);
    expect(r.text).toBe("…yy zzzzzzzzzzzz(Marks);");
    expect(r.text).toHaveLength(24);
    expect(r.text.slice(17, 22)).toBe("Marks");
    expect(r.marks).toEqual([[17, 22]]);
  });

  it("cuts at the lowest place in a text with no space nor mark, and shifts every mark", () => {
    const text = `${"x".repeat(50)}ab${"y".repeat(10)}ab`;
    const r = cutBefore(text, [[50, 52], [62, 64]], 30);
    expect(r.text).toBe(`…${"x".repeat(15)}ab${"y".repeat(10)}ab`);
    expect(r.text).toHaveLength(30);
    expect(r.marks).toEqual([[16, 18], [28, 30]]);
    expect(r.marks.map(([f, t]) => r.text.slice(f, t))).toEqual(["ab", "ab"]);
  });

  it("never cuts inside a surrogate pair", () => {
    // 😀 is two UTF-16 units: the lowest place falls on the second one.
    const emoji = cutBefore(`${"😀".repeat(20)}aneedle`, [[41, 47]], 29);
    expect(emoji.text).toBe(`…${"😀".repeat(10)}aneedle`);
    expect(emoji.marks).toEqual([[22, 28]]);
    expect(emoji.text.slice(22, 28)).toBe("needle");
    expect(emoji.text.codePointAt(1)).toBe(0x1f600);
    // A lone high unit is no letter, yet the place after it is inside the pair: cut after the pair.
    const one = cutBefore(`${"a".repeat(18)}😀${"b".repeat(20)}needle`, [[40, 46]], 28);
    expect(one.text).toBe(`…${"b".repeat(20)}needle`);
    expect(one.marks).toEqual([[21, 27]]);
  });

  it("keeps every mark on its match after accents and emoji before the cut", () => {
    const text = `  café 😀 ${"é".repeat(20)} x needle 😀é needle`;
    const at = [text.indexOf("needle"), text.lastIndexOf("needle")];
    const r = lineLabel(s, 47, text, at.map((f) => [f, f + 6]));
    expect(r.label).toBe("47: …x needle 😀é needle");
    expect(marked(r)).toEqual(["needle", "needle"]);
  });
});

describe("trimmed", () => {
  it("cuts marks at the trimmed ends and drops the ones left empty", () => {
    expect(trimmed("   ab  ", [[0, 4], [5, 7]])).toEqual({ text: "ab", marks: [[0, 1]] });
    expect(trimmed("\t a", [[2, 3]])).toEqual({ text: "a", marks: [[0, 1]] });
  });
});

describe("cleanMarks", () => {
  it("keeps only whole, non-empty ranges within the text, in order and not overlapping", () => {
    const ranges = [[-1, 2], [1.5, 3], [3, 3], [5, 2], [0, 99], "x", [1], [1, 2, 3], null, [2, 4], [3, 5], [4, 6], [Number.NaN, 7], [8, Infinity], ["8", "9"]];
    expect(cleanMarks(ranges, 10)).toEqual([[2, 4], [4, 6]]);
    expect(cleanMarks([[6, 8], [2, 4]], 10)).toEqual([[6, 8]]);
  });

  it("takes nothing that is not a list, and at most MAX_ROW_MARKS", () => {
    for (const bad of [undefined, null, "0,1", 3, { 0: [0, 1] }]) expect(cleanMarks(bad, 10)).toEqual([]);
    const many = Array.from({ length: 100 }, (_, i) => [i * 2, i * 2 + 1]);
    expect(cleanMarks(many, 500)).toHaveLength(MAX_ROW_MARKS);
  });

  it("drops what a hostile answer puts past the text in a row's label", () => {
    expect(lineLabel(s, 1, "ab", [[0, 1], [1, 400]])).toEqual({ label: "1: ab", marks: [[3, 4]] });
  });
});
