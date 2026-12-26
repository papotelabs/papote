import { describe, expect, it } from "vitest";
import type { MdBlock } from "../src/state/markdown";
import { keepBlocks, sameData } from "../src/state/sameBlocks";

const p = (value: string): MdBlock => ({ t: "p", children: [{ t: "text", value }] });

describe("sameData", () => {
  it("compares primitives", () => {
    expect(sameData(1, 1)).toBe(true);
    expect(sameData("a", "a")).toBe(true);
    expect(sameData(null, null)).toBe(true);
    expect(sameData(true, false)).toBe(false);
    expect(sameData(1, "1")).toBe(false);
    expect(sameData(null, {})).toBe(false);
    expect(sameData({}, null)).toBe(false);
  });

  it("compares objects and arrays deeply", () => {
    expect(sameData({ a: [1, { b: "c" }] }, { a: [1, { b: "c" }] })).toBe(true);
    expect(sameData({ a: [1, { b: "c" }] }, { a: [1, { b: "d" }] })).toBe(false);
    expect(sameData([1, 2], [1, 2, 3])).toBe(false);
    expect(sameData([1], { 0: 1 })).toBe(false);
    expect(sameData({ 0: 1 }, [1])).toBe(false);
  });

  it("tells a missing key from a key set to undefined, and different key sets", () => {
    expect(sameData({ a: 1 }, { a: 1, b: 2 })).toBe(false);
    expect(sameData({ a: 1, b: 2 }, { a: 1, c: 2 })).toBe(false);
    expect(sameData({ a: undefined, b: 1 }, { c: 1, b: 1 })).toBe(false);
  });
});

describe("keepBlocks", () => {
  it("returns the previous array when every block is equal", () => {
    const prev = [p("a"), p("b")];
    expect(keepBlocks(prev, [p("a"), p("b")])).toBe(prev);
  });

  it("keeps the blocks equal at their index and takes the others", () => {
    const prev = [p("a"), p("b")];
    const next = [p("a"), p("c"), p("d")];
    const out = keepBlocks(prev, next);
    expect(out).not.toBe(prev);
    expect(out[0]).toBe(prev[0]);
    expect(out[1]).toBe(next[1]);
    expect(out[2]).toBe(next[2]);
  });

  it("does not match a block moved to another index", () => {
    const prev = [p("a"), p("b")];
    const next = [p("b"), p("a")];
    const out = keepBlocks(prev, next);
    expect(out[0]).toBe(next[0]);
    expect(out[1]).toBe(next[1]);
  });

  it("returns a shorter array when blocks were removed", () => {
    const prev = [p("a"), p("b")];
    const out = keepBlocks(prev, [p("a")]);
    expect(out).toHaveLength(1);
    expect(out[0]).toBe(prev[0]);
  });
});
