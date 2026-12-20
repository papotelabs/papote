// The views' Web Mercator (views/geo.ts): panning and framing the places.

import { describe, expect, it } from "vitest";
import { MAX_LAT, clampZoom, frame, pan, wrapLon } from "../views/geo.ts";

describe("geo", () => {
  it("wraps longitudes into -180 to 180", () => {
    expect(wrapLon(190)).toBe(-170);
    expect(wrapLon(-190)).toBe(170);
    expect(wrapLon(180)).toBe(180);
    expect(wrapLon(-180)).toBe(-180);
    expect(wrapLon(12.5)).toBe(12.5);
  });

  it("keeps the zoom within the tiles' range", () => {
    expect(clampZoom(-3)).toBe(0);
    expect(clampZoom(25)).toBe(19);
    expect(clampZoom(4.6)).toBe(5);
  });

  it("pans by pixels: east and south positive, the zoom kept", () => {
    const start = { lat: 0, lon: 0, zoom: 1 };
    // At zoom 1 the world is 512 pixels: 128 pixels is 90 degrees.
    expect(pan(start, 128, 0)).toEqual({ lat: 0, lon: 90, zoom: 1 });
    expect(pan(start, -128, 0).lon).toBe(-90);
    expect(pan(start, 0, 100).lat).toBeLessThan(0);
    expect(pan(start, 0, -100).lat).toBeGreaterThan(0);
  });

  it("wraps across the antimeridian and stops at the poles", () => {
    expect(pan({ lat: 0, lon: 170, zoom: 1 }, 128, 0).lon).toBe(-100);
    expect(pan({ lat: 80, lon: 0, zoom: 1 }, 0, -10000).lat).toBeCloseTo(MAX_LAT, 5);
    expect(pan({ lat: -80, lon: 0, zoom: 1 }, 0, 10000).lat).toBeCloseTo(-MAX_LAT, 5);
  });

  it("frames the places, or falls back when there is none", () => {
    const fallback = { lat: 1, lon: 2, zoom: 3 };
    expect(frame([], 512, 256, fallback)).toBe(fallback);
    expect(frame([{ lat: 48.85, lon: 2.35 }], 512, 256, fallback)).toEqual({ lat: 48.85, lon: 2.35, zoom: 13 });
    expect(frame([{ lat: 5, lon: 5 }, { lat: 5, lon: 5 }], 512, 256, fallback).zoom).toBe(13);
    const paris = { lat: 48.8566, lon: 2.3522 };
    const london = { lat: 51.5072, lon: -0.1276 };
    const both = frame([paris, london], 512, 256, fallback);
    expect(both.lon).toBeCloseTo(1.1123, 3);
    expect(both.lat).toBeGreaterThan(48.8566);
    expect(both.lat).toBeLessThan(51.5072);
    expect(both.zoom).toBe(6);
    const world = frame([{ lat: 70, lon: -170 }, { lat: -70, lon: 170 }], 512, 256, fallback);
    expect(world.zoom).toBe(0);
  });
});
