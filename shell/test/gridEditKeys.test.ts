// @vitest-environment jsdom
// An editable grid's gestures with the keyboard (gridEdit.ts): Space or Enter picks the handle or
// the grip up, the arrows step by one cell, Space or Enter drops, Escape or a blur cancels, and focus
// is given back after a drop that the view redraws. The grid is the stand-in of gridEditRig.ts.

import { describe, expect, it, vi } from "vitest";
import { at, down, key, over, rig, useGridEnv } from "./gridEditRig";

useGridEnv();

describe("the keyboard", () => {
  it("picks up with Space or Enter, steps with the arrows and drops with Space", () => {
    const r = rig();
    expect(key(r.handle, "x").defaultPrevented).toBe(false);
    expect(key(r.handle, "Enter").defaultPrevented).toBe(true);
    expect(r.edit.gesture()).toMatchObject({ via: "key", mode: "move" });
    expect(r.edit.live()).toBe("Alpha picked up: column 2, row 1, 1 column wide.");
    expect(key(r.handle, "ArrowRight").defaultPrevented).toBe(true);
    key(r.handle, "ArrowDown");
    expect(r.edit.live()).toBe("Alpha: column 3, row 2, 1 column wide.");
    key(r.handle, "ArrowRight");
    expect(r.edit.gesture()?.spot.column).toBe(3);
    key(r.handle, "ArrowLeft");
    key(r.handle, "ArrowUp");
    expect(r.edit.gesture()?.spot).toMatchObject({ column: 2, row: 1 });
    key(r.handle, "ArrowRight");
    expect(key(r.handle, " ").defaultPrevented).toBe(true);
    expect(r.moves).toEqual([["a", 3, 1]]);
    expect(r.edit.gesture()).toBeNull();
    expect(r.edit.live()).toBe("Alpha moved to column 3, row 1.");
  });

  it("leaves other keys alone while picked up", () => {
    const r = rig();
    key(r.handle, " ");
    expect(key(r.handle, "a").defaultPrevented).toBe(false);
    expect(key(r.handle, "Tab").defaultPrevented).toBe(false);
    expect(r.edit.gesture()).not.toBeNull();
  });

  it("is cancelled by Escape, and by the handle losing the focus", () => {
    const r = rig();
    key(r.handle, "Enter");
    key(r.handle, "ArrowRight");
    expect(key(r.handle, "Escape").defaultPrevented).toBe(true);
    expect(r.moves).toEqual([]);
    expect(r.edit.live()).toBe("Move cancelled. Alpha stays at column 2, row 1.");
    key(r.handle, "Enter");
    r.handle.dispatchEvent(new FocusEvent("blur"));
    expect(r.edit.gesture()).toBeNull();
    expect(r.edit.live()).toContain("Move cancelled");
  });

  it("does not let another handle's blur or keys end a gesture that is not its own", () => {
    const r = rig();
    const grip = r.edit.handlers("a", "resize");
    const other = r.edit.handlers("b", "move");
    key(r.handle, "Enter");
    grip.onBlur();
    other.onBlur();
    other.onKeyDown(new KeyboardEvent("keydown", { key: "ArrowRight" }));
    grip.onKeyDown(new KeyboardEvent("keydown", { key: "Escape" }));
    expect(r.edit.gesture()).toMatchObject({ key: "a", mode: "move" });
    r.edit.handlers("a", "move").onBlur();
    expect(r.edit.gesture()).toBeNull();
  });

  it("is not ended by the handle's blur when the pointer holds the gesture", () => {
    const r = rig();
    down(r, at(2, 1));
    over("pointermove", at(3, 1));
    r.handle.dispatchEvent(new FocusEvent("blur"));
    expect(r.edit.gesture()).not.toBeNull();
    over("pointerup", at(3, 1));
    expect(r.moves).toEqual([["a", 3, 1]]);
  });

  it("does not take the arrows of a handle while the pointer holds the gesture", () => {
    const r = rig();
    down(r, at(2, 1));
    over("pointermove", at(3, 1));
    expect(key(r.handle, "ArrowDown").defaultPrevented).toBe(false);
    expect(r.edit.gesture()?.spot.row).toBe(1);
    over("pointerup", at(3, 1));
  });

  it("ignores a key combined with Alt, Ctrl or Meta, and one already handled", () => {
    const r = rig();
    for (const mod of ["altKey", "ctrlKey", "metaKey"]) key(r.handle, "Enter", { [mod]: true });
    expect(r.edit.gesture()).toBeNull();
    r.handle.addEventListener("keydown", (e) => { e.preventDefault(); }, { capture: true });
    key(r.handle, "Enter");
    expect(r.edit.gesture()).toBeNull();
  });

  it("does not pick up when not enabled or the cell has no place", () => {
    const off = rig({ enabled: () => false });
    expect(key(off.handle, "Enter").defaultPrevented).toBe(false);
    const none = rig({ cell: () => null });
    expect(key(none.handle, " ").defaultPrevented).toBe(false);
    expect(none.edit.gesture()).toBeNull();
  });

  it("swaps left and right in a right-to-left page, and holds at the grid's edges", () => {
    const r = rig({}, { column: 2, row: 1, columns: 1, rows: 1 }, "move", "rtl");
    key(r.handle, "Enter");
    key(r.handle, "ArrowLeft");
    expect(r.edit.gesture()?.spot.column).toBe(3);
    key(r.handle, "ArrowLeft");
    expect(r.edit.gesture()?.spot.column).toBe(3);
    key(r.handle, "ArrowRight");
    key(r.handle, "ArrowRight");
    key(r.handle, "ArrowRight");
    key(r.handle, "ArrowUp");
    expect(r.edit.gesture()?.spot).toMatchObject({ column: 1, row: 1 });
  });

  it("resizes with the arrows, kept inside the grid, and tells the owner the size", () => {
    const r = rig({}, { column: 2, row: 1, columns: 1, rows: 1 }, "resize");
    key(r.handle, " ");
    expect(r.edit.live()).toBe("Alpha picked up to resize: 1 column wide, 1 row high.");
    key(r.handle, "ArrowRight");
    key(r.handle, "ArrowRight");
    key(r.handle, "ArrowDown");
    expect(r.edit.gesture()?.spot).toMatchObject({ columns: 2, rows: 2 });
    key(r.handle, "ArrowLeft");
    for (let i = 0; i < 4; i += 1) key(r.handle, "ArrowDown");
    expect(r.edit.gesture()?.spot).toMatchObject({ columns: 1, rows: 4 });
    key(r.handle, "Enter");
    expect(r.resizes).toEqual([["a", 1, 4]]);
    expect(r.edit.live()).toBe("Alpha resized to 1 column wide, 4 rows high.");
  });

  it("gives the focus back to the handle when the view redraws and loses it after a drop", async () => {
    const r = rig();
    r.handle.focus();
    key(r.handle, "Enter");
    key(r.handle, "ArrowRight");
    key(r.handle, "Enter");
    expect(r.moves).toEqual([["a", 3, 1]]);
    r.handle.blur();
    expect(document.activeElement).toBe(document.body);
    r.grid.append(document.createElement("span"));
    await vi.waitFor(() => { expect(document.activeElement).toBe(r.handle); });
  });

  it("does not watch the focus after a cancel, and replaces its watch at a second drop", async () => {
    const r = rig();
    key(r.handle, "Enter");
    key(r.handle, "Escape");
    r.grid.append(document.createElement("span"));
    await Promise.resolve();
    expect(document.activeElement).toBe(document.body);
    for (const arrow of ["ArrowRight", "ArrowLeft"]) {
      key(r.handle, "Enter");
      key(r.handle, arrow);
      key(r.handle, "Enter");
    }
    expect(r.moves).toEqual([["a", 3, 1], ["a", 1, 1]]);
  });
});
