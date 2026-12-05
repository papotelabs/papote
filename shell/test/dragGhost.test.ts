import { describe, expect, it } from "vitest";
import { gapAt } from "../src/ui/lib/dragGhost";

/** A row of the given box, as far as gapAt reads it. */
const row = (left: number, top: number, width: number, height: number) =>
  ({ getBoundingClientRect: () => ({ left, top, width, height, right: left + width, bottom: top + height }) }) as unknown as HTMLElement;

describe("gapAt", () => {
  const first = row(0, 0, 100, 20);
  const middle = row(0, 24, 100, 20);
  const last = row(0, 48, 100, 20);
  const rows = [first, middle, last];

  it("puts the line halfway between two rows", () => {
    expect(gapAt(middle, "before", rows, false)).toBe(22);
    expect(gapAt(middle, "after", rows, false)).toBe(46);
  });

  it("puts it on the edge at the list's ends", () => {
    expect(gapAt(first, "before", rows, false)).toBe(0);
    expect(gapAt(last, "after", rows, false)).toBe(68);
  });

  it("goes sideways along a strip", () => {
    const left = row(0, 0, 60, 30);
    const right = row(62, 0, 60, 30);
    expect(gapAt(left, "after", [left, right], true)).toBe(61);
    expect(gapAt(right, "before", [left, right], true)).toBe(61);
  });

  it("ignores a neighbour far away (another group, after its label)", () => {
    const far = row(0, 80, 100, 20);
    expect(gapAt(first, "after", [first, far], false)).toBe(20);
  });
});
