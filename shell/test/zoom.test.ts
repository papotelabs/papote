// A drawing's zoom and pan (ui/lib/diagrams/zoom.ts): fit, centring, zoom around a point, the
// limits, and the drawing's own size. The gestures themselves are checked in the app.

import { describe, expect, it } from "vitest";
import { MAX_ZOOM, MIN_ZOOM, clampView, fitScale, fitView, naturalSize, panBy, zoomAt } from "../src/ui/lib/diagrams/zoom";

const content = { w: 1000, h: 500 };
const box = { w: 500, h: 250 };

describe("zoom", () => {
  it("fits to the box, never above the cap", () => {
    expect(fitScale(content, box, 1)).toBe(0.5);
    expect(fitScale({ w: 100, h: 50 }, box, 1)).toBe(1);
    expect(fitScale({ w: 100, h: 50 }, box, 4)).toBe(4);
    expect(fitScale(content, { w: 500, h: 0 }, 1)).toBe(0.5);
  });

  it("centres a smaller drawing and keeps a larger one from leaving its box", () => {
    expect(fitView({ w: 100, h: 50 }, box, 1)).toEqual({ scale: 1, x: 200, y: 100 });
    expect(clampView({ scale: 1, x: 100, y: 100 }, content, box)).toEqual({ scale: 1, x: 0, y: 0 });
    expect(clampView({ scale: 1, x: -9000, y: -9000 }, content, box)).toEqual({ scale: 1, x: -500, y: -250 });
  });

  it("zooms around a point, which stays under it", () => {
    const v = zoomAt({ scale: 1, x: -100, y: -50 }, 2, 200, 100, content, box);
    expect(v.scale).toBe(2);
    // Content point under (200, 100) before: (300, 150); after: x + 300*2 = 200.
    expect(v.x + 300 * v.scale).toBe(200);
    expect(v.y + 150 * v.scale).toBe(100);
  });

  it("holds the scale between 10% and 800%", () => {
    expect(zoomAt({ scale: 1, x: 0, y: 0 }, 1000, 0, 0, content, box).scale).toBe(MAX_ZOOM);
    expect(zoomAt({ scale: 1, x: 0, y: 0 }, 0.0001, 0, 0, content, box).scale).toBe(MIN_ZOOM);
  });

  it("pans within the edges", () => {
    expect(panBy({ scale: 1, x: 0, y: 0 }, -40, -40, content, box)).toEqual({ scale: 1, x: -40, y: -40 });
    expect(panBy({ scale: 1, x: 0, y: 0 }, 40, 40, content, box)).toEqual({ scale: 1, x: 0, y: 0 });
  });

  it("reads the drawing's own size from its viewBox, else its pixel width and height", () => {
    expect(naturalSize("0 0 640 480", "100%", null)).toEqual({ w: 640, h: 480 });
    expect(naturalSize("-8,-8, 300.5, 120", null, null)).toEqual({ w: 300.5, h: 120 });
    expect(naturalSize(null, "320px", "200")).toEqual({ w: 320, h: 200 });
    expect(naturalSize("0 0 0 0", "100%", "auto")).toBeNull();
  });
});
