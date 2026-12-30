// The counters of steps.ts: what they count, and that they leave nothing behind, even on a throw.

import { describe, expect, it } from "vitest";
import { callsOf, movedItems, parserSteps, regexChars, searchedChars } from "./steps";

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

  it("stops at its limit, with indexOf put back", () => {
    const original = Object.getOwnPropertyDescriptor(String.prototype, "indexOf");
    expect(() => searchedChars(() => { for (;;) "abc".indexOf("z"); }, 10)).toThrow("more than 10 characters searched");
    expect(Object.getOwnPropertyDescriptor(String.prototype, "indexOf")).toEqual(original);
  });
});

describe("parserSteps' limit", () => {
  it("throws at the read past it, and removes its setter", () => {
    const read = () => {
      const token: { type?: string } = {};
      token.type = "data";
      let names = "";
      for (let i = 0; i < 10; i++) names += token.type ?? "";
      return names.length;
    };
    expect(parserSteps(read, { limit: 10 })).toBe(10);
    expect(() => parserSteps(read, { compare: false, limit: 9 })).toThrow("more than 9 reads");
    expect(Object.hasOwn(Object.prototype, "type")).toBe(false);
  });
});

describe("callsOf's limit", () => {
  it("stops the call past it before it runs", () => {
    let ran = 0;
    const owner = { work: () => { ran += 1; } };
    expect(() => callsOf(owner, "work", () => { owner.work(); owner.work(); }, 1)).toThrow("more than 1 calls of work");
    expect(ran).toBe(1);
  });
});

describe("movedItems", () => {
  it("counts each splice's items from its start to the end, and the ones it puts in", () => {
    const list = [1, 2, 3, 4, 5];
    expect(movedItems(() => {
      list.splice(1, 1); // 4 items from index 1
      list.splice(-1, 0, 9, 9); // the last item, and two put in
      list.splice(list.length, 0, 7); // one put in at the end
    })).toBe(4 + 1 + 2 + 1);
    expect(list).toEqual([1, 3, 4, 9, 9, 5, 7]);
  });

  it("stops the splice past its limit before it runs, with splice put back", () => {
    const list = [1, 2, 3];
    const original = Object.getOwnPropertyDescriptor(Array.prototype, "splice");
    expect(() => movedItems(() => { list.splice(0, 1); }, 2)).toThrow("more than 2 items moved");
    expect(list).toEqual([1, 2, 3]);
    expect(Object.getOwnPropertyDescriptor(Array.prototype, "splice")).toEqual(original);
  });
});

describe("regexChars", () => {
  it("counts exec, test, replace and a global search from their start to their match's end, or to the text's end", () => {
    const global = /b/g;
    expect(regexChars(() => {
      /c/.exec("abcd"); // 3: to the end of the match
      /z/.test("abcd"); // 4: to the end, nothing found
      "aab".replace(/b/, "x"); // 3
      global.lastIndex = 2;
      global.exec("abab"); // from 2 to the end of the match at 3: 2
    })).toBe(3 + 4 + 3 + 2);
  });

  it("stops at its limit, with exec put back", () => {
    const original = Object.getOwnPropertyDescriptor(RegExp.prototype, "exec");
    expect(() => regexChars(() => { for (;;) /z/.test("abc"); }, 10)).toThrow("more than 10 characters read");
    expect(Object.getOwnPropertyDescriptor(RegExp.prototype, "exec")).toEqual(original);
  });
});
