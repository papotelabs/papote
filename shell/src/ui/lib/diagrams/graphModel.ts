// What `ui-graph` does with a graph before and after its layout (wiki: Graph widget): folding the
// collapsed groups into one box each, and finding the neighbours of a node. Pure: the drawing is
// RemoteGraph.tsx's.

import type { GraphEdge, GraphGroup, GraphNode, GraphLegendItem, Tone } from "@papote/plugin";
import { diagramWords } from "./diagramStrings";

/** A graph with its collapsed groups folded away. */
export interface Folded {
  nodes: GraphNode[];
  edges: GraphEdge[];
  groups: GraphGroup[];
  /** The box that stands for a collapsed group, by its id: the group's id. */
  boxes: Map<string, string>;
  /** The box that hides a node, by the node's id. */
  hidden: Map<string, string>;
}

/** The most severe tone of the members: danger, then warning, else neutral. */
function worst(members: GraphNode[]): Tone {
  if (members.some((m) => m.tone === "danger")) return "danger";
  return members.some((m) => m.tone === "warning") ? "warning" : "neutral";
}

/** `edges` with each end moved to the node that hides it; arrows inside one node go, and those that become the same are kept once. */
function joinEdges(edges: readonly GraphEdge[], hidden: ReadonlyMap<string, string>): GraphEdge[] {
  const seen = new Set<string>();
  const joined: GraphEdge[] = [];
  for (const e of edges) {
    const from = hidden.get(e.from) ?? e.from;
    const to = hidden.get(e.to) ?? e.to;
    if (from === to) continue;
    const key = `${from}
${to}`;
    if (seen.has(key)) continue;
    seen.add(key);
    joined.push(from === e.from && to === e.to ? e : { ...e, from, to });
  }
  return joined;
}

/**
 * Replaces each collapsed group by one node (its label, the count of its members, the worst tone)
 * and joins the arrows of its members to it; an arrow between two members of it disappears and
 * arrows that become the same are kept once. Takes cleaned input (graphLayout's `clean`).
 */
export function collapseGroups(nodes: GraphNode[], edges: GraphEdge[], groups: GraphGroup[]): Folded {
  const closed = groups.filter((g) => g.collapsed === true && nodes.some((n) => n.group === g.id));
  if (closed.length === 0) return { nodes, edges, groups, boxes: new Map(), hidden: new Map() };
  const taken = new Set(nodes.map((n) => n.id));
  const boxes = new Map<string, string>();
  const hidden = new Map<string, string>();
  const made: GraphNode[] = [];
  for (const g of closed) {
    let id = `group:${g.id}`;
    while (taken.has(id)) id += "'";
    taken.add(id);
    const members = nodes.filter((n) => n.group === g.id);
    for (const m of members) hidden.set(m.id, id);
    boxes.set(id, g.id);
    made.push({ id, label: g.label, detail: diagramWords.count("graph.members", members.length), tone: worst(members), badge: "+" });
  }
  const kept = nodes.filter((n) => !hidden.has(n.id));
  const joined = joinEdges(edges, hidden);
  const open = groups.filter((g) => g.collapsed !== true);
  return { nodes: [...kept, ...made], edges: joined, groups: open, boxes, hidden };
}

/** `id` and the nodes one arrow from it, either way; null when `id` is none of `nodes`. */
export function neighbourhood(id: string, nodes: readonly GraphNode[], edges: readonly GraphEdge[]): Set<string> | null {
  if (!nodes.some((n) => n.id === id)) return null;
  const near = new Set<string>([id]);
  for (const e of edges) {
    if (e.from === id) near.add(e.to);
    else if (e.to === id) near.add(e.from);
  }
  return near;
}

/** The legend as given, made safe: at most 12 lines, each with words. */
export function legendOf(value: unknown): GraphLegendItem[] {
  if (!Array.isArray(value)) return [];
  const out: GraphLegendItem[] = [];
  for (const item of value as unknown[]) {
    if (out.length >= 12) break;
    if (typeof item !== "object" || item === null) continue;
    const o = item as Record<string, unknown>;
    if (typeof o.label !== "string" || o.label.trim() === "") continue;
    out.push({
      label: o.label.slice(0, 60),
      tone: typeof o.tone === "string" ? (o.tone as Tone) : undefined,
      kind: o.kind === "edge" ? "edge" : "node",
      dashed: o.dashed === true,
    });
  }
  return out;
}
