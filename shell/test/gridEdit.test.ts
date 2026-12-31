// @vitest-environment jsdom
// An editable grid's gestures with the pointer and a finger (gridEdit.ts): a cell is moved by its
// handle and resized by its grip; the owner hears once, at a drop that changes something and fits.
// The grid is the stand-in of gridEditRig.ts; the keyboard is in gridEditKeys.test.ts.

import { describe, expect, it, vi } from "vitest";
import { HOLD_MS } from "../src/ui/lib/gridEdit";
import type { Spot } from "../src/ui/lib/gridGeometry";
import { at, down, env, over, rig, useGridEnv } from "./gridEditRig";

useGridEnv();

describe("a pointer move", () => {
  it("picks the cell up past the slop, follows the pointer, and tells the owner once at the drop", () => {
    const r = rig();
    const capture = vi.fn();
    r.handle.setPointerCapture = capture;
    down(r, at(2, 1));
    expect(r.edit.gesture()).toBeNull();
    over("pointermove", { x: 154, y: 25 });
    expect(r.edit.gesture()).toMatchObject({ key: "a", mode: "move", via: "pointer", spot: { column: 2, row: 1 } });
    expect(capture).toHaveBeenCalledWith(1);
    expect(r.edit.live()).toBe("Alpha picked up: column 2, row 1, 1 column wide.");
    over("pointermove", at(3, 2));
    expect(r.edit.gesture()).toMatchObject({ spot: { column: 3, row: 2 }, fits: true });
    expect(r.edit.live()).toBe("Alpha: column 3, row 2, 1 column wide.");
    expect(r.moves).toEqual([]);
    over("pointerup", at(3, 2));
    expect(r.moves).toEqual([["a", 3, 2]]);
    expect(r.edit.gesture()).toBeNull();
    expect(r.edit.live()).toBe("Alpha moved to column 3, row 2.");
  });

  it("keeps the grabbed corner under the pointer: a wide cell grabbed by its second column", () => {
    const r = rig({ cell: () => ({ spot: { column: 1, row: 1, columns: 2, rows: 1 }, label: "Alpha" }) });
    down(r, at(2, 1));
    over("pointermove", at(3, 1));
    expect(r.edit.gesture()?.spot).toMatchObject({ column: 2, columns: 2 });
    over("pointerup", at(3, 1));
    expect(r.moves).toEqual([["a", 2, 1]]);
  });

  it("does not begin below the slop, and a click that never moved tells no one", () => {
    const r = rig();
    down(r, at(2, 1));
    over("pointermove", { x: 150, y: 27 });
    expect(r.edit.gesture()).toBeNull();
    over("pointerup", at(2, 1));
    expect(r.moves).toEqual([]);
    expect(r.edit.live()).toBe("");
  });

  it("says nothing for a drop where it started", () => {
    const r = rig();
    down(r, at(2, 1));
    over("pointermove", at(3, 1));
    over("pointermove", at(2, 1));
    over("pointerup", at(2, 1));
    expect(r.moves).toEqual([]);
    expect(r.edit.live()).toBe("Move cancelled. Alpha stays at column 2, row 1.");
  });

  it("refuses a drop outside the grid, saying why, and the owner hears nothing", () => {
    const r = rig();
    down(r, at(2, 1));
    over("pointermove", { x: 350, y: 25 });
    expect(r.edit.gesture()).toMatchObject({ fits: false, spot: { column: 4 } });
    expect(r.edit.live()).toBe("Alpha: column 4, row 1, 1 column wide: outside the grid, cannot drop here.");
    over("pointerup", { x: 350, y: 25 });
    expect(r.moves).toEqual([]);
    expect(r.edit.live()).toBe("Move cancelled. Alpha stays at column 2, row 1.");
  });

  it("measures rows past the last drawn one, and a grid with none as 96px rows", () => {
    env.rows = "none";
    const r = rig();
    down(r, at(2, 1));
    over("pointermove", { x: 150, y: 100 });
    expect(r.edit.gesture()?.spot.row).toBe(2);
    over("pointerup", { x: 150, y: 100 });
    expect(r.moves).toEqual([["a", 2, 2]]);
  });

  it("reads the start corner at the right edge in a right-to-left page", () => {
    const r = rig({}, { column: 1, row: 1, columns: 1, rows: 1 }, "move", "rtl");
    down(r, { x: 250, y: 25 });
    over("pointermove", { x: 150, y: 25 });
    expect(r.edit.gesture()?.spot.column).toBe(2);
    over("pointerup", { x: 150, y: 25 });
    expect(r.moves).toEqual([["a", 2, 1]]);
  });

  it("is ended without a drop by Escape, which is taken, and by pointercancel", () => {
    const r = rig();
    down(r, at(2, 1));
    over("pointermove", at(3, 1));
    const esc = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    document.body.dispatchEvent(esc);
    expect(esc.defaultPrevented).toBe(true);
    expect(r.edit.gesture()).toBeNull();
    over("pointerup", at(3, 1));
    expect(r.moves).toEqual([]);
    down(r, at(2, 1));
    over("pointermove", at(3, 1));
    over("pointercancel", at(3, 1));
    expect(r.edit.gesture()).toBeNull();
    expect(r.edit.live()).toContain("Move cancelled");
  });

  it("leaves Escape alone when nothing is picked up yet", () => {
    const r = rig();
    down(r, at(2, 1));
    const esc = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    document.body.dispatchEvent(esc);
    expect(esc.defaultPrevented).toBe(false);
    over("pointerup", at(2, 1));
  });

  it("ignores another pointer's events", () => {
    const r = rig();
    down(r, { ...at(2, 1), id: 1 });
    over("pointermove", { ...at(3, 1), id: 2 });
    expect(r.edit.gesture()).toBeNull();
    over("pointermove", at(3, 1));
    over("pointerup", { ...at(3, 1), id: 2 });
    over("pointercancel", { ...at(3, 1), id: 2 });
    expect(r.edit.gesture()).not.toBeNull();
    over("pointerup", at(3, 1));
    expect(r.moves).toEqual([["a", 3, 1]]);
  });

  it("does not start for another button, when not enabled, or for a cell with no place", () => {
    const other = rig();
    down(other, { ...at(2, 1), button: 2 });
    over("pointermove", at(3, 1));
    expect(other.edit.gesture()).toBeNull();
    const off = rig({ enabled: () => false });
    down(off, at(2, 1));
    over("pointermove", at(3, 1));
    expect(off.edit.gesture()).toBeNull();
    const none = rig({ cell: () => null });
    down(none, at(2, 1));
    over("pointermove", at(3, 1));
    expect(none.edit.gesture()).toBeNull();
    expect(none.edit.live()).toBe("");
  });

  it("takes a second press for nothing while the first gesture lasts", () => {
    const r = rig();
    down(r, at(2, 1));
    down(r, at(1, 1));
    over("pointermove", at(3, 1));
    over("pointerup", at(3, 1));
    expect(r.moves).toEqual([["a", 3, 1]]);
  });

  it("is dropped with its listeners when the owner goes away", () => {
    const r = rig();
    down(r, at(2, 1));
    over("pointermove", at(3, 1));
    r.dispose();
    over("pointermove", at(3, 2));
    over("pointerup", at(3, 2));
    expect(r.moves).toEqual([]);
  });

  it("survives a pointer that cannot be captured or released", () => {
    const r = rig();
    r.handle.setPointerCapture = () => { throw new Error("gone"); };
    r.handle.releasePointerCapture = () => { throw new Error("not captured"); };
    down(r, at(2, 1));
    over("pointermove", at(3, 1));
    over("pointerup", at(3, 1));
    expect(r.moves).toEqual([["a", 3, 1]]);
  });

  it("names a cell by its key when the owner has no name for it any more", () => {
    let known = true;
    const r = rig({ cell: (k) => (known && k === "a" ? { spot: { column: 2, row: 1, columns: 1, rows: 1 }, label: "Alpha" } : null) });
    down(r, at(2, 1));
    over("pointermove", at(3, 1));
    known = false;
    over("pointermove", at(1, 1));
    expect(r.edit.live()).toBe("a: column 1, row 1, 1 column wide.");
    over("pointerup", at(1, 1));
  });
});

describe("a pointer resize", () => {
  const grip = (spot: Spot) => rig({}, spot, "resize");

  it("sizes the cell from its far corner and tells the owner the columns and rows", () => {
    const r = grip({ column: 2, row: 1, columns: 1, rows: 1 });
    down(r, at(2, 1));
    over("pointermove", at(3, 3));
    expect(r.edit.gesture()).toMatchObject({ mode: "resize", spot: { columns: 2, rows: 3 }, fits: true });
    expect(r.edit.live()).toBe("Alpha: 2 columns wide, 3 rows high.");
    over("pointerup", at(3, 3));
    expect(r.resizes).toEqual([["a", 2, 3]]);
    expect(r.edit.live()).toBe("Alpha resized to 2 columns wide, 3 rows high.");
  });

  it("starts with the cell's own size in words", () => {
    const r = grip({ column: 1, row: 1, columns: 2, rows: 1 });
    down(r, at(2, 1));
    over("pointermove", at(3, 1));
    expect(r.edit.live()).toBe("Alpha: 3 columns wide, 1 row high.");
  });

  it("keeps a cell that fits its content fitting while it keeps one row, and gives it up otherwise", () => {
    const r = grip({ column: 1, row: 1, columns: 1, rows: 1, fit: true });
    down(r, at(1, 1));
    over("pointermove", at(2, 1));
    over("pointerup", at(2, 1));
    expect(r.resizes).toEqual([["a", 2, "fit"]]);
    const taller = grip({ column: 1, row: 1, columns: 1, rows: 1, fit: true });
    down(taller, at(1, 1));
    over("pointermove", at(1, 2));
    over("pointerup", at(1, 2));
    expect(taller.resizes).toEqual([["a", 1, 2]]);
  });

  it("refuses a size past the grid, saying it is too large", () => {
    const r = grip({ column: 2, row: 1, columns: 1, rows: 1 });
    down(r, at(2, 1));
    over("pointermove", { x: 350, y: 25 });
    expect(r.edit.live()).toBe("Alpha: 3 columns wide, 1 row high: too large, cannot drop here.");
    over("pointerup", { x: 350, y: 25 });
    expect(r.resizes).toEqual([]);
    expect(r.edit.live()).toBe("Resize cancelled. Alpha stays 1 column wide, 1 row high.");
  });

  it("is cancelled with `fit` named when the cell fits its content", () => {
    const r = grip({ column: 1, row: 1, columns: 1, rows: 1, fit: true });
    down(r, at(1, 1));
    over("pointermove", at(2, 2));
    over("pointercancel", at(2, 2));
    expect(r.edit.live()).toBe("Resize cancelled. Alpha stays 1 column wide, fits its content high.");
  });
});

describe("a finger", () => {
  it("picks the cell up by holding still, then follows", () => {
    vi.useFakeTimers();
    const r = rig();
    down(r, { ...at(2, 1), touch: true });
    over("pointermove", { x: 152, y: 25, touch: true });
    expect(r.edit.gesture()).toBeNull();
    vi.advanceTimersByTime(HOLD_MS);
    expect(r.edit.gesture()).toMatchObject({ via: "pointer", spot: { column: 2 } });
    over("pointermove", { ...at(3, 2), touch: true });
    over("pointerup", { ...at(3, 2), touch: true });
    expect(r.moves).toEqual([["a", 3, 2]]);
  });

  it("is a swipe when it wanders before the hold: nothing is picked up, even later", () => {
    vi.useFakeTimers();
    const r = rig();
    down(r, { ...at(2, 1), touch: true });
    over("pointermove", { x: 150, y: 60, touch: true });
    vi.advanceTimersByTime(HOLD_MS * 2);
    expect(r.edit.gesture()).toBeNull();
    expect(r.moves).toEqual([]);
  });

  it("is lifted before the hold: no gesture", () => {
    vi.useFakeTimers();
    const r = rig();
    down(r, { ...at(2, 1), touch: true });
    over("pointerup", { ...at(2, 1), touch: true });
    vi.advanceTimersByTime(HOLD_MS * 2);
    expect(r.edit.gesture()).toBeNull();
  });

  it("keeps the page from scrolling once the drag has begun, and not before", () => {
    vi.useFakeTimers();
    const r = rig();
    const before = new Event("touchmove", { cancelable: true });
    r.handle.dispatchEvent(before);
    expect(before.defaultPrevented).toBe(false);
    down(r, { ...at(2, 1), touch: true });
    vi.advanceTimersByTime(HOLD_MS);
    const during = new Event("touchmove", { cancelable: true });
    r.handle.dispatchEvent(during);
    expect(during.defaultPrevented).toBe(true);
  });
});
