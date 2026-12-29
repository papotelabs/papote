// The Map views' logic (views/model.ts): the answers they check, the form they read, the image's arguments.

import { describe, expect, it } from "vitest";
import { coordinateText, imageArgs, mapSize, nameTooLong, parseCoordinate, placesRev, readForm, readPlaces, shortCoordinate, zoomBy } from "../views/model.ts";

const place = { id: "p_1", name: "Office", note: "", lat: 48.85, lon: 2.35 };

describe("readPlaces", () => {
  it("takes the backend's answer", () => {
    expect(readPlaces({ file: "f.json", places: [place] })).toEqual({ file: "f.json", places: [place] });
  });

  it("refuses another shape", () => {
    for (const bad of [null, [], { places: [] }, { file: "f", places: {} }, { file: "f", places: [{ ...place, lat: "48" }] }, { file: "f", places: [3] }]) {
      expect(readPlaces(bad)).toBeNull();
    }
  });
});

describe("parseCoordinate", () => {
  it("reads decimals with a point or a comma", () => {
    expect(parseCoordinate(" 48.8566 ")).toBe(48.8566);
    expect(parseCoordinate("-0,1276")).toBe(-0.1276);
    expect(parseCoordinate("+12")).toBe(12);
  });

  it("refuses what is not a plain number", () => {
    for (const bad of ["", "north", "1e3", "1.2.3", "48°", "Infinity"]) expect(parseCoordinate(bad)).toBeNull();
  });
});

describe("readForm", () => {
  const ok = { name: " Office ", note: " 3rd floor ", lat: "48.85", lon: "2.35" };

  it("trims and reads the fields", () => {
    expect(readForm(ok)).toEqual({ ok: true, fields: { name: "Office", note: "3rd floor", lat: 48.85, lon: 2.35 } });
  });

  it("says what is wrong with each wrong field, all at once", () => {
    expect(readForm({ ...ok, name: "  " })).toEqual({ ok: false, problems: { name: "formNoName" } });
    expect(readForm({ ...ok, name: "x".repeat(81) })).toEqual({ ok: false, problems: { name: "formNameLong" } });
    expect(readForm({ ...ok, lat: "x" })).toEqual({ ok: false, problems: { lat: "formBadLat" } });
    expect(readForm({ name: "", note: "x".repeat(501), lat: "95", lon: "-200" })).toEqual({
      ok: false, problems: { name: "formNoName", note: "formNoteLong", lat: "formBadLat", lon: "formBadLon" },
    });
  });

  it("counts characters as the backend does: trimmed, an emoji is one", () => {
    expect(nameTooLong(` ${"x".repeat(80)} `)).toBe(false);
    // Two UTF-16 units, one character.
    expect(nameTooLong("\u{1F5FA}".repeat(80))).toBe(false);
    expect(nameTooLong("\u{1F5FA}".repeat(81))).toBe(true);
    expect(readForm({ ...ok, note: "é".repeat(500) }).ok).toBe(true);
  });
});

describe("the map's size and arguments", () => {
  it("sizes the map by the size class", () => {
    expect(mapSize("compact")).toEqual({ width: 640, height: 640 });
    expect(mapSize("regular")).toEqual({ width: 1024, height: 640 });
    expect(mapSize("wide")).toEqual({ width: 1536, height: 864 });
    expect(mapSize(undefined)).toEqual({ width: 1024, height: 640 });
    // Within the backend's largest map (plugin.rs MAX_WIDTH, MAX_HEIGHT).
    for (const size of ["compact", "regular", "wide"]) {
      expect(mapSize(size).width).toBeLessThanOrEqual(1600);
      expect(mapSize(size).height).toBeLessThanOrEqual(1024);
    }
    expect(mapSize("compact", true)).toEqual({ width: 320, height: 192 });
    expect(mapSize("wide", true)).toEqual({ width: 512, height: 256 });
  });

  it("passes the camera and the options, and changes rev with the places", () => {
    const camera = { lat: 1, lon: 2, zoom: 3 };
    const box = { width: 512, height: 256 };
    const plain = imageArgs(camera, box, { places: "a" });
    expect(plain.args).toEqual({ lat: 1, lon: 2, zoom: 3, width: 512, height: 256 });
    const full = imageArgs(camera, box, { selected: "p_1", crosshair: true, labels: false, places: "a" });
    expect(full.args).toMatchObject({ selected: "p_1", crosshair: true, labels: false });
    expect(imageArgs(camera, box, { places: "b" }).rev).not.toBe(plain.rev);
    expect(placesRev([place])).toBe("p_1:48.85:2.35:Office");
  });

  it("zooms within range and writes coordinates with six decimals at most", () => {
    expect(zoomBy({ lat: 0, lon: 0, zoom: 19 }, 1).zoom).toBe(19);
    expect(zoomBy({ lat: 0, lon: 0, zoom: 0 }, -1).zoom).toBe(0);
    expect(zoomBy({ lat: 0, lon: 0, zoom: 4 }, 1).zoom).toBe(5);
    expect(coordinateText(48.856613456)).toBe("48.856613");
    expect(shortCoordinate(48.856613456)).toBe("48.8566");
    expect(shortCoordinate(-2)).toBe("-2");
  });
});
