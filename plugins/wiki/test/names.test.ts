// How the tab counts and shows a page name: as the backend (Rust's `str::trim`, `chars().count()`).

import { describe, expect, it } from "vitest";
import { nameLength, rustTrim, shortName } from "../views/names.ts";

describe("rustTrim", () => {
  it("trims every character Rust's char::is_whitespace knows", () => {
    const spaces = ["\t", "\n", "\u000b", "\f", "\r", " ", "\u0085", "\u00a0", "\u1680", "\u2000", "\u2005", "\u200a", "\u2028", "\u2029", "\u202f", "\u205f", "\u3000"];
    for (const s of spaces) expect(rustTrim(`${s}${s}a b${s}`)).toBe("a b");
  });

  it("differs from JavaScript's trim on U+FEFF and U+0085", () => {
    expect(rustTrim("\ufeffa")).toBe("\ufeffa");
    expect("\ufeffa".trim()).toBe("a");
    expect(rustTrim("\u0085a")).toBe("a");
    expect("\u0085a".trim()).toBe("\u0085a");
    expect(rustTrim("\u200ba\u180e")).toBe("\u200ba\u180e");
  });

  it("gives an empty text for only whitespace, and keeps inner space", () => {
    expect(rustTrim(" \u3000\n ")).toBe("");
    expect(rustTrim("")).toBe("");
    expect(rustTrim("  a  b  ")).toBe("a  b");
  });
});

describe("nameLength", () => {
  it("counts code points of the trimmed name, not UTF-16 units", () => {
    expect(nameLength("  abc  ")).toBe(3);
    expect(nameLength("😀😀")).toBe(2);
    expect(nameLength("\u0085é\u3000")).toBe(1);
    expect(nameLength("\ufeffa")).toBe(2);
  });
});

describe("shortName", () => {
  it("leaves a name of up to 40 characters whole", () => {
    expect(shortName("a".repeat(40))).toBe("a".repeat(40));
    expect(shortName("Design")).toBe("Design");
  });

  it("cuts a longer one after 40 characters with an ellipsis, never inside a pair", () => {
    expect(shortName("a".repeat(41))).toBe(`${"a".repeat(40)}…`);
    expect(shortName("😀".repeat(50))).toBe(`${"😀".repeat(40)}…`);
  });
});
