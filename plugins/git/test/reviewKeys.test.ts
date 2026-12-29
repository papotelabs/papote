// The Review list's keys (views/reviewKeys.ts): which key does what, and which are left alone.

import { describe, expect, it } from "vitest";
import { REVIEW_KEYS, keyAction } from "../views/reviewKeys.ts";

const plain = { ctrl: false, alt: false, meta: false };

describe("keyAction", () => {
  it.each([
    ["j", "down"],
    ["ArrowDown", "down"],
    ["k", "up"],
    ["ArrowUp", "up"],
    ["v", "toggle"],
    ["n", "next"],
    ["/", "filter"],
  ])("maps %s to %s", (key, action) => {
    expect(keyAction(key, plain)).toBe(action);
  });

  it("gives null for a key with no action, Enter (the list's own activate) included", () => {
    for (const key of ["Enter", "x", "J", "", " "]) expect(keyAction(key, plain)).toBeNull();
  });

  it("gives null with Ctrl, Alt or ⌘ held", () => {
    for (const mods of [{ ctrl: true }, { alt: true }, { meta: true }]) expect(keyAction("j", { ...plain, ...mods })).toBeNull();
  });

  it("does not read a key off the object's prototype", () => {
    for (const key of ["toString", "constructor", "__proto__", "hasOwnProperty"]) expect(keyAction(key, plain)).toBeNull();
  });
});

describe("REVIEW_KEYS", () => {
  it("asks the shell for exactly the keys that have an action", () => {
    expect([...REVIEW_KEYS].sort()).toEqual(["/", "ArrowDown", "ArrowUp", "j", "k", "n", "v"]);
    expect(REVIEW_KEYS.every((k) => keyAction(k, plain) !== null)).toBe(true);
  });
});
