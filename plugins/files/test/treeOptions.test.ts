// The tree's display options (views/treeOptions.ts) and the tree's filter (views/tree.ts).

import { describe, expect, it } from "vitest";
import { FileTree } from "../views/tree.ts";
import { entryShown, readFilter } from "../views/treeOptions.ts";

const byName = (a: string, b: string) => a.localeCompare(b, "en");
const ALL = { showIgnored: true, showHidden: true };

describe("entryShown", () => {
  it("lists everything by default", () => {
    expect(entryShown({ name: ".env", dir: false, excluded: "gitignore" }, ALL)).toBe(true);
  });

  it("leaves out an ignored entry (a glob or a .gitignore) when ignored files are off", () => {
    const off = { ...ALL, showIgnored: false };
    expect(entryShown({ name: "dist", dir: true, excluded: "gitignore" }, off)).toBe(false);
    expect(entryShown({ name: "x.log", dir: false, excluded: "exclude" }, off)).toBe(false);
    expect(entryShown({ name: "a.rs", dir: false }, off)).toBe(true);
  });

  it("leaves out a dot entry when hidden files are off, and only that", () => {
    const off = { ...ALL, showHidden: false };
    expect(entryShown({ name: ".github", dir: true }, off)).toBe(false);
    expect(entryShown({ name: "a.b", dir: false }, off)).toBe(true);
  });
});

describe("readFilter", () => {
  it("reads the kept booleans and keeps anything else on", () => {
    expect(readFilter({ showIgnored: false, showHidden: false })).toEqual({ showIgnored: false, showHidden: false });
    expect(readFilter({ showIgnored: "no" })).toEqual(ALL);
    expect(readFilter(null)).toEqual(ALL);
    expect(readFilter(3)).toEqual(ALL);
  });
});

describe("FileTree with a filter", () => {
  it("lists what the filter keeps, and lists again after refilter", () => {
    const filter = { ...ALL };
    const t = new FileTree(byName, filter);
    t.setFolder("", [
      { name: ".git", dir: true },
      { name: "src", dir: true },
      { name: "dist", dir: true, excluded: "gitignore" },
      { name: "a.rs", dir: false },
    ]);
    expect(t.rows().map((r) => r.key)).toEqual([".git", "dist", "src", "a.rs"]);
    filter.showHidden = false;
    filter.showIgnored = false;
    t.refilter();
    expect(t.rows().map((r) => r.key)).toEqual(["src", "a.rs"]);
    expect(t.indexOf("dist")).toBe(-1);
    filter.showHidden = true;
    t.refilter();
    expect(t.rows().map((r) => r.key)).toEqual([".git", "src", "a.rs"]);
  });

  it("keeps knowing a filtered folder is among its parent's entries", () => {
    const filter = { showIgnored: false, showHidden: true };
    const t = new FileTree(byName, filter);
    t.setFolder("", [{ name: "dist", dir: true, excluded: "exclude" }]);
    expect(t.rows()).toEqual([]);
    expect(t.inParent("dist")).toBe(true);
  });
});
