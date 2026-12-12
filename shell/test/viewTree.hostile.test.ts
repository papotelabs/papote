// A hostile view's mutation records: prototype-named ids and props, markup as text, nesting past
// the cap one insert at a time, too many nodes, records of the wrong shape. Each is refused or
// kept as plain data; none throws or reaches outside the tree.

import { describe, expect, it } from "vitest";
import { MAX_DEPTH, parseRecord, parseWorkerMessage } from "../src/plugins/protocol";
import { MAX_NODES, ViewTree } from "../src/plugins/tree";

const text = (id: string, data: string) => ({ id, kind: "text", data });
const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: unknown[] = [], events: string[] = []) => ({
  id, kind: "element", tag, props, events, children,
});
const insert = (parent: string, index: number, node: unknown) => ({ op: "insert", parent, index, node });

/** A chain of `n` stacks, each the only child of the one before. */
function chain(n: number, prefix = "n"): unknown {
  let node: unknown = el(`${prefix}${n - 1}`, "ui-stack");
  for (let i = n - 2; i >= 0; i--) node = el(`${prefix}${i}`, "ui-stack", {}, [node]);
  return node;
}

const proto = Object.prototype as unknown as Record<string, unknown>;

describe("ViewTree: prototype names", () => {
  it("refuses records that name Object's own properties as nodes, and throws for none", () => {
    const tree = new ViewTree();
    tree.apply([insert("~", 0, el("b", "ui-button", {}, [text("bt", "Go")], ["press"]))]);
    const names = ["__proto__", "constructor", "toString", "hasOwnProperty", "prototype", "valueOf"];
    for (const name of names) {
      const refused = tree.apply([
        insert(name, 0, el(`x-${name}`, "ui-text")),
        { op: "remove", parent: name, index: 0 },
        { op: "text", id: name, data: "x" },
        { op: "prop", id: name, name: "tone", value: "danger" },
        { op: "prop", id: "b", name, value: "x" },
      ]);
      expect(refused.map((r) => r.code), name).toEqual(["bad-node", "bad-node", "bad-node", "bad-node", "bad-prop"]);
    }
    expect(tree.rootChildren).toEqual(["b"]);
    expect(proto.tone).toBeUndefined();
    expect(tree.listens("__proto__", "press")).toBe(false);
    expect(tree.listens("constructor", "press")).toBe(false);
  });

  it("refuses a node whose id is a prototype name, rather than replacing Object's", () => {
    const tree = new ViewTree();
    const refused = tree.apply([insert("~", 0, el("constructor", "ui-text")), insert("~", 0, el("__proto__", "ui-text"))]);
    expect(refused.map((r) => r.code)).toEqual(["bad-node", "bad-node"]);
    expect(typeof ({}).constructor).toBe("function");
  });

  it("refuses an own __proto__ prop of a cloned message, and pollutes nothing", () => {
    const tree = new ViewTree();
    const node = JSON.parse('{"id":"t","kind":"element","tag":"ui-text","props":{"__proto__":{"polluted":true}},"events":[],"children":[]}') as unknown;
    const refused = tree.apply([insert("~", 0, node)]);
    expect(refused.map((r) => r.code)).toEqual(["bad-prop"]);
    expect(proto.polluted).toBeUndefined();
  });
});

describe("ViewTree: markup is text", () => {
  it("keeps script and markup as text data, never as nodes", () => {
    const tree = new ViewTree();
    const hostile = "<img src=x onerror=alert(1)><script>alert(2)</script>";
    tree.apply([insert("~", 0, el("p", "ui-text", {}, [text("pt", hostile)]))]);
    tree.apply([{ op: "text", id: "pt", data: `${hostile}\u202E\u0000` }]);
    expect(tree.nodes.pt).toEqual({ id: "pt", kind: "text", data: `${hostile}\u202E\u0000` });
    expect(Object.keys(tree.nodes).sort()).toEqual(["p", "pt", "~"]);
  });

  it("refuses the props and tags that would carry markup or code into the page", () => {
    const tree = new ViewTree();
    const refused = tree.apply([
      insert("~", 0, el("a", "ui-text", { innerHTML: "<b>x</b>" })),
      insert("~", 0, el("b", "ui-text", { onclick: "alert(1)" })),
      insert("~", 0, el("c", "ui-text", { href: "javascript:alert(1)" })),
      insert("~", 0, el("d", "ui-text", { class: "evil" })),
      insert("~", 0, el("e", "script", {}, [text("et", "alert(1)")])),
      insert("~", 0, el("f", "iframe", { srcdoc: "<script></script>" })),
      insert("~", 0, el("g", "UI-TEXT")),
      insert("~", 0, el("h", "ui-text ")),
    ]);
    expect(refused.map((r) => r.code)).toEqual(["bad-prop", "bad-prop", "bad-prop", "bad-prop", "bad-tag", "bad-tag", "bad-tag", "bad-tag"]);
    expect(tree.rootChildren).toEqual([]);
  });

  it("refuses a later prop record for those names too", () => {
    const tree = new ViewTree();
    tree.apply([insert("~", 0, el("t", "ui-text"))]);
    const refused = tree.apply(["innerHTML", "outerHTML", "onclick", "style", "srcdoc"].map((name) => ({ op: "prop", id: "t", name, value: "<x>" })));
    expect(refused.every((r) => r.code === "bad-prop")).toBe(true);
    expect(tree.nodes.t).toMatchObject({ props: {} });
  });
});

describe("ViewTree: size and depth", () => {
  it(`takes a subtree ${MAX_DEPTH + 1} levels deep in one insert, refuses one deeper`, () => {
    const tree = new ViewTree();
    expect(tree.apply([insert("~", 0, chain(MAX_DEPTH + 1, "a"))])).toEqual([]);
    expect(tree.apply([insert("~", 1, chain(MAX_DEPTH + 2, "b"))]).map((r) => r.code)).toEqual(["bad-record"]);
  });

  it("holds the depth cap across inserts, one node at a time", () => {
    const tree = new ViewTree();
    let parent = "~";
    const refusals: string[] = [];
    for (let i = 0; i < MAX_DEPTH + 10; i++) {
      for (const r of tree.apply([insert(parent, 0, el(`n${i}`, "ui-stack"))])) refusals.push(`${i}:${r.code}`);
      parent = `n${i}`;
    }
    expect(refusals[0]).toBe(`${MAX_DEPTH + 1}:bad-node`);
    expect(tree.nodes[`n${MAX_DEPTH}`]).toBeDefined();
    expect(tree.nodes[`n${MAX_DEPTH + 1}`]).toBeUndefined();
  });

  it("holds the depth cap when a deep subtree goes under a deep node", () => {
    const tree = new ViewTree();
    tree.apply([insert("~", 0, chain(40, "a"))]);
    expect(tree.apply([insert("a39", 0, chain(30, "b"))]).map((r) => r.code)).toEqual(["bad-node"]);
    expect(tree.nodes.b0).toBeUndefined();
    expect(tree.apply([insert("a39", 0, chain(MAX_DEPTH - 40, "c"))])).toEqual([]);
  });

  it("removes a tree at the cap without trouble, and frees the depth of its ids", () => {
    const tree = new ViewTree();
    tree.apply([insert("~", 0, chain(MAX_DEPTH + 1, "a"))]);
    expect(tree.apply([{ op: "remove", parent: "~", index: 0 }])).toEqual([]);
    expect(Object.keys(tree.nodes)).toEqual(["~"]);
    // a5 was deep; inserted again under the root it is at depth 0 and may hold a full chain.
    expect(tree.apply([insert("~", 0, el("a5", "ui-stack"))])).toEqual([]);
    expect(tree.apply([insert("a5", 0, chain(MAX_DEPTH, "z"))])).toEqual([]);
  });

  it(`stops at ${MAX_NODES} nodes, and counts removed nodes back`, () => {
    const tree = new ViewTree();
    const half = MAX_NODES / 2;
    const wide = (prefix: string, n: number) =>
      el(prefix, "ui-stack", {}, Array.from({ length: n - 1 }, (_, i) => text(`${prefix}-${i}`, "")));
    expect(tree.apply([insert("~", 0, wide("a", half)), insert("~", 1, wide("b", half))])).toEqual([]);
    expect(tree.apply([insert("~", 2, text("one-more", "x"))]).map((r) => r.code)).toEqual(["bad-node"]);
    tree.apply([{ op: "remove", parent: "~", index: 0 }]);
    expect(tree.apply([insert("~", 1, text("now-fits", "x"))])).toEqual([]);
  });

  it("removes the same child twice: the second is refused, nothing else changes", () => {
    const tree = new ViewTree();
    tree.apply([insert("~", 0, el("a", "ui-text")), insert("~", 1, el("b", "ui-text"))]);
    expect(tree.apply([{ op: "remove", parent: "~", index: 1 }])).toEqual([]);
    expect(tree.apply([{ op: "remove", parent: "~", index: 1 }]).map((r) => r.code)).toEqual(["bad-node"]);
    expect(tree.rootChildren).toEqual(["a"]);
  });

  it("refuses a subtree that repeats an id inside itself, leaving none of it", () => {
    const tree = new ViewTree();
    const refused = tree.apply([insert("~", 0, el("s", "ui-stack", {}, [text("dup", "1"), text("dup", "2")]))]);
    expect(refused.map((r) => r.code)).toEqual(["bad-node"]);
    expect(Object.keys(tree.nodes)).toEqual(["~"]);
  });
});

describe("parseRecord and parseWorkerMessage: wrong shapes", () => {
  it("returns null for records of the wrong shape, never throws", () => {
    const bad: unknown[] = [
      null, undefined, 1, "insert", [], {},
      { op: "insert", parent: "~", index: -1, node: text("t", "x") },
      { op: "insert", parent: "~", index: 0.5, node: text("t", "x") },
      { op: "insert", parent: "~", index: "0", node: text("t", "x") },
      { op: "insert", parent: 0, index: 0, node: text("t", "x") },
      { op: "insert", parent: "~", index: 0, node: { id: "", kind: "text", data: "x" } },
      { op: "insert", parent: "~", index: 0, node: { id: "t", kind: "text", data: 1 } },
      { op: "insert", parent: "~", index: 0, node: { id: "t", kind: "comment", data: "x" } },
      { op: "insert", parent: "~", index: 0, node: el("e", "ui-text", {}, [], [1 as unknown as string]) },
      { op: "insert", parent: "~", index: 0, node: { ...el("e", "ui-text"), props: [] } },
      { op: "insert", parent: "~", index: 0, node: { ...el("e", "ui-stack"), children: [null] } },
      { op: "remove", parent: "~", index: Number.POSITIVE_INFINITY },
      { op: "text", id: "t" },
      { op: "prop", id: "t" },
    ];
    for (const record of bad) expect(parseRecord(record), JSON.stringify(record)).toBeNull();
  });

  it("refuses call ids that are not whole numbers and an empty handler", () => {
    for (const msg of [
      { t: "call", id: 1.5, handler: "h" },
      { t: "call", id: Number.NaN, handler: "h" },
      { t: "call", id: 1, handler: "" },
      { t: "call", id: 1, handler: 7 },
      { t: "call", id: 1, handler: "h", args: "x" },
      { t: "mutations", records: "x" },
      { t: "mutations" },
      { t: "__proto__" },
      { t: "constructor" },
      null,
      [],
    ]) {
      expect(parseWorkerMessage(msg), JSON.stringify(msg)).toBeNull();
    }
  });

  it("gives an error message of the wrong shape a readable code and message", () => {
    expect(parseWorkerMessage({ t: "error", code: 5, message: { html: "<b>" } })).toEqual({
      t: "error",
      code: "exception",
      message: "The view reported an error.",
    });
  });
});
