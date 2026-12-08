// Find in the terminal (wiki: Terminal widget, "Find"): the bar's state over a fake add-on, the
// count it shows, the throttled `find` event, the counts said only after the person's own steps,
// an invalid regular expression never reaching the add-on, and Ctrl Shift F (not Ctrl F).

import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createTerminalFind, FIND_LIMIT, findCountText, invalidQuery, NO_MATCH_OPTIONS, type FindResults, type Searcher } from "../src/terminal/find";
import { isFindKey } from "../src/terminal/input";
import { viewMatchOptionsOf } from "../src/log/args";

/** A fake add-on: records the steps, answers `count` matches and moves an index among them. */
function fakeSearcher(count: number) {
  const steps: { query: string; forward: boolean; incremental: boolean; regexp: boolean }[] = [];
  let listener: ((r: FindResults) => void) | null = null;
  let index = -1;
  let clears = 0;
  const searcher: Searcher = {
    step(query, o, forward, incremental) {
      steps.push({ query, forward, incremental, regexp: o.regexp });
      if (count > 0 && !incremental) index = forward ? (index + 1) % count : (index - 1 + count) % count;
      else if (count > 0 && index < 0) index = 0;
      listener?.({ index: count === 0 ? -1 : index, count });
    },
    clear() { clears += 1; index = -1; },
    onResults(fn) { listener = fn; return () => { listener = null; }; },
  };
  return { searcher, steps, clears: () => clears, setCount: (n: number) => { count = n; } };
}

let dispose: () => void = () => undefined;
function make() {
  const events: [string, unknown][] = [];
  const said: string[] = [];
  const find = createRoot((d) => {
    dispose = d;
    return createTerminalFind({ emit: (n, p) => { events.push([n, p]); }, say: (t) => { said.push(t); }, locale: () => "en" });
  });
  return { find, events, said };
}

beforeEach(() => { vi.useFakeTimers(); });
afterEach(() => { dispose(); vi.useRealTimers(); });

describe("the count", () => {
  const r = (index: number, count: number) => ({ index, count });
  it("says nothing without a query, the regex's fault, none, n of m, and the cap", () => {
    expect(findCountText({ query: "", invalid: false, results: r(0, 3) })).toBe("");
    expect(findCountText({ query: "(", invalid: true, results: null })).toBe("Invalid regular expression");
    expect(findCountText({ query: "x", invalid: false, results: r(-1, 0) })).toBe("No matches");
    expect(findCountText({ query: "x", invalid: false, results: r(2, 12) }, "en")).toBe("3 of 12");
    expect(findCountText({ query: "x", invalid: false, results: r(-1, 12) }, "en")).toBe("12 found");
    expect(findCountText({ query: "x", invalid: false, results: r(-1, FIND_LIMIT) }, "en")).toBe("1,000+ found");
  });
  it("knows a bad regular expression only when regexp is on", () => {
    expect(invalidQuery("(", { ...NO_MATCH_OPTIONS, regexp: true })).toBe(true);
    expect(invalidQuery("(", NO_MATCH_OPTIONS)).toBe(false);
    expect(invalidQuery("a+", { ...NO_MATCH_OPTIONS, regexp: true })).toBe(false);
  });
  it("takes only a command's boolean options, never its regexp", () => {
    expect(viewMatchOptionsOf({ caseSensitive: true, regexp: "yes", other: 1 }, false)).toEqual({ caseSensitive: true });
    expect(viewMatchOptionsOf("x", false)).toBeUndefined();
    // A view's pattern would run on the UI thread: its query is literal text, even when the person had regexps on.
    expect(viewMatchOptionsOf({ regexp: true, wholeWord: true }, true)).toEqual({ wholeWord: true, regexp: false });
    expect(viewMatchOptionsOf({ regexp: true }, false)).toBeUndefined();
  });
});

describe("the find bar", () => {
  it("searches as the query is typed, steps, and closes clearing the marks", () => {
    const { find, events } = make();
    const fake = fakeSearcher(4);
    find.attach(fake.searcher);
    find.open(undefined, undefined, true);
    expect(fake.steps).toEqual([]);
    find.setQuery("ab");
    expect(fake.steps.at(-1)).toEqual({ query: "ab", forward: true, incremental: true, regexp: false });
    expect(find.countText()).toBe("1 of 4");
    find.go(true, true);
    find.go(true, true);
    expect(find.countText()).toBe("3 of 4");
    find.go(false, true);
    expect(fake.steps.at(-1)?.forward).toBe(false);
    expect(find.countText()).toBe("2 of 4");
    find.close();
    expect(find.state().open).toBe(false);
    expect(fake.clears()).toBeGreaterThan(0);
    vi.advanceTimersByTime(300);
    expect(events.at(-1)).toEqual(["find", { query: "ab", options: NO_MATCH_OPTIONS, open: false }]);
  });

  it("never hands the add-on a bad regular expression", () => {
    const { find } = make();
    const fake = fakeSearcher(2);
    find.attach(fake.searcher);
    find.open("(a", { regexp: true }, true);
    expect(find.invalid()).toBe(true);
    expect(fake.steps).toEqual([]);
    expect(find.countText()).toBe("Invalid regular expression");
    find.toggle("regexp");
    expect(find.invalid()).toBe(false);
    expect(fake.steps.at(-1)).toMatchObject({ query: "(a", regexp: false });
  });

  it("sends `find` throttled to 250 ms, with the count once known", () => {
    const { find, events } = make();
    find.attach(fakeSearcher(7).searcher);
    find.open("a");
    find.setQuery("ab");
    find.setQuery("abc");
    const finds = () => events.filter(([n]) => n === "find").map(([, p]) => p);
    expect(finds()).toEqual([{ query: "a", options: NO_MATCH_OPTIONS, open: true }]);
    vi.advanceTimersByTime(250);
    expect(finds()).toHaveLength(2);
    expect(finds()[1]).toEqual({ query: "abc", options: NO_MATCH_OPTIONS, open: true, count: 7 });
  });

  it("says the count after the person's step only, not as output changes it or a view steps", () => {
    const { find, said } = make();
    const fake = fakeSearcher(3);
    find.attach(fake.searcher);
    find.open("x");
    expect(said).toEqual([]);
    find.go(true);
    expect(said).toEqual([]);
    find.go(true, true);
    expect(said).toEqual(["3 of 3"]);
    fake.setCount(5);
    fake.searcher.step("x", NO_MATCH_OPTIONS, true, true); // the add-on searching again after output
    expect(find.countText()).toBe("3 of 5");
    expect(said).toEqual(["3 of 3"]);
  });

  it("runs the open search again on a new xterm, and forgets the counts when it goes", () => {
    const { find } = make();
    find.open("x");
    expect(find.results()).toBeNull();
    const fake = fakeSearcher(2);
    find.attach(fake.searcher);
    expect(fake.steps).toHaveLength(1);
    expect(find.countText()).toBe("1 of 2");
    find.detach();
    expect(find.results()).toBeNull();
  });
});

describe("the keys", () => {
  const key = (k: string, mods: Partial<KeyboardEvent>) => ({ type: "keydown", key: k, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...mods });
  it("opens find on Ctrl Shift F, leaves Ctrl F to the program", () => {
    expect(isFindKey(key("F", { ctrlKey: true, shiftKey: true }))).toBe(true);
    expect(isFindKey(key("f", { metaKey: true, shiftKey: true }))).toBe(true);
    expect(isFindKey(key("f", { ctrlKey: true }))).toBe(false);
    expect(isFindKey(key("F", { ctrlKey: true, shiftKey: true, altKey: true }))).toBe(false);
  });
});

