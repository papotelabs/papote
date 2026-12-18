// The diff's change map (diffMap.ts): hunks as lines, then marks as fractions of the scroll bar.

import { Text } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import { diffMarks, hunkLines, sameMarks } from "../src/editor/diffMap";

const text = (s: string) => Text.of(s.split("\n"));

describe("diffMarks", () => {
  it("puts a hunk at its first line's share of the file", () => {
    expect(diffMarks([{ startB: 1, linesA: 0, linesB: 2 }, { startB: 6, linesA: 1, linesB: 1 }], 10)).toEqual([
      { index: 0, kind: "added", at: 0, size: 0.2 },
      { index: 1, kind: "modified", at: 0.5, size: 0.1 },
    ]);
  });

  it("makes a pure removal a tick on the edge above its line", () => {
    expect(diffMarks([{ startB: 5, linesA: 3, linesB: 0 }], 8)).toEqual([{ index: 0, kind: "removed", at: 0.5, size: 0 }]);
  });

  it("keeps marks inside the track, and survives an empty file", () => {
    const [m] = diffMarks([{ startB: 9, linesA: 0, linesB: 5 }], 10);
    expect(m?.at).toBeCloseTo(0.8);
    expect((m?.at ?? 0) + (m?.size ?? 0)).toBeCloseTo(1);
    expect(diffMarks([{ startB: 1, linesA: 2, linesB: 0 }], 0)).toEqual([{ index: 0, kind: "removed", at: 0, size: 0 }]);
    expect(diffMarks([], 10)).toEqual([]);
  });
});

describe("hunkLines", () => {
  it("counts the lines of each side", () => {
    const a = text("one\ntwo\nthree\nfour");
    const b = text("one\nTWO\nnew\nthree\nfour");
    // two -> TWO, new (a: line 2, b: lines 2-3)
    const chunk = { fromA: 4, toA: 8, fromB: 4, toB: 12 };
    expect(hunkLines([chunk], a, b)).toEqual([{ startB: 2, linesA: 1, linesB: 2 }]);
  });

  it("reads an addition and a removal", () => {
    const a = text("one\ntwo\nthree");
    const b = text("one\nthree");
    // "two\n" removed: empty in b, at b's line 2
    expect(hunkLines([{ fromA: 4, toA: 8, fromB: 4, toB: 4 }], a, b)).toEqual([{ startB: 2, linesA: 1, linesB: 0 }]);
    expect(hunkLines([{ fromA: 4, toA: 4, fromB: 4, toB: 8 }], b, a)).toEqual([{ startB: 2, linesA: 0, linesB: 1 }]);
  });
});

describe("sameMarks", () => {
  it("tells equal maps from different ones", () => {
    const m = { index: 0, kind: "added", at: 0.1, size: 0.1 } as const;
    expect(sameMarks([m], [{ ...m }])).toBe(true);
    expect(sameMarks([m], [{ ...m, at: 0.2 }])).toBe(false);
    expect(sameMarks([m], [])).toBe(false);
  });
});
