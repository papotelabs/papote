// The placing functions on shared/layout-cases.json, the table the backend's Rust runs too
// (backend/src/layout/tests.rs), so the view and the backend place panels alike.

import { describe, expect, it } from "vitest";
import cases from "../shared/layout-cases.json" with { type: "json" };
import { emptySlots, firstSlotFor, movePanel, NoRoom, placePanel, placed, removePanel, resizePanel, type Box, type EmptySlot, type Height, type Placed } from "../shared/layout.ts";

interface Case {
  name: string;
  panels: Box[];
  op: Record<string, unknown> & { kind: string };
  places: string[];
  slots?: EmptySlot[];
  narrow?: boolean;
  widths?: Record<string, number>;
  first?: EmptySlot;
  refused?: boolean;
}

const places = (ps: readonly Placed<Box>[]) => ps.map((p) => `${p.id}@${p.row},${p.column}`);

function run(c: Case): readonly Placed<Box>[] {
  const start = placed(c.panels);
  const op = c.op;
  const id = String(op.id ?? "");
  switch (op.kind) {
    case "placed":
    case "first":
      return start;
    case "place":
      return placePanel(start, op.panel as Box, { row: op.row as number, column: op.column as number, columns: op.columns as number | null });
    case "resize":
      return resizePanel(start, id, { width: op.width as number, height: op.height as Height });
    case "step":
      return movePanel(start, id, op.step as -1 | 1);
    case "remove":
      return removePanel(start, id);
    default:
      throw new Error(`unknown op ${op.kind}`);
  }
}

describe("the shared layout cases", () => {
  it("has the table", () => {
    expect((cases.cases as unknown[]).length).toBeGreaterThan(10);
  });

  for (const c of cases.cases as unknown as Case[]) {
    it(c.name, () => {
      if (c.refused === true) {
        expect(() => run(c)).toThrow(NoRoom);
        return;
      }
      const after = run(c);
      expect(places(after)).toEqual(c.places);
      if (c.slots) expect(emptySlots(after, c.narrow === true)).toEqual(c.slots);
      for (const [id, width] of Object.entries(c.widths ?? {})) expect(after.find((p) => p.id === id)?.width).toBe(width);
      if (c.first) expect(firstSlotFor(after, c.op.width as number)).toEqual(c.first);
    });
  }
});

describe("movePanel at the ends", () => {
  it("answers the same layout when nothing moves", () => {
    const start = placed([{ id: "a", width: 4, height: "fit" }]);
    expect(movePanel(start, "a", -1)).toBe(start);
  });
});
