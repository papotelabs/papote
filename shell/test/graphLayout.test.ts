// `ui-graph` (wiki: Graph widget): the layout's layers, its cycle breaking, the cleaning of what a
// view sends, the groups around their nodes. The drawing (RemoteGraph.tsx) needs a DOM.

import { describe, expect, it } from "vitest";
import { COMPONENTS } from "@papote/plugin";
import { clean, layers, layout } from "../src/ui/lib/diagrams/graphLayout";

const must = <T>(value: T | undefined): T => {
  if (value === undefined) throw new Error("expected a value");
  return value;
};

const n = (id: string, extra: object = {}) => ({ id, ...extra });

describe("ui-graph layout", () => {
  it("is part of the contract with a select event", () => {
    expect(COMPONENTS["ui-graph"]).toMatchObject({ events: ["select", "contextmenu", "toggle"], children: false });
  });

  it("puts each node one layer past its furthest caller", () => {
    const nodes = [n("web"), n("api"), n("db"), n("cache")];
    const edges = [{ from: "web", to: "api" }, { from: "api", to: "db" }, { from: "web", to: "db" }, { from: "api", to: "cache" }];
    expect(Object.fromEntries(layers(nodes, edges))).toEqual({ web: 0, api: 1, db: 2, cache: 2 });
  });

  it("breaks a cycle instead of looping", () => {
    const nodes = [n("a"), n("b"), n("c")];
    const edges = [{ from: "a", to: "b" }, { from: "b", to: "c" }, { from: "c", to: "a" }];
    expect(Object.fromEntries(layers(nodes, edges))).toEqual({ a: 0, b: 1, c: 2 });
    const g = layout({ nodes, edges });
    expect(g.edges).toHaveLength(3);
    expect(g.edges.every((e) => e.path.startsWith("M"))).toBe(true);
  });

  it("drops repeated nodes, unknown ends, self-loops and junk", () => {
    const c = clean([n("a"), n("a"), null, { label: "no id" }, n("b")], [{ from: "a", to: "zz" }, { from: "a", to: "a" }, { from: "a", to: "b" }], [{ id: "g", label: "G" }]);
    expect(c.nodes.map((x) => x.id)).toEqual(["a", "b"]);
    expect(c.edges).toEqual([{ from: "a", to: "b" }]);
    expect(c.groups).toEqual([]);
  });

  it("lays layers along the direction, and keeps a group's nodes inside its box", () => {
    const nodes = [n("a"), n("b", { group: "s" }), n("c", { group: "s" })];
    const edges = [{ from: "a", to: "b" }, { from: "a", to: "c" }];
    const right = layout({ nodes, edges, groups: [{ id: "s", label: "Shared" }] });
    const at = (id: string) => must(right.nodes.find((p) => p.node.id === id));
    expect(at("b").x).toBeGreaterThan(at("a").x + at("a").w);
    const box = must(right.groups[0]);
    for (const id of ["b", "c"]) {
      expect(at(id).x).toBeGreaterThan(box.x);
      expect(at(id).y + at(id).h).toBeLessThan(box.y + box.h);
    }
    const down = layout({ nodes, edges, direction: "down" });
    const d = (id: string) => must(down.nodes.find((p) => p.node.id === id));
    expect(d("b").y).toBeGreaterThan(d("a").y + d("a").h);
    expect(right.width).toBeGreaterThan(0);
  });

  it("gives an empty graph no size beyond its margins and edges a label place", () => {
    expect(layout({ nodes: [] }).nodes).toEqual([]);
    const g = layout({ nodes: [n("api"), n("db")], edges: [{ from: "api", to: "db", label: ":5432" }] });
    expect(must(g.edges[0]).lx).toBeGreaterThan(must(g.nodes[0]).x);
  });
});

// Pins every branch of `layout` (both sweep directions, groups pulled together, back and
// same-layer edges, both directions) as it lays out today, so a refactor cannot move a box.
describe("ui-graph layout, pinned", () => {
  const nodes = [
    n("web"), n("mobile"), n("gateway", { group: "edge" }), n("auth", { group: "edge", detail: "tokens and sessions" }),
    n("orders", { group: "core" }), n("billing", { group: "core" }), n("search"), n("db", { label: "Postgres" }), n("queue"),
  ];
  const edges = [
    { from: "web", to: "gateway" }, { from: "mobile", to: "gateway" }, { from: "mobile", to: "auth" },
    { from: "gateway", to: "search" }, { from: "gateway", to: "orders", label: "REST" }, { from: "auth", to: "billing" },
    { from: "orders", to: "db" }, { from: "billing", to: "db" }, { from: "search", to: "queue" }, { from: "queue", to: "gateway", label: "back" },
    { from: "orders", to: "billing" },
  ];
  const groups = [{ id: "edge", label: "Edge" }, { id: "core", label: "Core" }];
  const summary = (g: ReturnType<typeof layout>) => ({
    width: g.width,
    height: g.height,
    nodes: g.nodes.map((p) => [p.node.id, p.layer, p.x, p.y, p.w, p.h]),
    edges: g.edges.map((e) => [e.edge.from, e.edge.to, e.path, e.lx, e.ly]),
    groups: g.groups.map((b) => [b.group.id, b.x, b.y, b.w, b.h]),
    notes: g.notes,
  });

  it("lays out a grouped graph with a cycle to the right", () => {
    expect(summary(layout({ nodes, edges, groups }))).toMatchSnapshot();
  });
  it("lays out a grouped graph with a cycle downwards", () => {
    expect(summary(layout({ nodes, edges, groups, direction: "down" }))).toMatchSnapshot();
  });
  it("lays out the same graph without groups", () => {
    expect(summary(layout({ nodes, edges }))).toMatchSnapshot();
  });
  it("lays out a lone node", () => {
    expect(summary(layout({ nodes: [n("only")] }))).toMatchSnapshot();
  });
});

describe("a node's text fields of the wrong type", () => {
  it("are left out, so the layout neither throws nor places a box at NaN", () => {
    const nodes = [
      { id: "a", label: 42, group: 7, detail: ["x"] },
      { id: "b", group: "g" },
      { id: "c", group: 3 },
    ];
    const placed = layout({ nodes, edges: [{ from: "a", to: "b", label: 5 }], groups: [{ id: "g", label: 9 }] });
    expect(placed.nodes.every((p) => Number.isFinite(p.x) && Number.isFinite(p.y) && Number.isFinite(p.w))).toBe(true);
    const a = must(placed.nodes.find((p) => p.node.id === "a")).node;
    expect([a.label, a.group, a.detail]).toEqual([undefined, undefined, undefined]);
    expect(placed.edges[0]?.edge.label).toBeUndefined();
    expect(placed.groups[0]?.group.label).toBe("g");
  });
});
