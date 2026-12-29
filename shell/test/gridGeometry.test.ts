// The arithmetic of an editable grid's gestures (ui/lib/gridGeometry.ts) and what it says
// (gridEditText.ts): hit-testing a point, where a move or a resize goes, whether it fits, the
// keyboard's steps, and the outline drawn inside the grid even for a refused place.

import { describe, expect, it } from "vitest";
import { cellAt, changed, drawnSpot, fits, grabOf, lineAt, movedTo, resizedTo, stepMove, stepResize, tracksOf, type GridMetrics, type Spot } from "../src/ui/lib/gridGeometry";
import { gridSay, outlineWord, spotWords } from "../src/ui/lib/gridEditText";

/** Four 100px columns and two 96px rows, 10px apart. */
const m: GridMetrics = { columns: [100, 100, 100, 100], rows: [96, 96], columnGap: 10, rowGap: 10, rowUnit: 96 };
const runs: Spot = { column: 3, row: 1, columns: 2, rows: 2 };

describe("hit-testing", () => {
  it("reads resolved track lists, leaving other words out", () => {
    expect(tracksOf("100px 100.5px  96px")).toEqual([100, 100.5, 96]);
    expect(tracksOf("none")).toEqual([]);
    expect(tracksOf("repeat(4, 1fr) 20px")).toEqual([20]);
  });

  it("finds the track under a point, a gap going to the nearer one, rows going on past the last", () => {
    expect([lineAt(-1, m.columns, 10, 100), lineAt(0, m.columns, 10, 100), lineAt(99, m.columns, 10, 100)]).toEqual([0, 1, 1]);
    expect([lineAt(104, m.columns, 10, 100), lineAt(106, m.columns, 10, 100), lineAt(425, m.columns, 10, 100)]).toEqual([1, 2, 4]);
    expect(lineAt(470, m.columns, 10, 100)).toBe(5);
    // Past the two drawn rows (ending at 202), more rows of 96 + 10.
    expect([lineAt(150, m.rows, 10, 96), lineAt(250, m.rows, 10, 96), lineAt(320, m.rows, 10, 96)]).toEqual([2, 3, 4]);
    expect(cellAt(m, 200, 110)).toEqual({ column: 2, row: 2 });
  });
});

describe("a move", () => {
  it("keeps the grab point under the pointer, and fits only inside the grid", () => {
    const grab = grabOf(runs, { column: 4, row: 1 });
    expect(grab).toEqual({ column: 1, row: 0 });
    expect(movedTo(runs, { column: 2, row: 4 }, grab)).toEqual({ ...runs, column: 1, row: 4 });
    expect(fits(movedTo(runs, { column: 2, row: 4 }, grab), 4, 8)).toBe(true);
    // Its second column would hang past the fourth: refused.
    expect(fits(movedTo(runs, { column: 5, row: 4 }, grab), 4, 8)).toBe(false);
    expect(fits({ ...runs, column: 0 }, 4, 8)).toBe(false);
    expect(fits({ ...runs, row: 0 }, 4, 8)).toBe(false);
    expect(grabOf(runs, { column: 9, row: 9 })).toEqual({ column: 1, row: 1 });
  });

  it("steps one cell by the keyboard, never leaving the grid", () => {
    expect(stepMove(runs, 1, 0, 4)).toEqual(runs);
    expect(stepMove(runs, -1, 0, 4)).toEqual({ ...runs, column: 2 });
    expect(stepMove(runs, 0, -1, 4)).toEqual(runs);
    expect(stepMove(runs, 0, 3, 4)).toEqual({ ...runs, row: 4 });
  });

  it("draws a refused place inside the grid, its span cut", () => {
    expect(drawnSpot({ ...runs, column: 4 }, 4, 8)).toEqual({ column: 4, row: 1, columns: 1, rows: 2 });
    expect(drawnSpot({ ...runs, column: 0 }, 4, 8)).toEqual({ column: 1, row: 1, columns: 1, rows: 2 });
    expect(drawnSpot({ ...runs, rows: 12 }, 4, 8)).toEqual({ column: 3, row: 1, columns: 2, rows: 8 });
  });
});

describe("a resize", () => {
  it("follows the far corner, at least a cell, and fits within the columns and the most rows", () => {
    expect(resizedTo(runs, { column: 4, row: 3 })).toEqual({ ...runs, rows: 3 });
    expect(resizedTo(runs, { column: 1, row: 0 })).toEqual({ ...runs, columns: 1, rows: 1 });
    expect(fits(resizedTo(runs, { column: 5, row: 2 }), 4, 8)).toBe(false);
    expect(fits(resizedTo(runs, { column: 4, row: 9 }), 4, 8)).toBe(false);
    expect(fits(resizedTo(runs, { column: 4, row: 8 }), 4, 8)).toBe(true);
  });

  it("keeps a fitting cell fitting while it keeps one row", () => {
    const note: Spot = { column: 1, row: 2, columns: 1, rows: 1, fit: true };
    expect(resizedTo(note, { column: 2, row: 2 })).toEqual({ ...note, columns: 2 });
    expect(resizedTo(note, { column: 1, row: 4 })).toEqual({ column: 1, row: 2, columns: 1, rows: 3 });
    expect(stepResize(note, 0, 1, 4, 8, note)).toEqual({ column: 1, row: 2, columns: 1, rows: 2 });
    expect(stepResize({ column: 1, row: 2, columns: 1, rows: 2 }, 0, -1, 4, 8, note)).toEqual(note);
    expect(stepResize(runs, 1, 0, 4, 8, runs)).toEqual(runs);
    expect(stepResize({ ...runs, rows: 8 }, 0, 1, 4, 8, runs)).toEqual({ ...runs, rows: 8 });
  });

  it("tells a drop that changes nothing", () => {
    expect(changed(runs, { ...runs })).toBe(false);
    expect(changed(runs, { ...runs, rows: 3 })).toBe(true);
    expect(changed({ ...runs, rows: 1, fit: true }, { ...runs, rows: 1 })).toBe(true);
  });
});

describe("what the grid says", () => {
  it("fills names and plural forms, and says a fitting height in words", () => {
    expect(gridSay("moveAt", spotWords("Runs", runs))).toBe("Runs: column 3, row 1, 2 columns wide.");
    expect(gridSay("resizeAt", spotWords("Note", { column: 1, row: 1, columns: 1, rows: 1, fit: true }))).toBe("Note: 1 column wide, fits its content high.");
    expect(gridSay("resizeDropped", spotWords("Runs", { ...runs, rows: 1 }))).toBe("Runs resized to 2 columns wide, 1 row high.");
    expect(gridSay("grip", { label: "Runs" })).toBe("Resize Runs: drag, or press Space then the arrows");
    expect(gridSay("handle", { label: "Runs" })).toBe("Move Runs");
  });

  it("words the outline with a mark: where a move drops, the size a resize gives, or why not", () => {
    expect(outlineWord("move", runs, true)).toBe("✓ Drop here · column 3, row 1");
    expect(outlineWord("move", { ...runs, column: 4 }, false)).toBe("✕ Outside the grid · not here");
    expect(outlineWord("resize", runs, true)).toBe("✓ 2 columns × 2 rows");
    expect(outlineWord("resize", { column: 1, row: 1, columns: 3, rows: 1, fit: true }, true)).toBe("✓ 3 columns, fits its content");
    expect(outlineWord("resize", { ...runs, rows: 9 }, false)).toBe("✕ Too large · not here");
    expect(outlineWord("resize", { ...runs, columns: 1 }, true, "fr")).toBe("✓ 1 column × 2 rows");
  });
});
