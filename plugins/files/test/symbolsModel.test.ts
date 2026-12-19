// The symbols the view keeps (views/symbolsModel.ts): the editor's `symbols` event read leniently,
// the chain of symbols at a position, the Outline's tree (open until closed, kept across edits),
// and Files' `symbols.search` answer read.

import { describe, expect, it } from "vitest";
import { Outline, pathAt, readSymbols, readWorkspaceSymbols } from "../views/symbolsModel.ts";

const at = (line: number, col = 0) => ({ line, col });
const range = (a: [number, number], b: [number, number]) => ({ from: at(...a), to: at(...b) });

const EVENT = {
  items: [
    {
      name: "A", kind: "class", range: range([1, 0], [6, 1]), selection: range([1, 6], [1, 7]),
      children: [
        { name: "run", kind: "method", detail: "()", range: range([2, 2], [4, 3]), selection: range([2, 2], [2, 5]) },
        { name: "run", kind: "method", range: range([5, 2], [5, 20]) },
      ],
    },
    { name: "free", kind: "function", range: range([8, 0], [9, 1]), selection: range([8, 9], [8, 13]) },
  ],
};

describe("readSymbols", () => {
  it("reads the nested items, keyed by their path of names, the nth of equal names told apart", () => {
    const nodes = readSymbols(EVENT);
    expect(nodes?.map((n) => n.key)).toEqual(["/A#1", "/free#1"]);
    expect(nodes?.[0]?.children.map((n) => n.key)).toEqual(["/A#1/run#1", "/A#1/run#2"]);
    expect(nodes?.[0]).toMatchObject({ name: "A", kind: "class", line: 1, col: 6 });
    // No selection: the name is where the range starts.
    expect(nodes?.[0]?.children[1]).toMatchObject({ line: 5, col: 2 });
    expect(nodes?.[0]?.children[0]?.detail).toBe("()");
  });

  it("is null for what is not an event, and leaves out an item that is not a symbol", () => {
    expect(readSymbols(null)).toBeNull();
    expect(readSymbols({ items: "x" })).toBeNull();
    const bad = [null, 4, { name: "", kind: "class", range: range([1, 0], [1, 1]) }, { name: "k", kind: "weird", range: range([1, 0], [1, 1]) }, { name: "n", kind: "class" }, { name: "p", kind: "class", range: { from: at(0, 0), to: at(1, 1) } }, { name: "ok", kind: "class", range: range([1, 0], [1, 1]) }];
    expect(readSymbols({ items: bad })?.map((n) => n.name)).toEqual(["ok"]);
  });

  it("cuts a runaway nesting", () => {
    let item: Record<string, unknown> = { name: "leaf", kind: "class", range: range([1, 0], [1, 1]) };
    for (let i = 0; i < 60; i++) item = { name: `n${i}`, kind: "class", range: range([1, 0], [1, 1]), children: [item] };
    let depth = 0;
    for (let n = readSymbols({ items: [item] })?.[0]; n; n = n.children[0]) depth++;
    expect(depth).toBeLessThanOrEqual(26);
  });
});

describe("pathAt", () => {
  const nodes = readSymbols(EVENT) ?? [];

  it("is the symbols holding the position, outermost first", () => {
    expect(pathAt(nodes, 3, 4).map((n) => n.name)).toEqual(["A", "run"]);
    expect(pathAt(nodes, 8, 12).map((n) => n.name)).toEqual(["free"]);
    expect(pathAt(nodes, 1, 0).map((n) => n.name)).toEqual(["A"]);
  });

  it("is empty outside every symbol", () => {
    expect(pathAt(nodes, 7, 0)).toEqual([]);
    expect(pathAt(nodes, 10, 0)).toEqual([]);
  });
});

describe("Outline", () => {
  const made = () => {
    const outline = new Outline();
    outline.set(readSymbols(EVENT) ?? []);
    return outline;
  };

  it("lists every node, open, in order", () => {
    const outline = made();
    expect(outline.rows().map((r) => [r.node.name, r.depth, r.expandable, r.expanded])).toEqual([
      ["A", 0, true, true], ["run", 1, false, false], ["run", 1, false, false], ["free", 0, false, false],
    ]);
    expect(outline.count).toBe(4);
  });

  it("keeps a node closed across new symbols", () => {
    const outline = made();
    outline.setOpen("/A#1", false);
    expect(outline.rows().map((r) => r.node.name)).toEqual(["A", "free"]);
    outline.set(readSymbols(EVENT) ?? []);
    expect(outline.rows().map((r) => r.node.name)).toEqual(["A", "free"]);
    outline.setOpen("/A#1", true);
    expect(outline.rows()).toHaveLength(4);
  });

  it("finds the row of the cursor, a closed parent standing for what it hides", () => {
    const outline = made();
    expect(outline.keyAt(3, 0)).toBe("/A#1/run#1");
    expect(outline.keyAt(7, 0)).toBeNull();
    outline.setOpen("/A#1", false);
    expect(outline.keyAt(3, 0)).toBe("/A#1");
  });

  it("is empty with no symbols", () => {
    const outline = made();
    outline.set([]);
    expect(outline.rows()).toEqual([]);
    expect(outline.count).toBe(0);
  });
});

describe("readWorkspaceSymbols", () => {
  it("reads the items, dropping what is not a symbol", () => {
    const items = [
      { name: "parse", kind: "function", path: "src/a.ts", line: 12, col: 4, container: "Parser" },
      { name: "x", kind: "variable", path: "b.ts", line: 1 },
      { name: "", kind: "function", path: "a.ts", line: 1 },
      { name: "bad", kind: "weird", path: "a.ts", line: 1 },
      { name: "line", kind: "class", path: "a.ts", line: 0 },
      { name: "nopath", kind: "class", line: 1 },
      "x",
    ];
    expect(readWorkspaceSymbols({ items })).toEqual([
      { name: "parse", kind: "function", path: "src/a.ts", line: 12, col: 4, container: "Parser" },
      { name: "x", kind: "variable", path: "b.ts", line: 1 },
    ]);
  });

  it("is null for an answer that is not { items }", () => {
    expect(readWorkspaceSymbols(null)).toBeNull();
    expect(readWorkspaceSymbols({ items: 3 })).toBeNull();
    expect(readWorkspaceSymbols({ items: [], errors: [1] })).toEqual([]);
  });
});
