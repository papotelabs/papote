// The ids kept under a prefix in the browser's storage (state/browserStorage.ts `storedIds`), as
// the drafts and the prepared notes prune theirs.

import { describe, expect, it } from "vitest";
import { storedIds } from "../src/state/browserStorage";

function storageOf(keys: string[], failAt = -1): Storage {
  return {
    get length() { return keys.length; },
    key: (i: number) => {
      if (i === failAt) throw new Error("refused");
      return keys[i] ?? null;
    },
  } as unknown as Storage;
}

describe("storedIds", () => {
  it("lists what follows the prefix, leaving the other keys out", () => {
    expect(storedIds("p.", storageOf(["p.one", "other", "p.two", "q.p.three"]))).toEqual(["one", "two"]);
  });

  it("lists nothing without a storage", () => {
    expect(storedIds("p.", null)).toEqual([]);
  });

  it("keeps what it read before a storage that refuses", () => {
    expect(storedIds("p.", storageOf(["p.one", "p.two", "p.three"], 1))).toEqual(["one"]);
  });
});
