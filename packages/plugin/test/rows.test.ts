import { describe, expect, it } from "vitest";
import { COMPONENTS, type WorkerMessage } from "../src/index.js";
import { createView, virtualRows } from "../src/view/index.js";

function setup(total: number, margin = 0) {
  const sent: WorkerMessage[] = [];
  const view = createView({ postMessage: (m) => { sent.push(m); }, addEventListener: () => undefined });
  let count = total;
  const rows = virtualRows(view, () => count, (i) => view.el("ui-list-item", { index: i, key: `f${i}`, label: `file ${i}` }), { margin });
  const list = view.el("ui-tree", { count, label: "Files" });
  rows.attach(list);
  return { rows, list, setCount: (n: number) => { count = n; } };
}

describe("virtualRows", () => {
  it("inserts the asked rows, appended in child order", () => {
    const { rows } = setup(50_000);
    const records = rows.range(100, 104);
    expect(records.map((r) => r.op)).toEqual(["insert", "insert", "insert", "insert"]);
    expect(records.map((r) => (r.op === "insert" ? r.index : -1))).toEqual([0, 1, 2, 3]);
    expect(rows.held()).toEqual([100, 101, 102, 103]);
  });

  it("removes rows out of the range and its margin, at their child positions, last first", () => {
    const { rows } = setup(1000, 1);
    rows.range(10, 14);
    const records = rows.range(13, 16);
    // 10 and 11 go (out of 12..17), 12 stays in the margin; 14 and 15 come.
    expect(records.flatMap((r) => (r.op === "remove" ? [r.index] : []))).toEqual([1, 0]);
    expect(rows.held()).toEqual([12, 13, 14, 15]);
  });

  it("clamps a range to the count and redraws on refresh", () => {
    const { rows, setCount } = setup(5);
    rows.range(3, 40);
    expect(rows.held()).toEqual([3, 4]);
    setCount(4);
    const records = rows.refresh();
    expect(records.filter((r) => r.op === "remove")).toHaveLength(2);
    expect(rows.held()).toEqual([3]);
  });

  it("replaces one held row on update and ignores one it does not hold", () => {
    const { rows } = setup(10);
    rows.range(0, 3);
    expect(rows.update(1).map((r) => r.op)).toEqual(["remove", "insert"]);
    expect(rows.held()).toEqual([0, 2, 1]);
    expect(rows.update(7)).toEqual([]);
  });

  it("refuses to serve rows before attach", () => {
    const view = createView({ postMessage: () => undefined, addEventListener: () => undefined });
    const rows = virtualRows(view, () => 3, (i) => view.el("ui-list-item", { index: i, key: String(i) }));
    expect(() => rows.range(0, 1)).toThrow(/attach/);
  });
});

describe("the list components", () => {
  it("keeps rows inside lists and trees only, and lists to rows only", () => {
    expect(COMPONENTS["ui-list"]).toMatchObject({ only: ["ui-list-item"], children: true });
    expect(COMPONENTS["ui-tree"].events).toEqual(expect.arrayContaining(["range", "select", "activate", "toggle", "contextmenu", "key"]));
    expect(COMPONENTS["ui-list-item"]).toMatchObject({ within: ["ui-list", "ui-tree", "ui-item-list"], events: [] });
    expect(COMPONENTS["ui-stack"].props).toContain("scope");
  });
});
