import { describe, expect, it } from "vitest";
import { ViewTree } from "../src/plugins/tree";
import { MAX_ROWS, countOf, drawnIndexes, listKeyAction, moveFocus, parentIndex, scrollTopFor, selectionAfter, typeaheadAmong, windowOf, type ListKeyInput } from "../src/ui/lib/virtual";

describe("the list window", () => {
  it("asks for the rows in view and one screen on each side", () => {
    const win = windowOf(22 * 1000, 220, 22, 50_000);
    expect(win).toEqual({ first: 1000, last: 1011, from: 990, to: 1021 });
    expect(drawnIndexes(win, 50_000)).toHaveLength(11 + 12);
  });

  it("stays within the list at its ends and when empty", () => {
    expect(windowOf(0, 220, 22, 5)).toEqual({ first: 0, last: 5, from: 0, to: 5 });
    expect(windowOf(0, 220, 22, 0)).toEqual({ first: 0, last: 0, from: 0, to: 0 });
    expect(drawnIndexes(windowOf(0, 220, 22, 0), 0)).toEqual([]);
  });

  it("caps a count and refuses what is not one", () => {
    expect(countOf(50_000)).toBe(50_000);
    expect(countOf(10_000_000)).toBe(MAX_ROWS);
    expect(countOf(-3)).toBe(0);
    expect(countOf("12")).toBe(0);
  });
});

describe("keys among rows", () => {
  it("moves without wrapping, by a page and to the ends", () => {
    expect(moveFocus("ArrowDown", 4, 10, 5)).toBe(5);
    expect(moveFocus("ArrowDown", 9, 10, 5)).toBe(9);
    expect(moveFocus("ArrowUp", -1, 10, 5)).toBe(0);
    expect(moveFocus("PageDown", 0, 100, 10)).toBe(9);
    expect(moveFocus("End", 0, 50_000, 10)).toBe(49_999);
    expect(moveFocus("Home", 7, 10, 5)).toBe(0);
    expect(moveFocus("a", 0, 10, 5)).toBeNull();
    expect(moveFocus("ArrowDown", 0, 0, 5)).toBeNull();
  });

  it("climbs to the folder of a row among held rows only", () => {
    const depths = [0, 1, 2, 2, 1];
    expect(parentIndex(3, (i) => depths[i])).toBe(1);
    expect(parentIndex(4, (i) => depths[i])).toBe(0);
    expect(parentIndex(0, (i) => depths[i])).toBeNull();
    expect(parentIndex(3, (i) => (i === 2 ? undefined : depths[i]))).toBeNull();
  });

  it("types ahead among held rows after focus, wrapping", () => {
    const labels = ["alpha", "beta", "Bravo", "été"];
    const at = (i: number) => labels[i] ?? "";
    expect(typeaheadAmong([0, 1, 2, 3], 1, "b", at)).toBe(2);
    expect(typeaheadAmong([0, 1, 2, 3], 2, "b", at)).toBe(1);
    expect(typeaheadAmong([0, 1, 2, 3], 0, "ete", at)).toBe(3);
    expect(typeaheadAmong([0, 1, 2, 3], 0, "zz", at)).toBeNull();
  });

  it("scrolls a row into view only when needed", () => {
    expect(scrollTopFor(9, "nearest", 0, 220, 22)).toBeNull();
    expect(scrollTopFor(20, "nearest", 0, 220, 22)).toBe(22 * 21 - 220);
    expect(scrollTopFor(2, "nearest", 220, 220, 22)).toBe(44);
    expect(scrollTopFor(100, "start", 0, 220, 22)).toBe(2200);
  });
});

describe("selection", () => {
  const keyAt = (i: number) => (i === 5 ? undefined : `k${String(i)}`);
  const base = { selected: ["k1"], anchor: 1, keyAt };

  it("takes one row on a plain press, and in a single-select list always", () => {
    expect(selectionAfter({ ...base, index: 3, key: "k3", ctrl: false, shift: false, multiselect: true })).toEqual({ selected: ["k3"], anchor: 3 });
    expect(selectionAfter({ ...base, index: 3, key: "k3", ctrl: true, shift: true, multiselect: false })).toEqual({ selected: ["k3"], anchor: 3 });
  });

  it("toggles with Ctrl and takes the range from the anchor with Shift, skipping rows not held", () => {
    expect(selectionAfter({ ...base, index: 1, key: "k1", ctrl: true, shift: false, multiselect: true }).selected).toEqual([]);
    expect(selectionAfter({ ...base, index: 6, key: "k6", ctrl: false, shift: true, multiselect: true })).toEqual({ selected: ["k1", "k2", "k3", "k4", "k6"], anchor: 1 });
    expect(selectionAfter({ ...base, selected: ["k9"], index: 2, key: "k2", ctrl: true, shift: true, multiselect: true }).selected).toEqual(["k9", "k1", "k2"]);
  });

  it("drops a selection the view sets for an older change than the person's latest", () => {
    const tree = new ViewTree();
    tree.apply([{ op: "insert", parent: "~", index: 0, node: { id: "l", kind: "element", tag: "ui-list", props: { count: 3, label: "L" }, events: ["select"], children: [] } }]);
    const seq = tree.select("l", ["a"]);
    tree.select("l", ["b"]);
    tree.apply([{ op: "prop", id: "l", name: "selected", value: ["x"], seq }]);
    const node = tree.nodes.l;
    expect(node?.kind === "element" ? node.props.selected : null).toEqual(["b"]);
    tree.apply([{ op: "prop", id: "l", name: "selected", value: ["y"], seq: seq + 1 }]);
    expect(node?.kind === "element" ? node.props.selected : null).toEqual(["y"]);
  });

  it("refuses a row outside a list and anything but rows in one", () => {
    const tree = new ViewTree();
    const refused = tree.apply([
      { op: "insert", parent: "~", index: 0, node: { id: "r", kind: "element", tag: "ui-list-item", props: { index: 0, key: "a" }, events: [], children: [] } },
      { op: "insert", parent: "~", index: 0, node: { id: "t", kind: "element", tag: "ui-tree", props: { count: 1, label: "T" }, events: [], children: [
        { id: "x", kind: "element", tag: "ui-text", props: {}, events: [], children: [] },
      ] } },
    ]);
    expect(refused.map((r) => r.code)).toEqual(["bad-node", "bad-node"]);
  });
});

describe("a key on a virtual list", () => {
  const base: ListKeyInput = {
    key: "", ctrl: false, meta: false, shift: false, alt: false, at: 2, count: 10, page: 5,
    tree: false, multiselect: false, typeahead: true, held: true, typing: false,
  };
  const act = (over: Partial<ListKeyInput>) => listKeyAction({ ...base, ...over });

  it("moves the focus and the selection with it", () => {
    expect(act({ key: "ArrowDown" })).toEqual({ kind: "move", to: 3, select: true, extend: false });
    expect(act({ key: "End", shift: true })).toEqual({ kind: "move", to: 9, select: true, extend: false });
    expect(act({ key: "End", shift: true, multiselect: true })).toEqual({ kind: "move", to: 9, select: true, extend: true });
  });
  it("moves the focus alone with Ctrl or Cmd in a multiselect list, not with Ctrl+Shift", () => {
    expect(act({ key: "ArrowUp", ctrl: true, multiselect: true })).toEqual({ kind: "move", to: 1, select: false, extend: false });
    expect(act({ key: "ArrowUp", meta: true, multiselect: true })).toMatchObject({ select: false });
    expect(act({ key: "ArrowUp", ctrl: true, shift: true, multiselect: true })).toMatchObject({ select: true, extend: true });
    expect(act({ key: "ArrowUp", ctrl: true })).toMatchObject({ select: true });
  });
  it("leaves every key with Alt to someone else", () => {
    for (const key of ["ArrowDown", "ArrowRight", "Enter", " ", "a"]) expect(act({ key, alt: true, tree: true })).toBeNull();
  });
  it("opens and climbs a tree with the side arrows, on a held row, without Ctrl", () => {
    expect(act({ key: "ArrowRight", tree: true })).toEqual({ kind: "tree" });
    expect(act({ key: "ArrowLeft", tree: true })).toEqual({ kind: "tree" });
    expect(act({ key: "ArrowLeft" })).toBeNull();
    expect(act({ key: "ArrowLeft", tree: true, held: false })).toBeNull();
    expect(act({ key: "ArrowLeft", tree: true, ctrl: true })).toBeNull();
    expect(act({ key: "ArrowLeft", tree: true, meta: true })).toBeNull();
  });
  it("activates a held row with Enter, whatever Ctrl and Shift", () => {
    expect(act({ key: "Enter" })).toEqual({ kind: "activate" });
    expect(act({ key: "Enter", ctrl: true, shift: true })).toEqual({ kind: "activate" });
    expect(act({ key: "Enter", held: false })).toBeNull();
  });
  it("selects with Space, unless a type-ahead search is under way", () => {
    expect(act({ key: " " })).toEqual({ kind: "select", extend: false });
    expect(act({ key: " ", shift: true, multiselect: true })).toEqual({ kind: "select", extend: true });
    expect(act({ key: " ", held: false })).toEqual({ kind: "select", extend: false });
    expect(act({ key: " ", typing: true })).toEqual({ kind: "typeahead" });
    expect(act({ key: " ", at: -1 })).toBeNull();
  });
  it("types ahead with a letter, without Ctrl or Cmd, when the list allows it", () => {
    expect(act({ key: "b" })).toEqual({ kind: "typeahead" });
    expect(act({ key: "b", shift: true })).toEqual({ kind: "typeahead" });
    expect(act({ key: "b", ctrl: true })).toBeNull();
    expect(act({ key: "b", meta: true })).toBeNull();
    expect(act({ key: "b", typeahead: false })).toBeNull();
    expect(act({ key: "F2" })).toBeNull();
  });
  it("has nothing to move in an empty list", () => {
    expect(act({ key: "ArrowDown", count: 0, at: -1, held: false })).toBeNull();
  });
});
