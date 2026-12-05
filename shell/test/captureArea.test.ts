// `ui-capture`'s geometry: the area a drag selects, where the picture is drawn on the veil, that
// area in the picture's pixels, and the scale a capture is taken at.

import { describe, expect, it } from "vitest";
import { MAX_PIXELS, MIN_SIDE, areaBetween, captureScale, clampTo, fitWithin, inPicturePixels, isLargeEnough, wholeOf } from "../src/capture/area";

describe("the area a drag selects", () => {
  it("is the rectangle between the two points, whichever way the drag went", () => {
    const area = { x: 10, y: 20, width: 90, height: 40 };
    expect(areaBetween({ x: 10, y: 20 }, { x: 100, y: 60 })).toEqual(area);
    expect(areaBetween({ x: 100, y: 60 }, { x: 10, y: 20 })).toEqual(area);
    expect(areaBetween({ x: 100, y: 20 }, { x: 10, y: 60 })).toEqual(area);
  });

  it("is an area only from MIN_SIDE on each side: a click or a slip is not", () => {
    expect(isLargeEnough({ x: 0, y: 0, width: MIN_SIDE, height: MIN_SIDE })).toBe(true);
    expect(isLargeEnough({ x: 0, y: 0, width: MIN_SIDE - 1, height: 200 })).toBe(false);
    expect(isLargeEnough({ x: 0, y: 0, width: 200, height: 0 })).toBe(false);
  });

  it("is everything for Enter", () => {
    expect(wholeOf({ width: 2560, height: 1600 })).toEqual({ x: 0, y: 0, width: 2560, height: 1600 });
  });
});

describe("where the picture is drawn on the veil", () => {
  it("fills a window of its own shape", () => {
    expect(fitWithin({ width: 2560, height: 1600 }, { width: 1280, height: 800 })).toEqual({ x: 0, y: 0, width: 1280, height: 800 });
  });

  it("keeps its proportions in a window of another shape, centred with bars", () => {
    expect(fitWithin({ width: 1920, height: 1080 }, { width: 1280, height: 1000 })).toEqual({ x: 0, y: 140, width: 1280, height: 720 });
    expect(fitWithin({ width: 1000, height: 2000 }, { width: 1000, height: 1000 })).toEqual({ x: 250, y: 0, width: 500, height: 1000 });
  });

  it("is nothing for an empty picture rather than a division by zero", () => {
    expect(fitWithin({ width: 0, height: 0 }, { width: 100, height: 100 })).toEqual({ x: 0, y: 0, width: 0, height: 0 });
  });

  it("keeps a drag inside the picture", () => {
    const shown = { x: 0, y: 140, width: 1280, height: 720 };
    expect(clampTo({ x: 50, y: 10 }, shown)).toEqual({ x: 50, y: 140 });
    expect(clampTo({ x: 2000, y: 2000 }, shown)).toEqual({ x: 1280, y: 860 });
    expect(clampTo({ x: 30, y: 300 }, shown)).toEqual({ x: 30, y: 300 });
  });
});

describe("the dragged area in the picture's pixels", () => {
  it("scales by the density and rounds to whole pixels", () => {
    const shown = { x: 0, y: 0, width: 1280, height: 800 };
    expect(inPicturePixels({ x: 10.3, y: 20, width: 100.4, height: 50 }, shown, { width: 2560, height: 1600 })).toEqual({ x: 21, y: 40, width: 201, height: 100 });
  });

  it("counts from where the picture is drawn, past its bars", () => {
    const shown = { x: 0, y: 140, width: 1280, height: 720 };
    expect(inPicturePixels({ x: 0, y: 140, width: 640, height: 360 }, shown, { width: 1920, height: 1080 })).toEqual({ x: 0, y: 0, width: 960, height: 540 });
  });

  it("never reaches outside the picture, and keeps at least one pixel", () => {
    const shown = { x: 0, y: 0, width: 100, height: 100 };
    const picture = { width: 100, height: 100 };
    expect(inPicturePixels({ x: 90, y: 90, width: 50, height: 50 }, shown, picture)).toEqual({ x: 90, y: 90, width: 10, height: 10 });
    expect(inPicturePixels({ x: -5, y: -5, width: 20, height: 20 }, shown, picture)).toEqual({ x: 0, y: 0, width: 20, height: 20 });
    expect(inPicturePixels({ x: 100, y: 100, width: 0, height: 0 }, shown, picture)).toEqual({ x: 99, y: 99, width: 1, height: 1 });
  });

  it("is the whole picture when nothing is shown", () => {
    expect(inPicturePixels({ x: 1, y: 1, width: 5, height: 5 }, { x: 0, y: 0, width: 0, height: 0 }, { width: 30, height: 20 })).toEqual({ x: 0, y: 0, width: 30, height: 20 });
  });
});

describe("the scale a capture is taken at", () => {
  it("is the screen's density, 1 when the browser gives none", () => {
    expect(captureScale({ width: 1280, height: 800 }, 2)).toBe(2);
    expect(captureScale({ width: 1280, height: 800 }, 0)).toBe(1);
    expect(captureScale({ width: 1280, height: 800 }, Number.NaN)).toBe(1);
  });

  it("is lowered so the picture holds at most 64 megapixels", () => {
    const view = { width: 7680, height: 4320 };
    const scale = captureScale(view, 2);
    expect(scale).toBeLessThan(2);
    expect(view.width * view.height * scale * scale).toBeCloseTo(MAX_PIXELS, -2);
  });
});

describe("a sticky element's offset in a capture", () => {
  it("is how far the page draws it from its place in the flow, written and read back", async () => {
    const { decodeOffset, encodeOffset, stickyOffset } = await import("../src/capture/sticky");
    const offset = stickyOffset({ x: 24, y: 85 }, { x: 24, y: -67 });
    expect(offset).toEqual({ x: 0, y: 152 });
    expect(decodeOffset(encodeOffset(offset))).toEqual(offset);
    expect(decodeOffset(encodeOffset({ x: -3.5, y: 0 }))).toEqual({ x: -3.5, y: 0 });
  });

  it("reads nothing from a mark it did not write", async () => {
    const { decodeOffset } = await import("../src/capture/sticky");
    for (const bad of [null, "", "1", "1,", ",2", "1,2,3", "a,b", "Infinity,0"]) expect(decodeOffset(bad)).toBeNull();
  });
});
