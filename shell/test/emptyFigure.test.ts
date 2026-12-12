// One tangram figure per screen (src/state/emptyFigure.ts): the largest empty area's claim wins, the
// earliest among equals; a claim that ends hands the figure on. And the fallen-piece figure
// (SLIPPED_SQUARE) keeps the square's pieces, with one of them moved out.

import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";
import { claimFigure, figureWinner, type EmptyArea } from "../src/state/emptyFigure";
import { LOADER_SQUARE, SLIPPED_SQUARE } from "../src/ui/brand/tangramFigures";

describe("figureWinner", () => {
  it("is null without claims", () => {
    expect(figureWinner([])).toBeNull();
  });

  it("gives the figure to the largest area, whatever the order", () => {
    expect(figureWinner([{ id: 0, area: "popover" }, { id: 1, area: "pane" }, { id: 2, area: "page" }])).toBe(2);
    expect(figureWinner([{ id: 5, area: "page" }, { id: 6, area: "pane" }])).toBe(5);
  });

  it("keeps it for the earliest claim among equals", () => {
    expect(figureWinner([{ id: 4, area: "pane" }, { id: 3, area: "pane" }])).toBe(3);
  });
});

describe("claimFigure", () => {
  const claim = (area: EmptyArea) => createRoot((dispose) => ({ has: claimFigure(area), dispose }));

  it("hands the figure on when the larger claim ends", () => {
    const dock = claim("pane");
    expect(dock.has()).toBe(true);
    const page = claim("page");
    expect(page.has()).toBe(true);
    expect(dock.has()).toBe(false);
    page.dispose();
    expect(dock.has()).toBe(true);
    dock.dispose();
  });
});

describe("SLIPPED_SQUARE", () => {
  it("moves the square 1.5 to the right and drops the first small triangle out of it", () => {
    LOADER_SQUARE.forEach(([x, y, a], i) => {
      const slipped = SLIPPED_SQUARE[i];
      if (i === 3 || slipped === undefined) return;
      expect(slipped[0]).toBeCloseTo(x + 1.5, 4);
      expect(slipped[1]).toBeCloseTo(y, 4);
      expect(slipped[2]).toBe(a);
    });
    expect(SLIPPED_SQUARE[3]).not.toEqual(LOADER_SQUARE[3]);
  });
});
