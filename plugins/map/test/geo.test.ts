// The views' Web Mercator (views/geo.ts): panning and framing the places.

import { describe, expect, it } from "vitest";
import { MAX_LAT, clampZoom, frame, pan, panStep, pinAt, pointAt, project, wrapLon, zoomAround } from "../views/geo.ts";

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

  it("steps east or west by half the map, at most a quarter of the world", () => {
    // From zoom 3 on, a 1024-pixel map's half (512) is a quarter of the world or less.
    expect(panStep(3, 1024)).toBe(512);
    expect(panStep(12, 1024)).toBe(512);
    expect(panStep(2, 1024)).toBe(256);
    expect(panStep(1, 1024)).toBe(128);
    expect(panStep(0, 1024)).toBe(64);
    expect(panStep(3, 1536)).toBe(512);
    expect(panStep(4, 640)).toBe(320);
    // Every step moves, the way asked: 90° at the most.
    for (let zoom = 0; zoom <= 19; zoom += 1) {
      const east = pan({ lat: 0, lon: 0, zoom }, panStep(zoom, 1536), 0).lon;
      expect(east).toBeGreaterThan(0);
      expect(east).toBeLessThanOrEqual(90);
      expect(pan({ lat: 0, lon: 0, zoom }, -panStep(zoom, 1536), 0).lon).toBeCloseTo(-east, 5);
    }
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

  const box = { width: 512, height: 256 };

  it("reads the place under a point of the map, and back", () => {
    const camera = { lat: 0, lon: 0, zoom: 1 };
    expect(pointAt(camera, box, 256, 128)).toEqual({ lat: 0, lon: 0 });
    expect(pointAt(camera, box, 384, 128)).toEqual({ lat: 0, lon: 90 });
    expect(project(camera, box, 0, 90)).toEqual({ x: 384, y: 128 });
    const there = pointAt({ lat: 48, lon: 2, zoom: 9 }, box, 40, 200);
    const back = project({ lat: 48, lon: 2, zoom: 9 }, box, there.lat, there.lon);
    expect(back.x).toBeCloseTo(40, 1);
    expect(back.y).toBeCloseTo(200, 1);
  });

  it("projects across the antimeridian to the copy nearest the centre", () => {
    const camera = { lat: 0, lon: 170, zoom: 2 };
    // 20° east of the centre, not 340° west: 1024 × 20 / 360 pixels to the right.
    expect(project(camera, box, 0, -170).x).toBeCloseTo(256 + (1024 * 20) / 360, 6);
    expect(project({ lat: 0, lon: -170, zoom: 2 }, box, 0, 170).x).toBeCloseTo(256 - (1024 * 20) / 360, 6);
  });

  it("zooms around a point, keeping the place under it", () => {
    const camera = { lat: 45, lon: 5, zoom: 6 };
    const under = pointAt(camera, box, 100, 50);
    const zoomed = zoomAround(camera, box, 100, 50, 1);
    expect(zoomed.zoom).toBe(7);
    expect(pointAt(zoomed, box, 100, 50).lat).toBeCloseTo(under.lat, 4);
    expect(pointAt(zoomed, box, 100, 50).lon).toBeCloseTo(under.lon, 4);
    expect(zoomAround({ ...camera, zoom: 19 }, box, 100, 50, 1)).toEqual({ ...camera, zoom: 19 });
    expect(zoomAround({ ...camera, zoom: 0 }, box, 100, 50, -1)).toEqual({ ...camera, zoom: 0 });
  });

  it("finds the pin nearest a point, within reach", () => {
    const camera = { lat: 0, lon: 0, zoom: 1 };
    const a = { id: "a", lat: 0, lon: 0 };
    const b = { id: "b", lat: 0, lon: 5 };
    expect(pinAt([a, b], camera, box, 258, 128, 14)?.id).toBe("a");
    expect(pinAt([a, b], camera, box, 264, 128, 14)?.id).toBe("b");
    expect(pinAt([a, b], camera, box, 300, 128, 14)).toBeNull();
    expect(pinAt([], camera, box, 256, 128, 14)).toBeNull();
  });
});
