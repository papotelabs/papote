// Key chords and the keymap, when what they are given is garbage: bindings that are not keys,
// presses with no `key` or `code`, codes named like Object's own properties, a megabyte of
// modifiers, and scopes read from elements that lie.

import { afterEach, describe, expect, it, vi } from "vitest";
import { canonical, firesInText, isReserved, physical, pressBinding, sameKeys, type Press } from "../src/keys/chord";
import { bindChange, canonicalList, resolveKey, scopeChain, type KeyCommandDef } from "../src/keys/keymap";
import { recordKey, shortcutList } from "../src/keys/shortcutRows";

const NAMES = ["__proto__", "constructor", "prototype", "toString", "hasOwnProperty", "valueOf"];
/** A value that is no text, handed to a function that takes text, as a hostile manifest would. */
const asText = (value: unknown): string => value as string;
const NUL = String.fromCharCode(0);
const LONE_HIGH = String.fromCharCode(0xd800);
const BIDI = String.fromCharCode(0x202e);

/** Milliseconds `fn` took. */
function took(fn: () => void): number {
  const start = performance.now();
  fn();
  return performance.now() - start;
}

function press(over: Partial<Press>): Press {
  return { key: "", code: "", ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, ...over };
}

function def(id: string, keys: string[], over: Partial<KeyCommandDef> = {}): KeyCommandDef {
  return { owner: "papote", ownerName: "Papote", id, title: id, scope: "global", defaults: keys, locked: false, palette: true, ...over };
}

describe("bindings that are not keys", () => {
  it("reads none of these as a key", () => {
    const garbage = [
      "", " ", "+", "++", "+++", "Mod+", "Mod++", "+K", "Mod+ +K", "Mod+Mod+K", "Ctrl+Ctrl", "Shift+Shift+A", "Mod+Alt+Shift+Ctrl+Hyper+K",
      "Mod+KK", "Mod+F0", "Mod+F25", "Mod+F100", "F-1", "Mod+1.5", "Mod+é", "Mod+😀", `Mod+${NUL}`, `Mod+${LONE_HIGH}`, `${BIDI}Mod+K`,
      ...NAMES, ...NAMES.map((n) => `Mod+${n}`), ...NAMES.map((n) => `${n}+K`), "Mod+Escape+K", "Esc+Esc", "Mod+Mod", "Alt+Shift+",
    ];
    for (const binding of garbage) expect(canonical(binding), JSON.stringify(binding)).toBeNull();
  });

  it("reads none of the things that are not text as a key, and does not throw", () => {
    const junk: unknown[] = [null, undefined, 5, {}, [], ["Mod+K"], true, Symbol("k"), 5n, () => "Mod+K"];
    for (const value of junk) {
      expect(() => canonical(asText(value)), typeof value).not.toThrow();
      expect(canonical(asText(value))).toBeNull();
      expect(physical(asText(value), false)).toBeNull();
      expect(sameKeys(asText(value), "Mod+K", false)).toBe(false);
    }
    expect(canonicalList(["Mod+K", null, 5, "garbage++", "ctrl+k", "mod+k"] as unknown as string[])).toEqual(["Mod+K", "Ctrl+K"]);
    expect(isReserved("Mod+K", [null, 5, "Esc"] as unknown as string[], false)).toBe(false);
  });

  it("writes every well-formed binding one way, whatever the case, spacing or order of its modifiers", () => {
    expect(canonical("  shift + MOD +   p ")).toBe("Mod+Shift+P");
    expect(canonical("ALT+ctrl+f24")).toBe("Ctrl+Alt+F24");
    expect(canonical("mod+escape")).toBe("Mod+Esc");
    expect(canonical("mod+SPACE")).toBe("Mod+Space");
    expect(canonical(" Mod+K ")).toBe("Mod+K");
    expect(canonical("mod+pagedown")).toBe("Mod+PageDown");
    expect(canonical("Mod+\\")).toBe("Mod+\\");
    expect(canonical("Mod+`")).toBe("Mod+`");
  });

  it("reads a binding of a million modifiers in linear time", () => {
    const long = `${"Mod+".repeat(250_000)}K`;
    expect(took(() => { expect(canonical(long)).toBeNull(); })).toBeLessThan(2000);
    const plus = "+".repeat(1_000_000);
    expect(took(() => { expect(canonical(plus)).toBeNull(); })).toBeLessThan(2000);
    const word = "A".repeat(1_000_000);
    expect(took(() => { expect(canonical(`Mod+${word}`)).toBeNull(); })).toBeLessThan(2000);
    expect(took(() => { expect(canonical(`Mod+f${"1".repeat(1_000_000)}`)).toBeNull(); })).toBeLessThan(2000);
  });

  it("compares bindings the same way on both operating systems, for any pair of garbage", () => {
    const keys = ["Mod+K", "Ctrl+K", "Meta+K", "", "+", ...NAMES, "Mod+Shift+Alt+Ctrl+K"];
    for (const a of keys) {
      for (const b of keys) {
        for (const mac of [true, false]) expect(() => sameKeys(a, b, mac)).not.toThrow();
      }
    }
    expect(sameKeys("Mod+K", "Ctrl+K", false)).toBe(true);
    expect(sameKeys("Mod+K", "Ctrl+K", true)).toBe(false);
    expect(sameKeys("", "", false)).toBe(false);
    expect(sameKeys("garbage", "garbage", false)).toBe(false);
  });

  it("lets a binding fire from a text field only when it holds Mod, Ctrl or Alt before its key", () => {
    expect(firesInText("Mod+K")).toBe(true);
    expect(firesInText("Shift+K")).toBe(false);
    expect(firesInText("Alt")).toBe(false);
    expect(firesInText("Mod")).toBe(false);
    expect(firesInText("")).toBe(false);
    expect(firesInText("Ctrl+Alt+Mod+++")).toBe(true);
  });
});

describe("key presses no keyboard sends", () => {
  it("reads a press with no key and no code, as autofill and extensions send them, as no binding", () => {
    for (const odd of [{}, { key: undefined, code: undefined }, { key: null, code: null }, { key: 5, code: 5 }, { key: {}, code: [] }, { key: "a" }, { code: "KeyA" }]) {
      const p = { ctrlKey: true, shiftKey: false, altKey: false, metaKey: false, ...odd } as unknown as Press;
      expect(() => pressBinding(p, false), JSON.stringify(odd)).not.toThrow();
    }
    expect(pressBinding({ ctrlKey: true } as unknown as Press, false)).toBeNull();
    expect(pressBinding({ code: "KeyA", ctrlKey: true } as unknown as Press, false)).toBe("Mod+A");
    expect(pressBinding({ key: "Enter", ctrlKey: true } as unknown as Press, false)).toBe("Mod+Enter");
  });

  it("reads a `code` named like Object's own properties as no key", () => {
    for (const code of NAMES) {
      expect(pressBinding(press({ code, key: "" }), false), code).toBeNull();
      expect(pressBinding(press({ code, key: "a" }), false), code).toBe("A");
      expect(pressBinding(press({ code, key: code, ctrlKey: true }), true), code).toBeNull();
    }
  });

  it("reads keys that are only modifiers, or no key, as no binding, with any modifiers held", () => {
    for (const key of ["Shift", "Control", "Alt", "AltGraph", "Meta", "OS", "CapsLock", "NumLock", "ScrollLock", "Fn", "Dead", "Unidentified", "Process"]) {
      for (const mac of [true, false]) expect(pressBinding(press({ key, ctrlKey: true, shiftKey: true, altKey: true, metaKey: mac }), mac), key).toBeNull();
    }
  });

  it("reads a code and a key a megabyte long, or made of control and bidi characters, without a stall", () => {
    const huge = "A".repeat(1_000_000);
    expect(took(() => { expect(pressBinding(press({ key: huge, code: huge }), false)).toBeNull(); })).toBeLessThan(1000);
    expect(pressBinding(press({ key: `${BIDI}a`, code: "" }), false)).toBeNull();
    expect(pressBinding(press({ key: NUL, code: "Key\u0000" }), false)).toBeNull();
    expect(pressBinding(press({ key: LONE_HIGH, code: "" }), false)).toBeNull();
    expect(pressBinding(press({ key: "KeyA", code: "KeyAA" }), false)).toBeNull();
    expect(pressBinding(press({ key: "a", code: "KeyAA" }), false)).toBe("A");
  });

  it("reads the key by its place, not by what it types", () => {
    expect(pressBinding(press({ key: "!", code: "Digit1", shiftKey: true }), false)).toBe("Shift+1");
    expect(pressBinding(press({ key: "é", code: "KeyE" }), false)).toBe("E");
    expect(pressBinding(press({ key: "я", code: "KeyZ" }), false)).toBe("Z");
    expect(pressBinding(press({ key: " ", code: "Space" }), false)).toBe("Space");
    expect(pressBinding(press({ key: " ", code: "" }), false)).toBe("Space");
    expect(pressBinding(press({ key: "Enter", code: "NumpadEnter" }), false)).toBe("Enter");
    expect(pressBinding(press({ key: "5", code: "Numpad5" }), false)).toBe("5");
  });

  it("refuses the Windows key off macOS, and tells Ctrl from ⌘ on macOS", () => {
    expect(pressBinding(press({ key: "a", code: "KeyA", metaKey: true }), false)).toBeNull();
    expect(pressBinding(press({ key: "a", code: "KeyA", metaKey: true, ctrlKey: true }), true)).toBe("Mod+Ctrl+A");
    expect(pressBinding(press({ key: "a", code: "KeyA", ctrlKey: true }), true)).toBe("Ctrl+A");
  });

  it("reads F keys, and no function key past F24 or before F1", () => {
    for (let n = 1; n <= 24; n += 1) expect(pressBinding(press({ key: `F${n}`, code: `F${n}` }), false)).toBe(`F${n}`);
    for (const n of [0, 25, 99, -1]) expect(pressBinding(press({ key: `F${n}`, code: "" }), false)).toBeNull();
  });
});

describe("the keymap: scopes and commands that lie", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  class FakeElement {
    parentElement: FakeElement | null = null;
    constructor(readonly dataset: Record<string, string | undefined>) {}
  }

  it("reads scopes from the elements above the focus, once each, innermost first, `global` last", () => {
    vi.stubGlobal("HTMLElement", FakeElement);
    vi.stubGlobal("SVGElement", class Svg { readonly svg = true; });
    const root = new FakeElement({ keyScope: "app" });
    const mid = new FakeElement({ keyScope: "editor" });
    const leaf = new FakeElement({ keyScope: "app" });
    const bare = new FakeElement({});
    mid.parentElement = root;
    leaf.parentElement = mid;
    bare.parentElement = leaf;
    expect(scopeChain(bare as unknown as Element)).toEqual(["app", "editor", "global"]);
    expect(scopeChain(null)).toEqual(["global"]);
    const named = new FakeElement({ keyScope: "global" });
    expect(scopeChain(named as unknown as Element)).toEqual(["global"]);
  });

  it("skips a scope that is empty, and reads one named like Object's properties as a name", () => {
    vi.stubGlobal("HTMLElement", FakeElement);
    vi.stubGlobal("SVGElement", class Svg { readonly svg = true; });
    const outer = new FakeElement({ keyScope: "__proto__" });
    const inner = new FakeElement({ keyScope: "" });
    inner.parentElement = outer;
    expect(scopeChain(inner as unknown as Element)).toEqual(["__proto__", "global"]);
    const deep = Array.from({ length: 50_000 }, () => new FakeElement({}));
    deep.forEach((el, i) => { el.parentElement = deep[i + 1] ?? null; });
    expect(took(() => { expect(scopeChain(deep[0] as unknown as Element)).toEqual(["global"]); })).toBeLessThan(1000);
  });

  it("fires nothing for a press that is not a binding, or in a scope that is not asked", () => {
    const defs = [def("a", ["Mod+K"]), def("b", ["Mod+J"], { scope: "editor" })];
    for (const garbage of ["", "garbage", "+", ...NAMES, `Mod+${NUL}`]) {
      expect(resolveKey(defs, new Map(), ["global"], garbage, false, false), garbage).toBeNull();
    }
    expect(resolveKey(defs, new Map(), ["global"], "Mod+J", false, false)).toBeNull();
    expect(resolveKey(defs, new Map(), ["__proto__", "editor", "global"], "Mod+J", false, false)?.id).toBe("b");
    expect(resolveKey(defs, new Map(), [], "Mod+K", false, false)).toBeNull();
  });

  it("skips a command whose keys are garbage, and a person's override of garbage", () => {
    const defs = [def("a", ["???", "", "Mod+", "Mod+K"]), def("b", [])];
    expect(resolveKey(defs, new Map(), ["global"], "Mod+K", false, false)?.id).toBe("a");
    expect(resolveKey(defs, new Map([["papote.a", ["garbage"]]]), ["global"], "Mod+K", false, false)).toBeNull();
    expect(resolveKey(defs, new Map([["papote.b", ["Mod+K"]]]), ["global"], "Mod+K", false, false)?.id).toBe("a");
  });

  it("finds a key among ten thousand commands without a stall", () => {
    const defs = Array.from({ length: 10_000 }, (_, i) => def(`c${i}`, [`Mod+Shift+${String.fromCharCode(65 + (i % 26))}`, `Alt+F${(i % 24) + 1}`]));
    expect(took(() => { for (let i = 0; i < 100; i += 1) resolveKey(defs, new Map(), ["global"], "Mod+Shift+Z", false, false); })).toBeLessThan(5000);
  });

  it("changes the keys of a command that is not in the list, and of ids named like Object's properties", () => {
    const self = def("__proto__", ["Mod+K"], { owner: "constructor", ownerName: "C" });
    const change = bindChange([], new Map(), self, "Mod+J", false);
    expect(change).toEqual([{ owner: "constructor", command: "__proto__", keys: ["Mod+J"] }]);
    expect(bindChange([], new Map(), self, null, false)).toEqual([{ owner: "constructor", command: "__proto__", keys: [] }]);
    expect(bindChange([], new Map(), self, "garbage", false)).toEqual([{ owner: "constructor", command: "__proto__", keys: ["garbage"] }]);
  });

  it("records a key press of garbage as nothing, a cancel or a free key, never a crash", () => {
    const self = def("a", ["Mod+K"]);
    expect(recordKey([self], new Map(), self, null, [], false)).toBeNull();
    expect(recordKey([self], new Map(), self, "Esc", [], false)).toEqual({ kind: "cancel" });
    expect(recordKey([self], new Map(), self, "Delete", [], false)).toEqual({ kind: "clear" });
    expect(recordKey([self], new Map(), self, "garbage", ["Esc"], false)).toEqual({ kind: "free", key: "garbage" });
    expect(recordKey([self], new Map(), self, "Mod+K", [], false)).toEqual({ kind: "same", key: "Mod+K" });
    expect(recordKey([self], new Map(), self, "Mod+K", ["Ctrl+K"], false)).toEqual({ kind: "reserved", key: "Mod+K" });
  });

  it("lists shortcuts for a query that is a million characters of plus signs, or modifier names", () => {
    const defs = [def("a", ["Mod+K"]), def("b", ["Mod+J"])];
    const list = (query: string) => shortcutList(defs, [], new Map(), query, "all", false, (k) => k);
    expect(took(() => { expect(list("+".repeat(1_000_000)).groups[0]?.rows).toHaveLength(2); })).toBeLessThan(2000);
    expect(took(() => { expect(list("mod ".repeat(250_000)).groups[0]?.rows).toHaveLength(2); })).toBeLessThan(5000);
    expect(list("mod nonsense").groups).toEqual([]);
    for (const query of NAMES) expect(() => list(query), query).not.toThrow();
    expect(list("mod k").groups[0]?.rows.map((r) => r.def.id)).toEqual(["a"]);
  });
});
