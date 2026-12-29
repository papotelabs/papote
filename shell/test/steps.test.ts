// The counters of steps.ts: what they count, and that they leave nothing behind, even on a throw.

import { describe, expect, it } from "vitest";
import { callsOf, parserSteps, searchedChars } from "./steps";

describe("parserSteps", () => {
  it("counts the reads of a name set by assignment, and only while the read runs", () => {
    const read = () => {
      const token: { type?: string } = {};
      token.type = "data";
      return [token.type, token.type, token.type].join(",");
    };
    expect(parserSteps(read)).toBe(3);
    expect(Object.hasOwn(Object.prototype, "type")).toBe(false);
  });

  it("removes its setter when the read throws", () => {
    const read = () => {
      if ("type" in {}) throw new Error("counted");
      return 1;
    };
    expect(() => parserSteps(read)).toThrow("counted");
    expect(Object.hasOwn(Object.prototype, "type")).toBe(false);
    expect("type" in {}).toBe(false);
  });

  it("refuses an asynchronous read, which would be counted after it returned", () => {
    expect(() => parserSteps(() => Promise.resolve(1))).toThrow("synchronous");
    expect(() => parserSteps(() => Promise.resolve(1), { compare: false })).toThrow("synchronous");
    expect(Object.hasOwn(Object.prototype, "type")).toBe(false);
  });

  it("reads once without the comparison, and twice with it", () => {
    let calls = 0;
    const read = () => {
      calls += 1;
      const token: { type?: string } = {};
      token.type = "data";
      return token.type;
    };
    expect(parserSteps(read, { compare: false })).toBe(1);
    expect(calls).toBe(1);
    expect(parserSteps(read)).toBe(1);
    expect(calls).toBe(3);
  });

  it("fails when counting changes what the read makes", () => {
    let counting = false;
    const read = () => { counting = !counting; return counting ? "plain" : "counted"; };
    expect(() => parserSteps(read)).toThrow("counting changed");
  });
});

describe("callsOf", () => {
  it("counts the calls of a method, and stops the one past its limit with the method put back", () => {
    const owner = { twice: (n: number) => n * 2 };
    const original = owner.twice;
    expect(callsOf(owner, "twice", () => { owner.twice(1); owner.twice(2); })).toBe(2);
    expect(callsOf(owner, "twice", () => { owner.twice(1); owner.twice(2); }, 2)).toBe(2);
    let calls = 0;
    expect(() => callsOf(owner, "twice", () => { for (;;) calls = owner.twice(calls); }, 3)).toThrow("more than 3 calls of twice");
    expect(owner.twice).toBe(original);
    expect(() => callsOf(owner, "absent", () => {})).toThrow("not a method");
  });
});

describe("searchedChars", () => {
  it("counts from where each search starts to what it finds, or to the end", () => {
    expect(searchedChars(() => { "abcabc".indexOf("c", 1); "abc".indexOf("z"); })).toBe(2 - 1 + 3);
    expect(() => searchedChars(() => { throw new Error("x"); })).toThrow("x");
    expect("abc".indexOf("c")).toBe(2);
  });
});
