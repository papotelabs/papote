// The input relay's pure parts (state/screencastInput.ts): points mapped to the page, mouse,
// wheel and key events as the server takes them.

import { describe, expect, it } from "vitest";
import { HeldInput, composedText, isLeaveKey, keyInput, keyText, modifiersOf, mouseInput, pagePoint, textInput, wheelInput, type KeyLike, type MouseLike } from "../src/state/screencastInput";

const META = { offsetTop: 0, pageScaleFactor: 1, deviceWidth: 1280, deviceHeight: 800, scrollOffsetX: 0, scrollOffsetY: 300 };
const NO_MODS = { altKey: false, ctrlKey: false, metaKey: false, shiftKey: false };
const mouse = (over: Partial<MouseLike> = {}): MouseLike => ({ button: 0, buttons: 0, detail: 1, ...NO_MODS, ...over });
const key = (over: Partial<KeyLike> = {}): KeyLike => ({ key: "a", code: "KeyA", keyCode: 65, location: 0, repeat: false, isComposing: false, ...NO_MODS, ...over });

describe("pagePoint", () => {
  it("maps a point of a half-size picture to the page, ignoring the scroll", () => {
    expect(pagePoint(META, 640, 400, 100, 50)).toEqual({ x: 200, y: 100 });
  });

  it("uses the fitting scale when the box is taller than the picture", () => {
    // 640 wide: scale 0.5, the picture is 400 high, the rest is beside it.
    expect(pagePoint(META, 640, 900, 320, 200)).toEqual({ x: 640, y: 400 });
    expect(pagePoint(META, 640, 900, 320, 500)).toBeNull();
  });

  it("is null without a frame or for a negative point", () => {
    expect(pagePoint(null, 640, 400, 1, 1)).toBeNull();
    expect(pagePoint(META, 640, 400, -1, 1)).toBeNull();
  });
});

describe("mouse", () => {
  it("names a click's button and count, and a drag's held button", () => {
    expect(mouseInput("down", { x: 1, y: 2 }, mouse({ buttons: 1, detail: 2 }))).toEqual({ kind: "down", x: 1, y: 2, buttons: 1, button: "left", clickCount: 2 });
    expect(mouseInput("move", { x: 1, y: 2 }, mouse({ buttons: 2 }))).toEqual({ kind: "move", x: 1, y: 2, buttons: 2, button: "right" });
    expect(mouseInput("move", { x: 1, y: 2 }, mouse())).toEqual({ kind: "move", x: 1, y: 2 });
    expect(mouseInput("up", { x: 1, y: 2 }, mouse({ button: 9 }))).toBeNull();
  });

  it("lists modifiers once each, in order", () => {
    expect(modifiersOf({ altKey: true, ctrlKey: true, metaKey: false, shiftKey: true })).toEqual(["Alt", "Control", "Shift"]);
  });

  it("turns wheel lines into pixels and drops a turn of nothing", () => {
    expect(wheelInput({ x: 5, y: 5 }, { ...mouse(), deltaX: 0, deltaY: 3, deltaMode: 1 }, 800)).toEqual({ kind: "wheel", x: 5, y: 5, deltaX: 0, deltaY: 120 });
    expect(wheelInput({ x: 5, y: 5 }, { ...mouse(), deltaX: 0, deltaY: 1, deltaMode: 2 }, 800)?.deltaY).toBe(800);
    expect(wheelInput({ x: 5, y: 5 }, { ...mouse(), deltaX: 0, deltaY: 0, deltaMode: 0 }, 800)).toBeNull();
    expect(wheelInput({ x: 5, y: 5 }, { ...mouse(), deltaX: 0, deltaY: 1e9, deltaMode: 0 }, 800)?.deltaY).toBe(10_000);
  });
});

describe("keys", () => {
  it("types a printable key, Enter as a carriage return, nothing for a name or a chord", () => {
    expect(keyText(key())).toBe("a");
    expect(keyText(key({ key: "Enter" }))).toBe("\r");
    expect(keyText(key({ key: "Tab" }))).toBeUndefined();
    expect(keyText(key({ key: "ArrowLeft" }))).toBeUndefined();
    expect(keyText(key({ ctrlKey: true }))).toBeUndefined();
    expect(keyText(key({ key: "é", ctrlKey: true, altKey: true }))).toBe("é");
    expect(keyText(key({ key: "Dead" }))).toBeUndefined();
  });

  it("sends a key down with its text, a key up without", () => {
    expect(keyInput("down", key())).toEqual({ kind: "down", key: "a", code: "KeyA", keyCode: 65, text: "a" });
    expect(keyInput("up", key())).toEqual({ kind: "up", key: "a", code: "KeyA", keyCode: 65 });
    expect(keyInput("down", key({ key: "s", code: "KeyS", ctrlKey: true }))).toEqual({ kind: "down", key: "s", code: "KeyS", keyCode: 65, modifiers: ["Control"] });
  });

  it("leaves composing keys and F6 alone", () => {
    expect(keyInput("down", key({ isComposing: true }))).toBeNull();
    expect(keyInput("down", key({ key: "F6", code: "F6" }))).toBeNull();
    expect(isLeaveKey({ key: "F6", ctrlKey: true, altKey: false, metaKey: false })).toBe(false);
  });

  it("cuts pasted text to the server's bound and drops empty text", () => {
    expect(textInput("")).toBeNull();
    expect(textInput("x".repeat(100_001))?.length).toBe(100_000);
  });

  it("relays what an input method composed, and nothing for a cancelled composition", () => {
    expect(composedText("日本語")).toBe("日本語");
    expect(composedText("")).toBeNull();
    expect(composedText(null)).toBeNull();
    expect(composedText(undefined)).toBeNull();
    // The keys pressed meanwhile are not relayed: the result is the only way in.
    expect(keyInput("down", { key: "Process", code: "KeyK", keyCode: 229, location: 0, repeat: false, isComposing: true, ...NO_MODS })).toBeNull();
  });
});

describe("HeldInput", () => {
  it("releases the keys and buttons sent down, and only those", () => {
    const held = new HeldInput();
    held.keyDown({ kind: "down", key: "Shift", code: "ShiftLeft", keyCode: 16, location: 1, repeat: true, modifiers: ["Shift"] });
    held.mouseDown({ kind: "down", x: 3, y: 4, button: "left", clickCount: 2, buttons: 1 });
    const { keys, mouse } = held.releaseAll();
    expect(keys).toEqual([{ kind: "up", key: "Shift", code: "ShiftLeft", keyCode: 16, location: 1 }]);
    expect(mouse).toEqual([{ kind: "up", x: 3, y: 4, button: "left", clickCount: 1 }]);
    expect(held.releaseAll()).toEqual({ keys: [], mouse: [] });
  });

  it("gives an up only for a down that was sent", () => {
    const held = new HeldInput();
    const v = { kind: "up", key: "v", code: "KeyV" } as const;
    expect(held.keyUp(v)).toBe(false);
    held.keyDown({ kind: "down", key: "v", code: "KeyV" });
    expect(held.keyUp(v)).toBe(true);
    expect(held.keyUp(v)).toBe(false);
    expect(held.mouseUp("left")).toBeUndefined();
  });
});
