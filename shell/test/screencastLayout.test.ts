// Where a screencast's picture goes (state/screencastLayout.ts), the canvas placement drawn from it
// (ui/lib/screencastDraw.ts) and the page point an input maps to through it (screencastInput.ts):
// the person's tabs fit whole; an agent's page takes the box's width, centred and scrolled.

import { describe, expect, it } from "vitest";
import { pagePoint } from "../src/state/screencastInput";
import { layoutPage, pageSizeOf, pictureStreamSize, planBox, sameArea, sameSize, wheelScrollsBox } from "../src/state/screencastLayout";
import { placeFrame, placeOnCanvas } from "../src/ui/lib/screencastDraw";

const BOX = { width: 1185, height: 800 };
const meta = (deviceWidth: number, deviceHeight: number) => ({ offsetTop: 0, pageScaleFactor: 1, deviceWidth, deviceHeight, scrollOffsetX: 0, scrollOffsetY: 0 });

describe("layoutPage", () => {
  it("fits the person's page whole from the top-left corner, as before", () => {
    expect(layoutPage({ width: 1280, height: 800 }, { width: 640, height: 900 }, "fit")).toEqual({ scale: 0.5, x: 0, y: 0, width: 640, height: 400, contentHeight: 900 });
  });

  it("gives a tall agent's page the box's width and the height to scroll", () => {
    const at = layoutPage({ width: 1280, height: 2000 }, BOX, "width");
    expect(at?.scale).toBeCloseTo(1185 / 1280);
    expect([at?.x, at?.width, at?.contentHeight]).toEqual([0, 1185, 1852]);
  });

  it("fills the width of a wide page, top-aligned, with nothing to scroll", () => {
    const at = layoutPage({ width: 1920, height: 1080 }, BOX, "width");
    expect([at?.x, at?.width, at?.height, at?.contentHeight]).toEqual([0, 1185, 666.5625, 800]);
  });

  it("never enlarges a page narrower than the box: centred at its own size", () => {
    expect(layoutPage({ width: 800, height: 2000 }, BOX, "width")).toEqual({ scale: 1, x: 192.5, y: 0, width: 800, height: 2000, contentHeight: 2000 });
    expect(layoutPage({ width: 800, height: 600 }, BOX, "width")?.contentHeight).toBe(800);
  });

  it("is null for an empty page or box", () => {
    expect(layoutPage({ width: 0, height: 10 }, BOX, "width")).toBeNull();
    expect(layoutPage({ width: 10, height: 10 }, { width: 10, height: Number.NaN }, "fit")).toBeNull();
  });
});

describe("the page's size and sizes compared", () => {
  it("reads the page's size from a frame's meta, without its top offset", () => {
    expect(pageSizeOf(meta(1280, 2000))).toEqual({ width: 1280, height: 2000 });
    expect(pageSizeOf({ ...meta(1280, 2000), offsetTop: 100 })).toEqual({ width: 1280, height: 1900 });
    expect(pageSizeOf(null)).toBeNull();
    expect(pageSizeOf(meta(0, 800))).toBeNull();
    expect(pageSizeOf(meta(Number.POSITIVE_INFINITY, 800))).toBeNull();
  });

  it("compares sizes and areas", () => {
    expect(sameSize(null, null)).toBe(true);
    expect(sameSize({ width: 1, height: 2 }, { width: 1, height: 2 })).toBe(true);
    expect(sameSize({ width: 1, height: 2 }, null)).toBe(false);
    expect(sameArea({ width: 1, height: 2, dpr: 1 }, { width: 1, height: 2, dpr: 2 })).toBe(false);
    expect(sameArea({ width: 1, height: 2, dpr: 1 }, { width: 1, height: 2, dpr: 1 })).toBe(true);
  });
});

describe("the stream's size", () => {
  it("is the box for the person's page, and for an agent's before its first frame", () => {
    expect(pictureStreamSize(BOX, { width: 800, height: 2000 }, "fit", 1)).toEqual({ width: 1185, height: 800, dpr: 1 });
    expect(pictureStreamSize(BOX, null, "width", 1)).toEqual({ width: 1185, height: 800, dpr: 1 });
  });

  it("is the picture as drawn for an agent's page, within the server's bounds", () => {
    // 1280 × 2000 drawn 1185 wide: 1852 high, not shrunk to the box's 800.
    expect(pictureStreamSize(BOX, { width: 1280, height: 2000 }, "width", 1)).toEqual({ width: 1185, height: 1852, dpr: 1 });
    // At a ratio of 2 the height passes 2160 and is held there.
    expect(pictureStreamSize(BOX, { width: 1280, height: 2000 }, "width", 2)).toEqual({ width: 2370, height: 2160, dpr: 2 });
    expect(pictureStreamSize(BOX, { width: 800, height: 600 }, "width", 1)).toEqual({ width: 800, height: 600, dpr: 1 });
  });
});

describe("planBox", () => {
  it("keeps the person's canvas at the stream's size", () => {
    expect(planBox({ width: 1200, height: 800, dpr: 1 }, null, "fit")).toEqual({
      canvas: { width: 1200, height: 800, fill: "fit", ratio: 1 },
      contentHeight: null,
      stream: { width: 1200, height: 800, dpr: 1 },
    });
  });

  it("sizes an agent's canvas to the box's width and the content's height, at the screen's ratio", () => {
    expect(planBox({ ...BOX, dpr: 2 }, { width: 1280, height: 2000 }, "width")).toEqual({
      canvas: { width: 2370, height: 3704, fill: "width", ratio: 2 },
      contentHeight: 1852,
      stream: { width: 2370, height: 2160, dpr: 2 },
    });
    expect(planBox({ ...BOX, dpr: Number.NaN }, null, "width").canvas).toEqual({ width: 1185, height: 800, fill: "width", ratio: 1 });
  });

  it("plans nothing for an empty box", () => {
    expect(planBox({ width: 1185, height: 0, dpr: 1 }, null, "width")).toEqual({ canvas: null, contentHeight: null, stream: null });
    expect(planBox({ width: 0, height: 0, dpr: 1 }, null, "fit").canvas).toBeNull();
  });
});

describe("placing on the canvas", () => {
  it("centres a narrow page at the canvas's ratio", () => {
    expect(placeOnCanvas({ width: 800, height: 2000 }, { width: 800, height: 2000 }, 2370, 4000, "width", 2)).toEqual({ x: 385, y: 0, width: 1600, height: 4000 });
  });

  it("fits the frame's own pixels for the person's page, or without a page size", () => {
    expect(placeOnCanvas({ width: 640, height: 400 }, { width: 1280, height: 800 }, 800, 800, "fit", 1)).toEqual(placeFrame(640, 400, 800, 800));
    expect(placeOnCanvas({ width: 640, height: 400 }, null, 800, 800, "width", 1)).toEqual({ x: 0, y: 0, width: 800, height: 500 });
    expect(placeOnCanvas({ width: 640, height: 400 }, { width: 0, height: 0 }, 800, 800, "width", 1)).toEqual({ x: 0, y: 0, width: 0, height: 0 });
  });
});

describe("pagePoint through the same placement", () => {
  it("maps a point of a centred page", () => {
    expect(pagePoint(meta(800, 2000), 1185, 800, 592.5, 100, { fill: "width" })).toEqual({ x: 400, y: 100 });
    expect(pagePoint(meta(800, 2000), 1185, 800, 100, 100, { fill: "width" })).toBeNull();
  });

  it("adds the box's scroll", () => {
    expect(pagePoint(meta(800, 2000), 1185, 800, 592.5, 100, { fill: "width", scrollTop: 500 })).toEqual({ x: 400, y: 600 });
    expect(pagePoint(meta(800, 2000), 1185, 800, 592.5, 700, { fill: "width", scrollTop: 1500 })).toBeNull();
    expect(pagePoint(meta(1280, 2000), 1185, 800, 592.5, 100, { fill: "width", scrollTop: 900 })).toEqual({ x: 640, y: 1080.17 });
  });

  it("is the old fit for the person's page", () => {
    expect(pagePoint(meta(1280, 800), 640, 400, 100, 50, {})).toEqual({ x: 200, y: 100 });
  });
});

describe("wheelScrollsBox", () => {
  it("scrolls the box while it can move that way, then leaves the wheel to the page", () => {
    const top = { top: 0, client: 800, height: 1852 };
    const bottom = { ...top, top: 1052 };
    expect(wheelScrollsBox(100, top)).toBe(true);
    expect(wheelScrollsBox(-100, top)).toBe(false);
    expect(wheelScrollsBox(100, bottom)).toBe(false);
    expect(wheelScrollsBox(-100, bottom)).toBe(true);
    expect(wheelScrollsBox(0, top)).toBe(false);
    expect(wheelScrollsBox(Number.NaN, top)).toBe(false);
    expect(wheelScrollsBox(100, { top: 0, client: 800, height: 800 })).toBe(false);
  });
});
