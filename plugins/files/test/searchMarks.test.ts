// The Search side's line rows in the tab view carry the marks of their matches (wiki: Files search
// redesign, slice 2): from `search.file`'s `ranges`, shifted for the row's label; none from an
// answer without them; a line whose ranges are not pairs of counts is not taken.

import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { answerWith, enter, hold, linesWith, list, row, rows, s, shell, start, stop } from "./searchHarness.ts";
import { lineKey } from "../views/searchModel.ts";

beforeEach(start);

afterEach(async () => {
  try {
    expect(shell.refused).toEqual([]);
  } finally {
    await stop();
  }
});

async function open(path: string): Promise<void> {
  shell.event(list(), "toggle", { key: path, index: 0, expanded: true });
  await shell.settle();
}

describe("a line row's marks", () => {
  it("marks the matches in the label, past the line's number and the trimmed spaces", async () => {
    linesWith(({ path }) => ({ path, total: 1, matches: [{ line: 3, text: "  let main = main;", ranges: [[6, 10], [13, 17]] }] }));
    await enter("main");
    await open("src/main.rs");
    const r = row(lineKey("src/main.rs", 3));
    expect(r.props.label).toBe(s.t("searchLine", { line: 3, text: "let main = main;" }));
    expect(r.props.marks).toEqual([[7, 11], [14, 18]]);
  });

  it("never come in the row itself, which Papote 0.2.0 would refuse whole, but in a change after it", async () => {
    linesWith(({ path }) => ({ path, total: 1, matches: [{ line: 1, text: "main", ranges: [[0, 4]] }] }));
    await enter("main");
    await open("src/main.rs");
    const inserted = shell.records.filter((r) => r.op === "insert").map((r) => JSON.stringify(r));
    expect(inserted.some((r) => r.includes(JSON.stringify(s.t("searchLine", { line: 1, text: "main" }))))).toBe(true);
    expect(inserted.filter((r) => r.includes("\"marks\""))).toEqual([]);
    const marks = shell.records.filter((r) => r.op === "prop" && JSON.stringify(r).includes("\"marks\""));
    expect(marks.length).toBeGreaterThan(0);
  });

  it("keeps the marks on a row dimmed while a new search runs", async () => {
    linesWith(({ path }) => ({ path, total: 1, matches: [{ line: 1, text: "main", ranges: [[0, 4]] }] }));
    await enter("main");
    await open("src/main.rs");
    const later = hold();
    answerWith(() => later.promise);
    await enter("mai");
    const r = row(lineKey("src/main.rs", 1));
    expect(r.props.dim).toBe(true);
    expect(r.props.marks).toEqual([[3, 7]]);
    later.resolve({ files: [], matches: 0 });
    await shell.settle();
  });

  it("sends no marks for an answer without ranges, or with none", async () => {
    linesWith(({ path }) => ({ path, total: 2, matches: [{ line: 1, text: "main" }, { line: 2, text: "x", ranges: [] }] }));
    await enter("main");
    await open("src/main.rs");
    expect(row(lineKey("src/main.rs", 1)).props.marks).toBeUndefined();
    expect(row(lineKey("src/main.rs", 2)).props.marks).toBeUndefined();
  });

  it("takes no line of an answer whose ranges are not pairs of counts", async () => {
    linesWith(({ path }) => ({ path, total: 1, matches: [{ line: 1, text: "main", ranges: [[0, "4"]] }] }));
    await enter("main");
    await open("src/main.rs");
    expect(rows()).toEqual(["main.rs", "README.md"]);
  });
});
