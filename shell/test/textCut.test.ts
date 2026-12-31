// A workspace name as a sentence shows it (state/textCut.ts): one line, cut past NAME_IN_TEXT.

import { describe, expect, it } from "vitest";
import { NAME_IN_TEXT, cutName } from "../src/state/textCut";

describe("cutName", () => {
  it("allows 40 characters in a sentence", () => {
    expect(NAME_IN_TEXT).toBe(40);
  });

  it("leaves a short name as it is", () => {
    expect(cutName("Papote")).toBe("Papote");
    expect(cutName("")).toBe("");
  });

  it("leaves a name of exactly 40 characters whole", () => {
    expect(cutName("A".repeat(40))).toBe("A".repeat(40));
  });

  it("cuts a 650-character name with no space to at most 40 characters, ending with an ellipsis", () => {
    const cut = cutName("A".repeat(650));
    expect(Array.from(cut).length).toBeLessThanOrEqual(NAME_IN_TEXT);
    expect(cut.endsWith("…")).toBe(true);
    expect(cut).toBe(`${"A".repeat(39)}…`);
  });

  it("cuts a name one character over the limit", () => {
    const cut = cutName("B".repeat(41));
    expect(cut).toBe(`${"B".repeat(39)}…`);
  });

  it("collapses whitespace and newlines to single spaces, and trims", () => {
    expect(cutName("  My \n\t  workspace  ")).toBe("My workspace");
  });

  it("collapses whitespace before counting, so a spaced name that then fits stays whole", () => {
    expect(cutName(`a${" ".repeat(100)}b`)).toBe("a b");
  });

  it("counts a character outside the BMP as one", () => {
    const cut = cutName("😀".repeat(100));
    expect(Array.from(cut)).toHaveLength(NAME_IN_TEXT);
    expect(cut.endsWith("…")).toBe(true);
    expect(cutName("😀".repeat(40))).toBe("😀".repeat(40));
  });
});
