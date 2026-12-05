// Ops the core would not send, or a hostile one: prototype keys, paths that do not fit,
// fractional indexes, deep nesting, unicode, big lists. Each either applies as the core's
// `view::apply` does or throws PatchError; none may change anything outside the snapshot.

import type { PatchOp } from "@bindings/PatchOp";
import { afterEach, describe, expect, it } from "vitest";
import { PatchError, applyOp, applyOps } from "../src/api/patch";

const proto = Object.prototype as unknown as Record<string, unknown>;

afterEach(() => {
  // A failing test must not leave the next ones polluted.
  for (const key of ["polluted", "hacked"]) Reflect.deleteProperty(proto, key);
});

describe("applyOp: prototype keys", () => {
  it("refuses a path through __proto__, and pollutes nothing", () => {
    const ops: PatchOp[] = [
      { op: "set", path: ["__proto__", "polluted"], value: true },
      { op: "set", path: ["a", "__proto__", "polluted"], value: true },
      { op: "set", path: ["a", "__proto__"], value: { polluted: true } },
      { op: "set", path: ["list", 0, "__proto__", "polluted"], value: true },
      { op: "append", path: ["__proto__", "toString"], text: "x" },
    ];
    for (const op of ops) {
      const root = { a: {}, list: [{}] };
      expect(() => { applyOp(root, op); }).toThrow(PatchError);
      expect(proto.polluted).toBeUndefined();
      expect(Object.getPrototypeOf(root.a)).toBe(Object.prototype);
    }
  });

  it("treats constructor and prototype as plain keys of the snapshot's own", () => {
    const root: Record<string, unknown> = { cards: {} };
    applyOp(root, { op: "set", path: ["cards", "constructor", "prototype", "hacked"], value: 1 });
    expect(root).toEqual({ cards: { constructor: { prototype: { hacked: 1 } } } });
    expect(({} as Record<string, unknown>).hacked).toBeUndefined();
    expect(typeof Object.prototype.constructor).toBe("function");

    const other: Record<string, unknown> = {};
    applyOp(other, { op: "set", path: ["toString"], value: "shadowed" });
    expect(Object.getOwnPropertyDescriptor(other, "toString")?.value).toBe("shadowed");
    expect(typeof ({}).toString).toBe("function");
  });

  it("never appends to an inherited method", () => {
    expect(() => { applyOp({}, { op: "append", path: ["toString"], text: "x" }); }).toThrow(PatchError);
    expect(() => { applyOp({ a: {} }, { op: "append", path: ["a", "constructor"], text: "x" }); }).toThrow(PatchError);
  });

  it("keeps an own __proto__ key of a JSON snapshot as data, untouched", () => {
    const root = JSON.parse('{"__proto__": {"x": "a"}, "y": "b"}') as Record<string, unknown>;
    applyOp(root, { op: "append", path: ["y"], text: "c" });
    expect(root.y).toBe("bc");
    expect(Object.getPrototypeOf(root)).toBe(Object.prototype);
    expect(proto.x).toBeUndefined();
  });
});

describe("applyOp: paths that do not fit", () => {
  it("throws PatchError for every misfit, never a TypeError", () => {
    const misfits: [unknown, PatchOp][] = [
      [{ a: 1 }, { op: "set", path: ["a", "b"], value: 1 }],
      [{ a: null }, { op: "set", path: ["a", "b"], value: 1 }],
      [{ a: "text" }, { op: "set", path: ["a", "b", "c"], value: 1 }],
      [{ a: [] }, { op: "set", path: ["a", "b"], value: 1 }],
      [{ a: {} }, { op: "set", path: ["a", 0], value: 1 }],
      [{ a: [1] }, { op: "set", path: ["a", -1], value: 1 }],
      [{ a: [1] }, { op: "set", path: ["a", 2], value: 1 }],
      [{ a: [1, 2] }, { op: "set", path: ["a", 0.5], value: 1 }],
      [{ a: [1] }, { op: "set", path: ["a", Number.NaN], value: 1 }],
      [{ a: [1] }, { op: "set", path: ["a", Number.POSITIVE_INFINITY], value: 1 }],
      [{ a: [[]] }, { op: "set", path: ["a", 5, 0], value: 1 }],
      [{ a: [] }, { op: "append", path: ["a", 0], text: "x" }],
      [{ a: { b: 1 } }, { op: "append", path: ["a", "b"], text: "x" }],
      [{ a: {} }, { op: "append", path: ["a", "missing"], text: "x" }],
      [null, { op: "set", path: ["a"], value: 1 }],
      ["text", { op: "set", path: ["a"], value: 1 }],
      [[], { op: "set", path: ["a"], value: 1 }],
      [{}, { op: "append", path: [], text: "x" }],
    ];
    for (const [root, op] of misfits) {
      expect(() => { applyOp(root, op); }, JSON.stringify(op)).toThrow(PatchError);
    }
  });

  it("leaves a fractional index off the array", () => {
    const root = { a: [1, 2] };
    expect(() => { applyOp(root, { op: "set", path: ["a", 1.5], value: 9 }); }).toThrow(PatchError);
    expect(Object.keys(root.a)).toEqual(["0", "1"]);
  });

  it("applies ops up to the first misfit and no further", () => {
    const root: Record<string, unknown> = { a: "x" };
    expect(() => {
      applyOps(root, [
        { op: "append", path: ["a"], text: "1" },
        { op: "append", path: ["b"], text: "2" },
        { op: "append", path: ["a"], text: "3" },
      ]);
    }).toThrow(PatchError);
    expect(root).toEqual({ a: "x1" });
  });

  it("does nothing for an empty op list", () => {
    const root = { a: 1 };
    applyOps(root, []);
    expect(root).toEqual({ a: 1 });
  });
});

describe("applyOp: size and text", () => {
  it("creates a deeply nested path without recursion trouble", () => {
    const path = Array.from({ length: 5_000 }, (_, i) => `k${i}`);
    const root: Record<string, unknown> = {};
    applyOp(root, { op: "set", path, value: "leaf" });
    applyOp(root, { op: "append", path, text: "!" });
    let node: unknown = root;
    for (const seg of path) node = (node as Record<string, unknown>)[seg];
    expect(node).toBe("leaf!");
  });

  it("joins a character split across two appends, keeps control and bidi characters as text", () => {
    const root = { t: "" };
    applyOps(root, [
      { op: "append", path: ["t"], text: "😀".slice(0, 1) },
      { op: "append", path: ["t"], text: "😀".slice(1) },
      { op: "append", path: ["t"], text: "\u0000\u001b[31m\u202Eevil\u202C<script>alert(1)</script>" },
    ]);
    expect(root.t).toBe("😀\u0000\u001b[31m\u202Eevil\u202C<script>alert(1)</script>");
    expect(Array.from(root.t)[0]).toBe("😀");
  });

  it("appends a megabyte at a time, and the empty text", () => {
    const root = { t: "a" };
    const chunk = "z".repeat(1024 * 1024);
    applyOps(root, [{ op: "append", path: ["t"], text: chunk }, { op: "append", path: ["t"], text: "" }, { op: "append", path: ["t"], text: chunk }]);
    expect(root.t).toHaveLength(1 + 2 * chunk.length);
  });

  it("fills an empty list item by item and a 10,000 item list at its end", () => {
    const root: { list: unknown[] } = { list: [] };
    applyOp(root, { op: "set", path: ["list", 0], value: "first" });
    expect(root.list).toEqual(["first"]);
    const big = { list: Array.from({ length: 10_000 }, (_, i) => i) };
    applyOp(big, { op: "set", path: ["list", 10_000], value: "end" });
    applyOp(big, { op: "set", path: ["list", 9_999], value: "last" });
    expect(big.list).toHaveLength(10_001);
    expect(big.list.slice(-2)).toEqual(["last", "end"]);
  });

  it("replaces a whole value, a list with an empty one, and sets null", () => {
    const root: Record<string, unknown> = { a: { b: [1, 2, 3] }, c: "x" };
    applyOps(root, [
      { op: "set", path: ["a", "b"], value: [] },
      { op: "set", path: ["c"], value: null },
    ]);
    expect(root).toEqual({ a: { b: [] }, c: null });
  });
});
