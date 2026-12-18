// The places Back and Forward walk through (views/placeHistory.ts): a jump records its place and
// leaves the one it came from as it was last seen; a short cursor move only updates the place; a
// far one is a place of its own; going back and then jumping drops what was forward.

import { describe, expect, it } from "vitest";
import { BIG_JUMP_LINES, MAX_PLACES, PlaceHistory } from "../views/placeHistory.ts";

const at = (path: string, line: number, col = 0) => ({ path, line, col });

describe("PlaceHistory", () => {
  it("starts with nowhere to go", () => {
    const h = new PlaceHistory();
    expect(h.current).toBeNull();
    expect(h.canBack || h.canForward).toBe(false);
    expect(h.move("back")).toBeNull();
    expect(h.move("forward")).toBeNull();
  });

  it("leaves the place it jumps from as the cursor last was, and goes back to it", () => {
    const h = new PlaceHistory();
    h.cursor("a.ts", 3, 1);
    h.cursor("a.ts", 7, 2);
    h.jump(at("b.ts", 40));
    expect(h.all).toEqual([at("a.ts", 7, 2), at("b.ts", 40)]);
    expect(h.move("back")).toEqual(at("a.ts", 7, 2));
    expect(h.canForward).toBe(true);
    expect(h.move("forward")).toEqual(at("b.ts", 40));
    expect(h.move("forward")).toBeNull();
  });

  it("updates the place on a short move, and records a far one", () => {
    const h = new PlaceHistory();
    h.visit("a.ts");
    h.cursor("a.ts", 1 + BIG_JUMP_LINES - 1, 0);
    expect(h.all).toEqual([at("a.ts", BIG_JUMP_LINES)]);
    h.cursor("a.ts", BIG_JUMP_LINES + BIG_JUMP_LINES, 0);
    expect(h.all.map((p) => p.line)).toEqual([BIG_JUMP_LINES, 2 * BIG_JUMP_LINES]);
  });

  it("ignores the cursor of a file that is not the place's, and a jump to the place already there", () => {
    const h = new PlaceHistory();
    h.visit("a.ts");
    h.cursor("b.ts", 5, 0);
    expect(h.all).toEqual([at("a.ts", 1)]);
    h.jump(at("a.ts", 1));
    expect(h.all).toHaveLength(1);
  });

  it("records a file shown once, not again while it is the place's", () => {
    const h = new PlaceHistory();
    h.visit("a.ts");
    h.visit("a.ts");
    h.visit("b.ts");
    expect(h.all.map((p) => p.path)).toEqual(["a.ts", "b.ts"]);
    // Back arrives at a.ts: its being shown is not a new place.
    h.move("back");
    h.visit("a.ts");
    expect(h.all).toHaveLength(2);
    expect(h.index).toBe(0);
  });

  it("drops what was forward when the person jumps after going back", () => {
    const h = new PlaceHistory();
    h.visit("a.ts");
    h.jump(at("b.ts", 2));
    h.jump(at("c.ts", 3));
    h.move("back");
    h.move("back");
    h.jump(at("d.ts", 4));
    expect(h.all.map((p) => p.path)).toEqual(["a.ts", "d.ts"]);
    expect(h.canForward).toBe(false);
  });

  it("keeps the most recent places only", () => {
    const h = new PlaceHistory();
    for (let i = 1; i <= MAX_PLACES + 20; i++) h.jump(at("a.ts", i));
    expect(h.all).toHaveLength(MAX_PLACES);
    expect(h.current).toEqual(at("a.ts", MAX_PLACES + 20));
    expect(h.all[0]).toEqual(at("a.ts", 21));
  });

  it("follows a rename, and forgets everything on clear", () => {
    const h = new PlaceHistory();
    h.jump(at("src/a.ts", 1));
    h.jump(at("b.ts", 1));
    h.renamed((p) => (p.startsWith("src/") ? `lib/${p.slice(4)}` : null));
    expect(h.all.map((p) => p.path)).toEqual(["lib/a.ts", "b.ts"]);
    h.clear();
    expect(h.current).toBeNull();
    expect(h.all).toEqual([]);
  });

  it("hands out copies: changing a place it gave leaves its own", () => {
    const h = new PlaceHistory();
    h.jump(at("a.ts", 1));
    h.jump(at("b.ts", 1));
    const place = h.move("back");
    if (place) place.line = 99;
    expect(h.current).toEqual(at("a.ts", 1));
  });
});
