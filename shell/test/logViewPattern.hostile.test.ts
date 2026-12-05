// A view's `filter.set` and `find.open` never run a regular expression: the match runs on the UI
// thread, where a backtracking pattern (`(a+)+$` over "aaaa…!") would hang the window. A view's
// pattern is literal text; only the person's toolbar turns regular expressions on.

import { describe, expect, it } from "vitest";
import { viewFilterOf, viewFindOf, viewMatchOptionsOf } from "../src/log/args";
import { LogFilter } from "../src/log/filter";
import { compile, isQuery, matchLines } from "../src/log/match";

const EVIL = "(a+)+$";

describe("a view's pattern for a log", () => {
  it("drops `regexp: true` and sets the text as literal", () => {
    expect(viewFilterOf({ text: EVIL, options: { regexp: true, caseSensitive: true } })).toEqual({
      text: EVIL,
      options: { caseSensitive: true, regexp: false },
    });
    expect(viewFindOf({ query: EVIL, options: { regexp: true } })).toEqual({ query: EVIL, options: { regexp: false } });
  });

  it("cannot turn regular expressions on over a text already there", () => {
    expect(viewFilterOf({ options: { regexp: true } })).toEqual({});
    expect(viewFindOf({ options: { regexp: true, wholeWord: true } })).toEqual({ options: { wholeWord: true } });
    expect(viewMatchOptionsOf("not an object", false)).toBeUndefined();
  });

  it("matches the pattern as text, at once, over lines that would make it backtrack", () => {
    const filter = new LogFilter();
    const next = viewFilterOf({ text: EVIL, options: { regexp: true } });
    filter.set({ text: next.text ?? "", options: { caseSensitive: false, wholeWord: false, regexp: false, ...next.options }, levels: [] });
    expect(filter.filter.options.regexp).toBe(false);

    const query = compile(EVIL, filter.filter.options);
    expect(isQuery(query)).toBe(true);
    if (!isQuery(query)) return;
    const lines = Array.from({ length: 200 }, () => `${"a".repeat(40)}!`);
    const started = performance.now();
    expect(matchLines(lines, lines.map((_, i) => i + 1), query)).toEqual([]);
    expect(performance.now() - started).toBeLessThan(1000);
    expect(matchLines([`x ${EVIL} y`], [7], query)).toEqual([{ line: 7, from: 2, to: 2 + EVIL.length }]);
  });
});
