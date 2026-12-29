import { describe, expect, it } from "vitest";
import { SearchResults, lineKey } from "../views/searchModel.ts";

describe("SearchResults", () => {
  it("shows counts per file first, then a file's lines once open and listed", () => {
    const r = new SearchResults();
    r.set([{ path: "a.rs", count: 2 }, { path: "b.rs", count: 1 }]);
    expect(r.rows().map((x) => [x.key, x.depth, x.count])).toEqual([["a.rs", 0, 2], ["b.rs", 0, 1]]);
    r.setOpen("a.rs", true);
    expect(r.rows()).toHaveLength(2);
    r.setLines("a.rs", [{ line: 3, text: "x" }], 1);
    expect(r.rows().map((x) => x.key)).toEqual(["a.rs", lineKey("a.rs", 3), "a.rs\u0000more", "b.rs"]);
    expect(r.row(lineKey("a.rs", 3))?.line).toBe(3);
    expect(r.rows()[2]?.more).toBe(1);
    r.setOpen("a.rs", false);
    expect(r.rows().map((x) => x.key)).toEqual(["a.rs", "b.rs"]);
  });

  it("closes every file at once, keeping the lines listed for when one opens again", () => {
    const r = new SearchResults();
    r.set([{ path: "a.rs", count: 1 }, { path: "b.rs", count: 1 }]);
    expect(r.size).toBe(2);
    r.setLines("a.rs", [{ line: 1, text: "x" }]);
    r.setOpen("a.rs", true);
    r.setOpen("b.rs", true);
    r.closeAll();
    expect(r.rows().map((x) => [x.key, x.expanded])).toEqual([["a.rs", false], ["b.rs", false]]);
    expect(r.listed("a.rs")).toBe(true);
    r.setOpen("a.rs", true);
    expect(r.rows().map((x) => x.key)).toEqual(["a.rs", lineKey("a.rs", 1), "b.rs"]);
  });

  it("forgets every line with new counts", () => {
    const r = new SearchResults();
    r.set([{ path: "a.rs", count: 1 }]);
    r.setLines("a.rs", []);
    r.set([{ path: "a.rs", count: 1 }]);
    expect(r.listed("a.rs")).toBe(false);
    expect(r.rows().map((x) => x.expanded)).toEqual([false]);
  });
});
