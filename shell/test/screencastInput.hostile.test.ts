// The input relay's pure parts against hostile events: NaN and infinite coordinates, out-of-range
// buttons and masks, huge deltas, key names that are Object.prototype names, pastes of millions of
// characters, and a flood of key and mouse downs that never get their up.

import { describe, expect, it } from "vitest";
import {
  HeldInput, MAX_RELAY_TEXT, MAX_WHEEL_DELTA, buttonOf, composedText, keyInput, keyText, mouseInput, pagePoint, textInput, wheelInput,
  type KeyLike, type MouseLike, type WheelLike,
} from "../src/state/screencastInput";

const META = { offsetTop: 0, pageScaleFactor: 1, deviceWidth: 1280, deviceHeight: 800, scrollOffsetX: 0, scrollOffsetY: 0 };
const NO_MODS = { altKey: false, ctrlKey: false, metaKey: false, shiftKey: false };
const mouse = (over: Partial<MouseLike> = {}): MouseLike => ({ button: 0, buttons: 0, detail: 1, ...NO_MODS, ...over });
const wheel = (over: Partial<WheelLike> = {}): WheelLike => ({ ...mouse(), deltaX: 0, deltaY: 100, deltaMode: 0, ...over });
const key = (over: Partial<KeyLike> = {}): KeyLike => ({ key: "a", code: "KeyA", keyCode: 65, location: 0, repeat: false, isComposing: false, ...NO_MODS, ...over });

function timed(fn: () => void): number {
  const start = performance.now();
  fn();
  return performance.now() - start;
}

describe("pagePoint: coordinates that are not numbers a box gives", () => {
  it("is null for NaN, infinite, zero and negative sizes, whichever argument holds them", () => {
    for (const bad of [Number.NaN, Number.NEGATIVE_INFINITY, 0, -1, -0]) {
      expect(pagePoint(META, bad, 400, 10, 10), String(bad)).toBeNull();
      expect(pagePoint(META, 640, bad, 10, 10), String(bad)).toBeNull();
      expect(pagePoint({ ...META, deviceWidth: bad }, 640, 400, 10, 10), String(bad)).toBeNull();
      expect(pagePoint({ ...META, deviceHeight: bad }, 640, 400, 10, 10), String(bad)).toBeNull();
    }
    // An infinite box is a box too large to measure: the point stays finite or is none.
    const wide = pagePoint(META, Number.POSITIVE_INFINITY, 400, 10, 10);
    expect(wide === null || (Number.isFinite(wide.x) && Number.isFinite(wide.y))).toBe(true);
    expect(pagePoint({ ...META, offsetTop: Number.NaN }, 640, 400, 10, 10)).toBeNull();
  });

  it("is null for an offset that is NaN, infinite, negative or past the picture", () => {
    for (const bad of [Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY, -1, 1e308, 641]) {
      expect(pagePoint(META, 640, 400, bad, 10), String(bad)).toBeNull();
      expect(pagePoint(META, 640, 400, 10, bad === 641 ? 401 : bad), String(bad)).toBeNull();
    }
    expect(pagePoint(META, Number.MAX_VALUE, Number.MAX_VALUE, 5, 5)).not.toBeUndefined();
  });

  it("gives two decimals at most, and nothing for a frame that is not there", () => {
    expect(pagePoint(META, 640, 400, 1 / 3, 2 / 3)).toEqual({ x: 0.67, y: 1.33 });
    expect(pagePoint(null, 640, 400, 1, 1)).toBeNull();
    expect(pagePoint(undefined as never, 640, 400, 1, 1)).toBeNull();
  });
});

describe("mouseInput and wheelInput: events with fields out of range", () => {
  const at = { x: 1, y: 2 };

  it("names no button for an index that is not one, whatever its type", () => {
    for (const button of [-1, 5, 99, 1.5, Number.NaN, Number.POSITIVE_INFINITY, 2 ** 53]) {
      expect(buttonOf(button), String(button)).toBeUndefined();
      expect(mouseInput("down", at, mouse({ button })), String(button)).toBeNull();
    }
    for (const button of ["length", "constructor", "__proto__", "toString", "0"]) {
      expect(buttonOf(button as unknown as number), button).toBeUndefined();
    }
  });

  it("reads a buttons mask by its low five bits, NaN and negatives as bits the same way", () => {
    expect(mouseInput("move", at, mouse({ buttons: Number.NaN }))).toEqual({ kind: "move", x: 1, y: 2 });
    expect(mouseInput("move", at, mouse({ buttons: 0xffffffff }))).toMatchObject({ buttons: 31, button: "left" });
    expect(mouseInput("move", at, mouse({ buttons: -1 }))).toMatchObject({ buttons: 31 });
    expect(mouseInput("move", at, mouse({ buttons: 2 ** 40 }))).toEqual({ kind: "move", x: 1, y: 2 });
    expect(mouseInput("move", at, mouse({ buttons: 0b11000 }))).toMatchObject({ button: "back" });
    expect(mouseInput("move", at, mouse({ buttons: 16 }))).toMatchObject({ button: "forward" });
    expect(mouseInput("move", at, mouse({ buttons: 8.9 }))).toMatchObject({ button: "back" });
  });

  it("holds a click count to 1 through 3, whatever the detail", () => {
    for (const [detail, count] of [[0, 1], [Number.NaN, 1], [-5, 1], [2, 2], [3, 3], [4, 3], [1e9, 3], [Number.POSITIVE_INFINITY, 3]] as const) {
      expect(mouseInput("down", at, mouse({ detail }))?.clickCount, String(detail)).toBe(count);
    }
  });

  it("clamps a wheel turn, drops one that is NaN or infinite, and never returns NaN", () => {
    expect(wheelInput(at, wheel({ deltaY: 1e12 }), 800)).toMatchObject({ deltaY: MAX_WHEEL_DELTA });
    expect(wheelInput(at, wheel({ deltaY: -1e12 }), 800)).toMatchObject({ deltaY: -MAX_WHEEL_DELTA });
    expect(wheelInput(at, wheel({ deltaX: Number.NaN, deltaY: Number.NaN }), 800)).toBeNull();
    expect(wheelInput(at, wheel({ deltaX: Number.POSITIVE_INFINITY, deltaY: 0 }), 800)).toBeNull();
    expect(wheelInput(at, wheel({ deltaX: Number.POSITIVE_INFINITY, deltaY: 5 }), 800)).toMatchObject({ deltaX: 0, deltaY: 5 });
    expect(wheelInput(at, wheel({ deltaY: 0.001 }), 800)).toBeNull();
  });

  it("reads a delta mode it does not know, a zoom of NaN, zero or negative, and a page height of NaN, as pixels", () => {
    for (const deltaMode of [3, -1, Number.NaN, 2 ** 31]) {
      expect(wheelInput(at, wheel({ deltaMode }), 800)?.deltaY, String(deltaMode)).toBe(100);
    }
    for (const zoom of [0, -2, Number.NaN]) expect(wheelInput(at, wheel(), 800, zoom)?.deltaY, String(zoom)).toBe(100);
    // A NaN page height (a frame's malformed size) once made the page-mode delta NaN, which the wire writes as null.
    expect(wheelInput(at, wheel({ deltaMode: 2, deltaY: 1 }), Number.NaN)).toMatchObject({ deltaY: 1 });
    expect(wheelInput(at, wheel({ deltaMode: 2, deltaY: 1 }), Number.POSITIVE_INFINITY)).toMatchObject({ deltaY: 1 });
    expect(wheelInput(at, wheel({ deltaMode: 2, deltaY: 1 }), 0)).toMatchObject({ deltaY: 1 });
  });

  it("answers a million events in a second or two, each with a fresh object", () => {
    const e = mouse({ buttons: 1 });
    const last: unknown[] = [];
    expect(timed(() => {
      for (let i = 0; i < 1_000_000; i++) last[i % 2] = mouseInput("move", at, e);
    })).toBeLessThan(2500);
    expect(last[0]).not.toBe(last[1]);
  });
});

describe("keyInput and keyText: key names that are not keys", () => {
  it("never types a name, a chord, or a dead key", () => {
    for (const name of ["ArrowLeft", "Backspace", "Dead", "Unidentified", "Process", "F12", "PageDown"]) {
      expect(keyText(key({ key: name })), name).toBeUndefined();
    }
    expect(keyText(key({ key: "a", ctrlKey: true }))).toBeUndefined();
    expect(keyText(key({ key: "a", ctrlKey: true, altKey: true }))).toBe("a");
    expect(keyText(key({ key: "\u202E" }))).toBe("\u202E");
    expect(keyText(key({ key: "x".repeat(17) }))).toBeUndefined();
    expect(keyText(key({ key: "\u{1F600}" }))).toBe("\u{1F600}");
  });

  it("drops an event with an empty, composing or over-long key, and cuts a code that is long", () => {
    expect(keyInput("down", key({ key: "" }))).toBeNull();
    expect(keyInput("down", key({ isComposing: true }))).toBeNull();
    expect(keyInput("down", key({ key: "x".repeat(65) }))).toBeNull();
    expect(keyInput("down", key({ key: "F6" }))).toBeNull();
    expect(keyInput("down", key({ code: "C".repeat(1000) }))?.code).toHaveLength(64);
  });

  it("keeps a key code, location and repeat only when they are what a key has", () => {
    const k = keyInput("down", key({ keyCode: Number.NaN, location: 9, repeat: false, code: "" }));
    expect(k).toEqual({ kind: "down", key: "a", text: "a" });
    expect(keyInput("down", key({ keyCode: -5, location: 0 }))).not.toHaveProperty("keyCode");
    expect(keyInput("down", key({ keyCode: 1.5 }))).not.toHaveProperty("keyCode");
    expect(keyInput("up", key({ location: 3, repeat: true }))).toMatchObject({ kind: "up", location: 3, repeat: true });
    expect(keyInput("up", key())).not.toHaveProperty("text");
  });
});

describe("textInput and composedText: pastes", () => {
  it("passes a text of the bound whole, and cuts one past it at a code point, never inside a pair", () => {
    const whole = "a".repeat(MAX_RELAY_TEXT);
    expect(textInput(whole)).toBe(whole);
    expect(textInput(`${whole}b`)).toBe(whole);
    const pairs = "\u{1F600}".repeat(MAX_RELAY_TEXT + 5);
    const cut = textInput(pairs);
    expect(Array.from(cut ?? "")).toHaveLength(MAX_RELAY_TEXT);
    expect(cut?.endsWith("\u{1F600}")).toBe(true);
    const lone = "\uD83D".repeat(MAX_RELAY_TEXT + 5);
    expect(Array.from(textInput(lone) ?? "")).toHaveLength(MAX_RELAY_TEXT);
  });

  it("takes ten million characters in well under a second", () => {
    const huge = "x".repeat(10_000_000);
    let cut: string | null = null;
    expect(timed(() => { cut = textInput(huge); })).toBeLessThan(500);
    expect(cut).toHaveLength(MAX_RELAY_TEXT);
    expect(timed(() => textInput("\u{1F600}".repeat(5_000_000)))).toBeLessThan(1500);
  });

  it("reads nothing for an empty, null or undefined text, and keeps control and bidi characters as text", () => {
    expect(textInput("")).toBeNull();
    expect(composedText(null)).toBeNull();
    expect(composedText(undefined)).toBeNull();
    expect(textInput("\u0000\u202E")).toBe("\u0000\u202E");
  });
});

describe("HeldInput: a flood of downs", () => {
  it("holds one entry per key however many downs, and gives one up each", () => {
    const held = new HeldInput();
    for (let i = 0; i < 100_000; i++) held.keyDown({ kind: "down", key: "a", code: "KeyA" });
    for (let i = 0; i < 50_000; i++) held.keyDown({ kind: "down", key: `k${i}`, code: `Code${i}` });
    const { keys } = held.releaseAll();
    expect(keys).toHaveLength(50_001);
    expect(held.releaseAll()).toEqual({ keys: [], mouse: [] });
  });

  it("keeps keys named like Object.prototype members as ordinary keys", () => {
    const held = new HeldInput();
    for (const name of ["__proto__", "constructor", "toString", "hasOwnProperty"]) held.keyDown({ kind: "down", key: name, code: name });
    for (const name of ["__proto__", "constructor", "toString", "hasOwnProperty"]) expect(held.keyUp({ kind: "up", key: name, code: name }), name).toBe(true);
    expect(held.keyUp({ kind: "up", key: "valueOf", code: "valueOf" })).toBe(false);
    expect(held.keyUp({ kind: "up", key: "a", code: "KeyA" })).toBe(false);
  });

  it("gives an up for a button only when its down was sent, and a button down twice once", () => {
    const held = new HeldInput();
    expect(held.mouseUp("left")).toBeUndefined();
    held.mouseDown({ kind: "down", x: 1, y: 1, button: "left" });
    held.mouseDown({ kind: "down", x: 9, y: 9, button: "left" });
    held.mouseDown({ kind: "down", x: 3, y: 3 });
    expect(held.releaseAll().mouse).toEqual([{ kind: "up", x: 9, y: 9, button: "left", clickCount: 1 }]);
    expect(held.mouseUp("constructor" as never)).toBeUndefined();
  });
});
