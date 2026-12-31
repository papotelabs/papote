// Where the toast stack stands from regular width (ui/frame/toastPlace.ts), as arithmetic on the
// boxes measured: the chosen corner's physical side, the right panes' head and bar on their side,
// the navigation on the other, and the composers under the stack alone.

import { describe, expect, it } from "vitest";
import { TOAST_POSITIONS } from "../src/state/notificationPrefs";
import { atBottom, floorOf, placeOf, sideOf, type PlaceInput } from "../src/ui/frame/toastPlace";

const box = (left: number, top: number, width: number, height: number) => ({ left, top, right: left + width, bottom: top + height });
const W = 1280;
const BARS = [box(0, 0, W, 40), box(0, 40, W, 30)];
const RAIL = box(1228, 40, 52, 760);
const HEAD = box(864, 40, 416, 50);
const at = (o: Partial<PlaceInput>) => placeOf({ side: "right", head: null, bars: [], rail: null, navs: [], width: W, ...o });

describe("a corner's side and edge", () => {
  it("are the window's physical ones", () => {
    expect(TOAST_POSITIONS.map((p) => [sideOf(p), atBottom(p)])).toEqual([
      ["left", false], ["right", false], ["left", true], ["right", true],
    ]);
  });
});

describe("the right panes' side", () => {
  it("hangs under the shown pane's head, inside its outer edge, as wide as the pane leaves room", () => {
    expect(at({ head: HEAD, rail: RAIL })).toEqual({ top: 98, x: 64, room: 392 });
    // A pane still sliding in from under the pane bar: the side keeps clear of the bar, the room the pane's.
    expect(at({ head: box(1100, 40, 416, 50), rail: RAIL })).toEqual({ top: 98, x: 64, room: 392 });
    // Right to left, the pane and the bar stand on the left: that side measures from there.
    expect(at({ side: "left", head: box(52, 40, 416, 50), rail: box(0, 40, 52, 760) })).toEqual({ top: 98, x: 64, room: 392 });
    // A pane narrower than a toast: the room shrinks with it, never below nothing.
    expect(at({ side: "left", head: box(0, 0, 20, 50) })?.room).toBe(0);
  });

  it("with no pane shown, stands under the lowest bar and clear of the pane bar; with neither, keeps its defaults", () => {
    expect(at({ bars: BARS, rail: RAIL })).toEqual({ top: 78, x: 64, room: 1204 });
    expect(at({ bars: BARS })).toEqual({ top: 78, x: 12, room: 1256 });
    expect(at({})).toBeNull();
    // A head on the other side gives no top of its own.
    expect(at({ side: "left", head: HEAD })).toBeNull();
  });
});

describe("the other side", () => {
  it("stands under the bars, clear of the navigation on its edge, its room short of the pane across", () => {
    const nav = box(16, 90, 224, 600);
    expect(at({ side: "left", bars: BARS, navs: [nav], head: HEAD, rail: RAIL })).toEqual({ top: 78, x: 252, room: 600 });
    // The panel collapsed: only the pane bar stands across.
    expect(at({ side: "left", bars: BARS, navs: [nav], rail: RAIL })).toEqual({ top: 78, x: 252, room: 964 });
    // A column shorter than it is wide (Settings' list, a search finding nothing) is kept clear of too.
    expect(at({ side: "left", bars: BARS, navs: [box(16, 90, 224, 130)] })?.x).toBe(252);
    // A navigation on the other edge is none of its side's.
    expect(at({ side: "left", bars: BARS, navs: [box(1000, 90, 200, 600)] })).toEqual({ top: 78, x: 12, room: 1256 });
    // Right to left, Settings' list stands on the right: a right corner keeps clear of it.
    expect(at({ bars: BARS, navs: [box(1040, 90, 224, 600)] })?.x).toBe(252);
  });
});

describe("the floor", () => {
  it("clears the tallest composer under the stack's span, and ignores a hidden one or one beside it", () => {
    const span = { left: 12, right: 380 };
    expect(floorOf([], 800, span)).toBe(0);
    expect(floorOf([box(0, 700, 600, 80), box(0, 650, 600, 120), box(0, 0, 0, 0)], 800, span)).toBe(158);
    // The conversation's composer in the right pane: a bottom-left stack stays on the status bar.
    expect(floorOf([box(864, 700, 416, 80)], 800, span)).toBe(0);
    expect(floorOf([box(864, 700, 416, 80)], 800, { left: 876, right: 1216 })).toBe(108);
    expect(floorOf([box(380, 700, 100, 80)], 800, span)).toBe(0);
  });
});
