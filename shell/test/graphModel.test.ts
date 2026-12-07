// `ui-graph` (wiki: Graph widget): folding collapsed groups, the neighbours of a node, the legend.

import { describe, expect, it } from "vitest";
import { collapseGroups, legendOf, neighbourhood } from "../src/ui/lib/diagrams/graphModel";

const nodes = [
  { id: "web" },
  { id: "api", group: "back" },
  { id: "db", group: "back", tone: "danger" as const },
  { id: "cache" },
];
const edges = [
  { from: "web", to: "api" },
  { from: "web", to: "db" },
  { from: "api", to: "db" },
  { from: "api", to: "cache" },
];
const groups = [{ id: "back", label: "Backend", collapsible: true, collapsed: true }];

describe("collapseGroups", () => {
  it("keeps everything when no group is collapsed", () => {
    const open = [{ id: "back", label: "Backend" }];
    const f = collapseGroups(nodes, edges, open);
    expect(f.nodes).toBe(nodes);
    expect(f.edges).toBe(edges);
    expect(f.groups).toBe(open);
  });

  it("folds a collapsed group into one box with the worst tone and its count", () => {
    const f = collapseGroups(nodes, edges, groups);
    expect(f.nodes.map((n) => n.id)).toEqual(["web", "cache", "group:back"]);
    expect(f.nodes[2]).toMatchObject({ label: "Backend", detail: "2 nodes", tone: "danger", badge: "+" });
    expect(f.groups).toEqual([]);
    expect(f.boxes.get("group:back")).toBe("back");
    expect(f.hidden.get("api")).toBe("group:back");
  });

  it("joins the arrows to the box, drops inner ones and keeps a joined pair once", () => {
    const f = collapseGroups(nodes, edges, groups);
    expect(f.edges.map((e) => `${e.from}>${e.to}`)).toEqual(["web>group:back", "group:back>cache"]);
  });

  it("does not take a real node's id for the box", () => {
    const f = collapseGroups([...nodes, { id: "group:back" }], edges, groups);
    expect(new Set(f.nodes.map((n) => n.id)).size).toBe(f.nodes.length);
    expect([...f.boxes.keys()][0]).not.toBe("group:back");
  });
});

describe("neighbourhood", () => {
  it("is the node and those one arrow from it, either way", () => {
    expect([...(neighbourhood("api", nodes, edges) ?? [])].sort()).toEqual(["api", "cache", "db", "web"]);
    expect([...(neighbourhood("cache", nodes, edges) ?? [])].sort()).toEqual(["api", "cache"]);
  });

  it("is null for a node that is not there", () => {
    expect(neighbourhood("ghost", nodes, edges)).toBeNull();
    expect(neighbourhood("", nodes, edges)).toBeNull();
  });
});

describe("legendOf", () => {
  it("keeps lines with words, in a node or edge kind, and ignores the rest", () => {
    expect(legendOf([{ label: "ok", tone: "success" }, { label: " " }, 3, null, { label: "dep", kind: "edge", dashed: true }])).toEqual([
      { label: "ok", tone: "success", kind: "node", dashed: false },
      { label: "dep", tone: undefined, kind: "edge", dashed: true },
    ]);
    expect(legendOf("x")).toEqual([]);
  });

  it("holds at most 12 lines", () => {
    expect(legendOf(Array.from({ length: 30 }, (_, i) => ({ label: `l${String(i)}` })))).toHaveLength(12);
  });
});
