// @vitest-environment jsdom
// Bringing Settings' current entry into view (ui/settings/reveal.ts): inside its own scroll box
// only, the least that shows it, and the page's column found for the page's scroll to top.

import { afterEach, describe, expect, it } from "vitest";
import { nearest, revealCurrent, revealIn, scrollerOf } from "../src/ui/settings/reveal";

afterEach(() => { document.body.innerHTML = ""; });

/** `el` laid out at these client coordinates, its scroll offsets plain numbers jsdom keeps. */
function place(el: Element, top: number, bottom: number, left = 0, right = 100): void {
  el.getBoundingClientRect = () => ({ top, bottom, left, right, x: left, y: top, width: right - left, height: bottom - top, toJSON: () => ({}) });
  Object.defineProperty(el, "scrollTop", { value: 0, writable: true });
  Object.defineProperty(el, "scrollLeft", { value: 0, writable: true });
}

describe("nearest", () => {
  it("moves nothing for what shows, else the least, its start first when it is longer", () => {
    expect(nearest(10, 20, 0, 100)).toBe(0);
    expect(nearest(-30, -10, 0, 100)).toBe(-30);
    expect(nearest(110, 130, 0, 100)).toBe(30);
    expect(nearest(50, 300, 0, 100)).toBe(50);
  });
});

describe("revealIn and revealCurrent", () => {
  it("scrolls the box alone, both ways", () => {
    const box = document.createElement("div");
    const el = document.createElement("a");
    box.append(el);
    place(box, 0, 100, 0, 200);
    place(el, 150, 180, 250, 300);
    revealIn(box, el);
    expect([box.scrollTop, box.scrollLeft]).toEqual([80, 100]);
  });

  it("brings the box's padding beside the entry into view too, so its end is not cut", () => {
    const box = document.createElement("div");
    box.style.padding = "4px";
    const el = document.createElement("a");
    box.append(el);
    document.body.append(box);
    place(box, 0, 100, 0, 200);
    place(el, 10, 50, 150, 230);
    revealIn(box, el);
    expect([box.scrollTop, box.scrollLeft]).toEqual([0, 34]);
  });

  it("shows each marked entry in its row, then in the list", () => {
    const nav = document.createElement("nav");
    const row = document.createElement("div");
    const here = document.createElement("a");
    here.setAttribute("aria-current", "page");
    const other = document.createElement("a");
    row.append(other, here);
    nav.append(row);
    place(nav, 0, 400);
    place(row, 300, 340, 0, 300);
    place(here, 300, 340, 320, 400);
    place(other, 0, 0);
    revealCurrent(nav);
    expect(row.scrollLeft).toBe(100);
    expect(nav.scrollTop).toBe(0);
    expect(other.scrollLeft).toBe(0);
  });
});

describe("scrollerOf", () => {
  it("finds the nearest box that scrolls up and down", () => {
    const column = document.createElement("div");
    column.style.overflowY = "auto";
    const main = document.createElement("main");
    const inner = document.createElement("div");
    column.append(main);
    main.append(inner);
    document.body.append(column);
    expect(scrollerOf(inner)).toBe(column);
    expect(scrollerOf(column)).toBeNull();
  });
});
