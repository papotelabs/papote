// A search query cut into tokens (state/queryTokens.ts): the quoted fields, the words, the white
// space that parts them, and long hostile queries, read in one pass.

import { describe, expect, it } from "vitest";
import { queryTokens } from "../src/state/queryTokens";

const texts = (query: string) => queryTokens(query).map((t) => t.text);

describe("a query's tokens", () => {
  it("are the words between spaces, none for an empty or blank query", () => {
    expect(queryTokens("")).toEqual([]);
    expect(queryTokens(" \t\n\r ")).toEqual([]);
    expect(queryTokens("  pill  tag:ui\n#diet ")).toEqual([{ text: "pill" }, { text: "tag:ui" }, { text: "#diet" }]);
  });

  it("part words at any Unicode white space, and only there", () => {
    expect(texts("a\u3000b\u00a0c\ufeffd\u2028e")).toEqual(["a", "b", "c", "d", "e"]);
    expect(texts("a\u200bb 😀")).toEqual(["a\u200bb", "😀"]);
  });

  it("read a quoted field whole, spaces and newlines in it, an empty one too", () => {
    expect(queryTokens('title:"two  words" x')).toEqual([
      { text: 'title:"two  words"', name: "title", value: "two  words" },
      { text: "x" },
    ]);
    expect(queryTokens('title:""')).toEqual([{ text: 'title:""', name: "title", value: "" }]);
    expect(queryTokens('tag:"a\nb"')).toEqual([{ text: 'tag:"a\nb"', name: "tag", value: "a\nb" }]);
    // Letters in any case, and those that fold to one, as `[a-z]` with `iu`.
    expect(queryTokens('Ti\u212a:"v"')[0]).toEqual({ text: 'Ti\u212a:"v"', name: "Ti\u212a", value: "v" });
  });

  it("end a quoted field at its closing quote, and the next token starts right after", () => {
    expect(texts('a:"b"c')).toEqual(['a:"b"', "c"]);
    expect(texts('a:"b c"d:"e"')).toEqual(['a:"b c"', 'd:"e"']);
  });

  it("are words when the field is not one: no closing quote, no letters before it, a quote too early", () => {
    expect(texts('title:"two words')).toEqual(['title:"two', "words"]);
    expect(texts('1a:"x" b')).toEqual(['1a:"x"', "b"]);
    expect(texts('x"a:"b" c')).toEqual(['x"a:"b"', "c"]);
    expect(texts(':"x"')).toEqual([':"x"']);
    expect(texts('a-b:"x y"')).toEqual(['a-b:"x', 'y"']);
  });

  it("read long hostile queries in full", () => {
    const unclosed = queryTokens(`a:"${"b ".repeat(50_000)}`);
    expect(unclosed).toHaveLength(50_000);
    expect(unclosed[0]).toEqual({ text: 'a:"b' });
    expect(unclosed.slice(1).every((t) => t.text === "b")).toBe(true);
    expect(texts(`${"a".repeat(100_000)}:`)).toEqual([`${"a".repeat(100_000)}:`]);
    const chained = queryTokens('x:"'.repeat(33_334));
    expect(chained).toHaveLength(16_667);
    expect(chained.every((t) => t.text === 'x:"x:"' && t.value === "x:")).toBe(true);
    expect(texts(" ".repeat(100_000))).toEqual([]);
  });
});
