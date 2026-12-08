// The data-display components' readers (ui/lib/data/dataModel.ts, plugins/components.ts) and the
// tree's checks of their records: a key-value pair only in its list, an action row only in a card,
// a list row also in an item list.

import { describe, expect, it } from "vitest";
import { MAX_FINDINGS } from "@papote/plugin";
import { tableColumnsOf } from "../src/plugins/components";
import { ViewTree } from "../src/plugins/tree";
import {
  ariaSortOf, compareSortKeys, findingGroupsOf, itemSortOf, itemSortOptionsOf, nextSort, rowWindow, severityCounts, tableSortOf,
} from "../src/ui/lib/data/dataModel";

const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: unknown[] = []) => ({
  id, kind: "element", tag, props, events: [], children,
});
const insert = (node: unknown) => ({ op: "insert", parent: "~", index: 0, node });

describe("a table's sort", () => {
  it("reads a column and a direction, and nothing else", () => {
    expect(tableSortOf({ column: 2, dir: "desc" })).toEqual({ column: 2, dir: "desc" });
    for (const bad of [null, "x", [], { column: -1, dir: "asc" }, { column: 1.5, dir: "asc" }, { column: 1, dir: "up" }, { dir: "asc" }]) {
      expect(tableSortOf(bad)).toBeNull();
    }
  });

  it("asks for ascending first, then flips, and says aria-sort for the sorted column only", () => {
    expect(nextSort(null, 1)).toEqual({ column: 1, dir: "asc" });
    expect(nextSort({ column: 1, dir: "asc" }, 1)).toEqual({ column: 1, dir: "desc" });
    expect(nextSort({ column: 1, dir: "desc" }, 1)).toEqual({ column: 1, dir: "asc" });
    expect(nextSort({ column: 1, dir: "asc" }, 0)).toEqual({ column: 0, dir: "asc" });
    expect([ariaSortOf({ column: 1, dir: "asc" }, 1), ariaSortOf({ column: 1, dir: "desc" }, 1), ariaSortOf({ column: 1, dir: "asc" }, 0), ariaSortOf(null, 0)]).toEqual([
      "ascending", "descending", "none", "none",
    ]);
  });

  it("keeps sortable and hideBelow on a column only when the view asked and the value is valid", () => {
    expect(tableColumnsOf([{ label: "A", sortable: true, hideBelow: "wide" }, { label: "B", sortable: "yes", hideBelow: "narrow" }])).toEqual([
      { label: "A", align: "start", sortable: true, hideBelow: "wide" },
      { label: "B", align: "start" },
    ]);
  });
});

describe("the window of a virtual table", () => {
  it("draws the rows in view and a margin, and stands for the others with heights", () => {
    expect(rowWindow(1000, 3200, 320, 32, 5)).toEqual({ from: 95, to: 115, before: 95 * 32, after: 885 * 32 });
  });

  it("clamps to the rows there are, and copes with a box not measured yet", () => {
    expect(rowWindow(10, 0, 0, 32, 8)).toEqual({ from: 0, to: 8, before: 0, after: 64 });
    expect(rowWindow(3, 9999, 100, 32)).toEqual({ from: 3, to: 3, before: 96, after: 0 });
    expect(rowWindow(Number.NaN, Number.NaN, Number.NaN, 0)).toEqual({ from: 0, to: 0, before: 0, after: 0 });
  });
});

describe("a findings list's groups", () => {
  const items = [
    { key: "a", severity: "hint", message: "h" },
    { key: "b", severity: "error", message: "e", source: "lint", location: { path: "a.ts", line: 3, column: 0 } },
    { key: "c", severity: "bogus", message: "i" },
    { key: "d", severity: "error", message: "e2" },
    { key: "", severity: "error", message: "no key" },
  ];

  it("orders each group worst first, keeping the view's order among equals, and drops what has no key", () => {
    const [group] = findingGroupsOf([{ key: "g", label: "a.ts", items }]);
    expect(group?.items.map((f) => f.key)).toEqual(["b", "d", "c", "a"]);
    expect(group?.items[0]).toEqual({ key: "b", severity: "error", message: "e", source: "lint", location: { path: "a.ts", line: 3 } });
    expect(group?.items.find((f) => f.key === "c")?.severity).toBe("info");
  });

  it("reads nothing from a value that is not a list, and drops a group without a key", () => {
    expect(findingGroupsOf("x")).toEqual([]);
    expect(findingGroupsOf([null, { label: "x", items: [] }, { key: "k", items: "no" }])).toEqual([{ key: "k", label: "", items: [] }]);
  });

  it("draws at most MAX_FINDINGS findings in all", () => {
    const many = Array.from({ length: MAX_FINDINGS }, (_, i) => ({ key: String(i), severity: "info", message: "m" }));
    const groups = findingGroupsOf([{ key: "1", items: many }, { key: "2", items: many }]);
    expect(groups.reduce((n, g) => n + g.items.length, 0)).toBe(MAX_FINDINGS);
  });

  it("keeps at most MAX_FINDINGS groups, and one group per key", () => {
    const empty = Array.from({ length: MAX_FINDINGS + 50 }, (_, i) => ({ key: String(i), items: [] }));
    expect(findingGroupsOf(empty)).toHaveLength(MAX_FINDINGS);
    expect(findingGroupsOf([{ key: "a", label: "first" }, { key: "a", label: "again" }]).map((g) => g.label)).toEqual(["first"]);
  });

  it("counts the severities present, the worst first", () => {
    const [group] = findingGroupsOf([{ key: "g", items }]);
    expect(severityCounts(group?.items ?? [])).toEqual([{ severity: "error", count: 2 }, { severity: "info", count: 1 }, { severity: "hint", count: 1 }]);
  });
});

describe("an item list's sort", () => {
  it("keeps the first option of each id, labelled by its id when it has no label", () => {
    expect(itemSortOptionsOf([{ id: "name", label: "Name" }, { id: "name", label: "Again" }, { id: "when" }, { label: "no id" }, 3])).toEqual([
      { id: "name", label: "Name" },
      { id: "when", label: "when" },
    ]);
    expect(itemSortOf({ id: "name", dir: "desc" })).toEqual({ id: "name", dir: "desc" });
    expect(itemSortOf({ id: "name", dir: "x" })).toBeNull();
    expect(itemSortOf(null)).toBeNull();
  });

  it("compares numbers by value, text by the locale with numbers inside, and a missing key last", () => {
    expect(compareSortKeys(2, 10)).toBeLessThan(0);
    expect(compareSortKeys("file2", "file10")).toBeLessThan(0);
    expect(compareSortKeys("a", "B")).toBeLessThan(0);
    expect(compareSortKeys(undefined, 1)).toBeGreaterThan(0);
    expect(compareSortKeys(undefined, undefined)).toBe(0);
  });
});

describe("the tree's rules for the data components", () => {
  it("takes a key-value pair only in its list, an action row only in a card, and a list row in an item list", () => {
    const tree = new ViewTree();
    expect(tree.apply([insert(el("kv", "ui-kv", {}, [el("p", "ui-kv-item", { label: "Path" })]))])).toEqual([]);
    expect(tree.apply([insert(el("lone", "ui-kv-item", { label: "x" }))])[0]).toMatchObject({ code: "bad-node", node: "lone" });
    expect(tree.apply([insert(el("kv2", "ui-kv", {}, [el("t", "ui-text")]))])[0]).toMatchObject({ code: "bad-node" });
    expect(tree.apply([insert(el("card", "ui-card", { title: "T" }, [el("a", "ui-card-actions"), el("t2", "ui-text")]))])).toEqual([]);
    expect(tree.apply([insert(el("acts", "ui-card-actions"))])[0]).toMatchObject({ code: "bad-node", node: "acts" });
    expect(tree.apply([insert(el("il", "ui-item-list", { label: "Runs" }, [el("r", "ui-list-item", { key: "a" }, [el("l", "ui-link", { href: "/x" })])]))])).toEqual([]);
    expect(tree.apply([insert(el("il2", "ui-item-list", { label: "x" }, [el("t3", "ui-text")]))])[0]).toMatchObject({ code: "bad-node" });
  });

  it("refuses a prop a data component does not have", () => {
    const tree = new ViewTree();
    expect(tree.apply([insert(el("s", "ui-stat", { label: "a", value: "1", color: "red" }))])[0]).toMatchObject({ code: "bad-prop" });
    expect(tree.apply([insert(el("t", "ui-table", { label: "a", columns: [], sort: { column: 0, dir: "asc" }, selectable: true }))])).toEqual([]);
  });
});
