// @vitest-environment jsdom
// `ui-image`'s pointer (ui/plugins/imagePointer.ts): points in the image's own pixels whatever size it
// is drawn at, a click, a drag (throttled, then its end, which no click follows), a wheel step
// (throttled), and nothing at all for a view that does not listen.

import { describe, expect, it } from "vitest";
import { ImagePointer, imagePoint, imageScale, wirePointer, type ImageGeometry, type PointerLike } from "../src/ui/plugins/imagePointer";

/** A 1000×500 image drawn at half its size, at 100, 50 on the page. */
const HALF: ImageGeometry = { box: { left: 100, top: 50, width: 500, height: 250 }, natural: { width: 1000, height: 500 } };

const ptr = (clientX: number, clientY: number, more: Partial<PointerLike> = {}): PointerLike => ({
  clientX, clientY, button: 0, pointerId: 1, shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, ...more,
});
const NO_KEYS = { shift: false, ctrl: false, alt: false, meta: false };

function setup(listened: string[], geometry: ImageGeometry | null = HALF) {
  const sent: [string, Record<string, unknown>][] = [];
  let clock = 1000;
  const pointer = new ImagePointer(
    { listens: (n) => listened.includes(n), emit: (n, p) => { sent.push([n, p]); } },
    () => geometry,
    () => clock,
  );
  return { pointer, sent, tick: (ms: number) => { clock += ms; } };
}

describe("a point on the image", () => {
  it("is in the image's own pixels, kept within it", () => {
    expect(imagePoint(HALF, 100, 50)).toEqual({ x: 0, y: 0 });
    expect(imagePoint(HALF, 350, 175)).toEqual({ x: 500, y: 250 });
    expect(imagePoint(HALF, 0, 9999)).toEqual({ x: 0, y: 500 });
    expect(imagePoint(HALF, 100.333, 50)).toEqual({ x: 0.67, y: 0 });
    expect(imageScale(HALF)).toBe(2);
  });

  it("allows for the room around an image fitted into a box of another shape", () => {
    // A 100×100 image in a 300×100 box: drawn 100×100, centred, 100 px of room each side.
    const g: ImageGeometry = { box: { left: 0, top: 0, width: 300, height: 100 }, natural: { width: 100, height: 100 } };
    expect(imagePoint(g, 150, 50)).toEqual({ x: 50, y: 50 });
    expect(imagePoint(g, 10, 50)).toEqual({ x: 0, y: 50 });
  });

  it("is none before the image has a size", () => {
    const none: ImageGeometry = { box: { left: 0, top: 0, width: 0, height: 0 }, natural: { width: 10, height: 10 } };
    expect(imagePoint(none, 1, 1)).toBeNull();
    expect(imageScale(none)).toBe(1);
  });
});

describe("a click", () => {
  it("is a press let go in place, with its button and keys", () => {
    const { pointer, sent } = setup(["click"]);
    expect(pointer.down(ptr(200, 100, { button: 2 }))).toBe(true);
    pointer.move(ptr(201, 101, { button: 2 }));
    pointer.up(ptr(201, 101, { button: 2, shiftKey: true }));
    expect(sent).toEqual([["click", { x: 202, y: 102, button: 2, ...NO_KEYS, shift: true }]]);
  });

  it("is the main button let go in place too, for a view that also listens to drags", () => {
    const { pointer, sent } = setup(["click", "drag", "dragend"]);
    pointer.down(ptr(200, 100));
    pointer.move(ptr(202, 102));
    pointer.up(ptr(202, 102));
    expect(sent).toEqual([["click", { x: 204, y: 104, button: 0, ...NO_KEYS }]]);
  });

  it("is not a press that moved past the threshold, even one that came back or was let go far with no move", () => {
    const { pointer, sent } = setup(["click"]);
    pointer.down(ptr(200, 100));
    pointer.move(ptr(210, 100));
    pointer.move(ptr(200, 100));
    pointer.up(ptr(200, 100));
    expect(sent).toEqual([]);
    pointer.down(ptr(200, 100, { button: 2 }));
    pointer.up(ptr(300, 100, { button: 2 }));
    expect(sent).toEqual([]);
    // The next press starts afresh.
    pointer.down(ptr(200, 100));
    pointer.up(ptr(200, 100));
    expect(sent.map(([n]) => n)).toEqual(["click"]);
  });

  it("is not taken when the view listens to none of the pointer's events", () => {
    const { pointer, sent } = setup(["load"]);
    expect(pointer.active()).toBe(false);
    expect(pointer.down(ptr(200, 100))).toBe(false);
    pointer.up(ptr(200, 100));
    expect(sent).toEqual([]);
  });

  it("hears only the pointer that pressed, and nothing before the image has a size", () => {
    const { pointer, sent } = setup(["click"], null);
    pointer.down(ptr(200, 100));
    expect(pointer.down(ptr(200, 100, { pointerId: 2 }))).toBe(false);
    pointer.up(ptr(200, 100, { pointerId: 2 }));
    pointer.up(ptr(200, 100));
    expect(sent).toEqual([]);
  });
});

describe("a drag", () => {
  it("starts past the threshold, sends moves at most every 50 ms, then its end, and no click", () => {
    const { pointer, sent, tick } = setup(["click", "drag", "dragend"]);
    pointer.down(ptr(200, 100));
    pointer.move(ptr(202, 100));
    expect(pointer.dragging()).toBe(false);
    pointer.move(ptr(210, 100));
    expect(pointer.dragging()).toBe(true);
    tick(10);
    pointer.move(ptr(220, 100));
    tick(50);
    pointer.move(ptr(230, 90, { ctrlKey: true }));
    pointer.up(ptr(240, 80));
    expect(sent).toEqual([
      ["drag", { x: 220, y: 100, dx: 20, dy: 0, ...NO_KEYS }],
      ["drag", { x: 260, y: 80, dx: 60, dy: -20, ...NO_KEYS, ctrl: true }],
      ["dragend", { x: 280, y: 60, dx: 80, dy: -40, ...NO_KEYS }],
    ]);
    expect(pointer.dragging()).toBe(false);
  });

  it("is only the main button's, and only for a view that listens to it; the press that moved is no click either", () => {
    const middle = setup(["click", "drag"]);
    middle.pointer.down(ptr(200, 100, { button: 1 }));
    middle.pointer.move(ptr(300, 100, { button: 1 }));
    expect(middle.pointer.dragging()).toBe(false);
    middle.pointer.up(ptr(300, 100, { button: 1 }));
    expect(middle.sent).toEqual([]);

    const clickOnly = setup(["click"]);
    expect(clickOnly.pointer.draggable()).toBe(false);
    clickOnly.pointer.down(ptr(200, 100));
    clickOnly.pointer.move(ptr(300, 100));
    expect(clickOnly.pointer.dragging()).toBe(false);
    clickOnly.pointer.up(ptr(300, 100));
    expect(clickOnly.sent).toEqual([]);
  });

  it("ends where it was when the browser takes the pointer; a press it takes sends nothing", () => {
    const { pointer, sent } = setup(["dragend"]);
    pointer.down(ptr(200, 100));
    pointer.move(ptr(250, 100));
    pointer.cancel(ptr(250, 100, { pointerId: 9 }));
    pointer.cancel(ptr(250, 100));
    expect(sent).toEqual([["dragend", { x: 300, y: 100, dx: 100, dy: 0, ...NO_KEYS }]]);
    pointer.down(ptr(200, 100));
    pointer.cancel(ptr(200, 100));
    pointer.drop();
    expect(sent).toHaveLength(1);
  });
});

describe("the wheel", () => {
  it("sends a step's direction and point at most every 100 ms, and takes the wheel from the page", () => {
    const { pointer, sent, tick } = setup(["wheel"]);
    const w = (deltaY: number) => ({ ...ptr(350, 175), deltaY });
    expect(pointer.wheel(w(-3))).toBe(true);
    tick(40);
    expect(pointer.wheel(w(-3))).toBe(true);
    tick(100);
    expect(pointer.wheel(w(120))).toBe(true);
    expect(pointer.wheel(w(0))).toBe(true);
    expect(sent).toEqual([
      ["wheel", { x: 500, y: 250, deltaY: -1, ...NO_KEYS }],
      ["wheel", { x: 500, y: 250, deltaY: 1, ...NO_KEYS }],
    ]);
  });

  it("is left to the page for a view that does not listen", () => {
    const { pointer, sent } = setup(["click"]);
    expect(pointer.wheel({ ...ptr(1, 1), deltaY: 5 })).toBe(false);
    expect(sent).toEqual([]);
  });
});

describe("wired to an element", () => {
  const fire = (el: HTMLElement, type: string, x: number, y: number, more: Record<string, unknown> = {}) => {
    const e = new MouseEvent(type, { clientX: x, clientY: y, button: 0, bubbles: true, cancelable: true });
    for (const [k, v] of Object.entries({ pointerId: 1, ...more })) Object.defineProperty(e, k, { value: v });
    el.dispatchEvent(e);
    return e;
  };

  it("feeds its pointer and wheel, follows the drag, and lets go when unhooked", () => {
    const { pointer, sent } = setup(["click", "drag", "dragend", "wheel"]);
    const el = document.createElement("img");
    const drags: boolean[] = [];
    const unhook = wirePointer(el, pointer, (on) => { drags.push(on); });
    expect(fire(el, "pointerdown", 200, 100).defaultPrevented).toBe(true);
    fire(el, "pointermove", 260, 100);
    fire(el, "pointerup", 260, 100);
    fire(el, "pointerdown", 200, 100);
    fire(el, "pointercancel", 200, 100);
    const wheel = new WheelEvent("wheel", { deltaY: -1, clientX: 350, clientY: 175, cancelable: true });
    el.dispatchEvent(wheel);
    expect(wheel.defaultPrevented).toBe(true);
    expect(sent.map(([n]) => n)).toEqual(["drag", "dragend", "wheel"]);
    expect(drags).toEqual([true, false, false]);

    unhook();
    fire(el, "pointerdown", 200, 100);
    fire(el, "pointerup", 200, 100);
    expect(sent).toHaveLength(3);
  });

  it("tells the drag over when unhooked in the middle of one", () => {
    const { pointer, sent } = setup(["drag", "dragend"]);
    const el = document.createElement("img");
    const drags: boolean[] = [];
    const unhook = wirePointer(el, pointer, (on) => { drags.push(on); });
    fire(el, "pointerdown", 200, 100);
    fire(el, "pointermove", 260, 100);
    expect(drags).toEqual([true]);
    unhook();
    expect(drags).toEqual([true, false]);
    expect(pointer.dragging()).toBe(false);
    expect(sent.map(([n]) => n)).toEqual(["drag"]);
  });
});
