// Lays out a `ui-graph` (wiki: Graph widget): nodes in layers along the direction, by the longest
// path from the sources (cycles broken by depth-first search), ordered in each layer by the mean
// place of their neighbours to cut crossings, then given places and sizes. Pure: the drawing is
// RemoteGraph.tsx's.

import { MAX_GRAPH_EDGES, MAX_GRAPH_NODES, type GraphEdge, type GraphGroup, type GraphNode } from "@papote/plugin";
import { diagramWords } from "./diagramStrings";

export interface PlacedNode {
  node: GraphNode;
  x: number;
  y: number;
  w: number;
  h: number;
  layer: number;
}

export interface PlacedEdge {
  edge: GraphEdge;
  /** An SVG path, from the edge of `from`'s box to the edge of `to`'s. */
  path: string;
  /** Where its label goes. */
  lx: number;
  ly: number;
}

export interface PlacedGroup {
  group: GraphGroup;
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface Layout {
  width: number;
  height: number;
  nodes: PlacedNode[];
  edges: PlacedEdge[];
  groups: PlacedGroup[];
  /** What was left out, said under the drawing. */
  notes: string[];
}

const PAD = 16;
const LAYER_GAP = 72;
const NODE_GAP = 18;
const GROUP_PAD = 12;
const GROUP_HEAD = 18;
const CHAR = 7;

/** A box's size from its words: wide enough for the longer line, within 90 and 260 px. */
export function sizeOf(node: GraphNode): { w: number; h: number } {
  const longest = Math.max((node.label ?? node.id).length, Math.round((node.detail?.length ?? 0) * 0.85));
  return { w: Math.min(260, Math.max(90, longest * CHAR + 24)), h: node.detail ? 46 : 32 };
}

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;
/** A text field of a view's node: kept when it is text, else none (a number would break the sizes and the sort). */
const textOrNone = (v: unknown): string | undefined => (typeof v === "string" ? v : undefined);

/** The props as given, made safe: unique nodes, edges between them, no self-loop, within caps. */
export function clean(nodes: unknown, edges: unknown, groups: unknown): { nodes: GraphNode[]; edges: GraphEdge[]; groups: GraphGroup[]; notes: string[] } {
  const notes: string[] = [];
  const seen = new Set<string>();
  const n: GraphNode[] = [];
  for (const node of Array.isArray(nodes) ? nodes : []) {
    if (!isObject(node) || typeof node.id !== "string" || seen.has(node.id)) continue;
    if (n.length >= MAX_GRAPH_NODES) {
      notes.push(diagramWords.t("graph.nodesCut", { max: MAX_GRAPH_NODES }));
      break;
    }
    seen.add(node.id);
    n.push({ ...(node as unknown as GraphNode), label: textOrNone(node.label), detail: textOrNone(node.detail), group: textOrNone(node.group) });
  }
  const e: GraphEdge[] = [];
  for (const edge of Array.isArray(edges) ? edges : []) {
    if (!isObject(edge) || typeof edge.from !== "string" || typeof edge.to !== "string" || !seen.has(edge.from) || !seen.has(edge.to) || edge.from === edge.to) continue;
    if (e.length >= MAX_GRAPH_EDGES) {
      notes.push(diagramWords.t("graph.edgesCut", { max: MAX_GRAPH_EDGES }));
      break;
    }
    e.push({ ...(edge as unknown as GraphEdge), label: textOrNone(edge.label) });
  }
  const g = (Array.isArray(groups) ? groups : [])
    .filter((x: unknown): x is Record<string, unknown> & { id: string } => isObject(x) && typeof x.id === "string" && n.some((node) => node.group === x.id))
    .map((x): GraphGroup => ({ ...(x as unknown as GraphGroup), label: textOrNone(x.label) ?? x.id }));
  return { nodes: n, edges: e, groups: g, notes };
}

/** Each node's layer: 0 for a source, else one past its furthest predecessor; back edges of cycles ignored. */
export function layers(nodes: GraphNode[], edges: GraphEdge[]): Map<string, number> {
  const out = new Map<string, string[]>(nodes.map((n) => [n.id, []]));
  for (const e of edges) out.get(e.from)?.push(e.to);
  // Depth-first: an edge to a node on the stack closes a cycle and is not followed for layering.
  const state = new Map<string, 1 | 2>();
  const forward: [string, string][] = [];
  const visit = (id: string): void => {
    state.set(id, 1);
    for (const to of out.get(id) ?? []) {
      const s = state.get(to);
      if (s === 1) continue;
      forward.push([id, to]);
      if (s === undefined) visit(to);
    }
    state.set(id, 2);
  };
  for (const n of nodes) if (!state.has(n.id)) visit(n.id);
  const preds = new Map<string, string[]>(nodes.map((n) => [n.id, []]));
  for (const [from, to] of forward) preds.get(to)?.push(from);
  const layer = new Map<string, number>();
  const depth = (id: string): number => {
    const known = layer.get(id);
    if (known !== undefined) return known;
    layer.set(id, 0);
    const d = Math.max(-1, ...(preds.get(id) ?? []).map(depth)) + 1;
    layer.set(id, d);
    return d;
  };
  for (const n of nodes) depth(n.id);
  return layer;
}

/** An edge's curve between two placed nodes, and where its label sits. */
function routeEdge(edge: GraphEdge, a: PlacedNode, b: PlacedNode, down: boolean): PlacedEdge {
  const [x1, y1] = down ? [a.x + a.w / 2, a.y + a.h] : [a.x + a.w, a.y + a.h / 2];
  const [x2, y2] = down ? [b.x + b.w / 2, b.y] : [b.x, b.y + b.h / 2];
  if (b.layer > a.layer) {
    const bend = (down ? y2 - y1 : x2 - x1) / 2;
    const path = down ? `M${x1},${y1} C${x1},${y1 + bend} ${x2},${y2 - bend} ${x2},${y2}` : `M${x1},${y1} C${x1 + bend},${y1} ${x2 - bend},${y2} ${x2},${y2}`;
    return { edge, path, lx: (x1 + x2) / 2, ly: (y1 + y2) / 2 - 4 };
  }
  // Back or same layer: out of the far side, round outside, into the near side.
  const loop = 28;
  const path = down
    ? `M${x1},${y1} C${x1},${y1 + loop} ${x2 + loop * 2},${y2 - loop * 2} ${x2},${y2}`
    : `M${x1},${y1} C${x1 + loop},${y1 + loop * 2} ${x2 - loop},${y2 + loop * 2} ${x2},${y2}`;
  return { edge, path, lx: (x1 + x2) / 2, ly: Math.max(y1, y2) + loop };
}

const mean = (xs: number[], fallback: number) => (xs.length === 0 ? fallback : xs.reduce((a, b) => a + b, 0) / xs.length);

/** The places in their layer of a node's neighbours in the layer before it (or after it). */
function neighbourPlaces(id: string, before: boolean, edges: GraphEdge[], layerOf: Map<string, number>, place: Map<string, number>): number[] {
  const next = (layerOf.get(id) ?? 0) + (before ? -1 : 1);
  return edges
    .filter((e) => (before ? e.to === id : e.from === id))
    .map((e) => (before ? e.from : e.to))
    .filter((other) => (layerOf.get(other) ?? 0) === next)
    .map((other) => place.get(other) ?? 0);
}

/** Sorts one layer by the mean place of each node's neighbours; a group's nodes kept together, at their mean. */
function sortRow(row: GraphNode[], before: boolean, edges: GraphEdge[], layerOf: Map<string, number>, place: Map<string, number>): void {
  const key = new Map(row.map((n) => [n.id, mean(neighbourPlaces(n.id, before, edges, layerOf, place), place.get(n.id) ?? 0)]));
  const groupKey = new Map<string, number>();
  for (const n of row) if (n.group) groupKey.set(n.group, mean(row.filter((m) => m.group === n.group).map((m) => key.get(m.id) ?? 0), 0));
  const k = (n: GraphNode) => (n.group ? (groupKey.get(n.group) ?? 0) : (key.get(n.id) ?? 0));
  row.sort((a, b) => k(a) - k(b) || (a.group ?? "").localeCompare(b.group ?? "") || (key.get(a.id) ?? 0) - (key.get(b.id) ?? 0));
  row.forEach((n, i) => place.set(n.id, i));
}

/** Orders the layers in place: a few sweeps, by the layer before, then after, to cut crossings. */
function orderRows(rows: GraphNode[][], edges: GraphEdge[], layerOf: Map<string, number>): void {
  const place = new Map<string, number>();
  for (const row of rows) row.forEach((n, i) => { place.set(n.id, i); });
  for (let sweep = 0; sweep < 4; sweep++) {
    const before = sweep % 2 === 0;
    const order = before ? [...rows.keys()] : [...rows.keys()].reverse();
    for (const r of order) {
      const row = rows[r];
      if (row) sortRow(row, before, edges, layerOf, place);
    }
  }
}

/** Places the ordered layers: along the direction by layer, across it stacked and centred. */
function placeRows(rows: GraphNode[][], down: boolean, hasGroups: boolean): PlacedNode[] {
  const sized = rows.map((row) => row.map((n) => ({ n, ...sizeOf(n) })));
  const along = (s: { w: number; h: number }) => (down ? s.h : s.w);
  const across = (s: { w: number; h: number }) => (down ? s.w : s.h);
  const gap = NODE_GAP + (hasGroups ? GROUP_PAD : 0);
  const thick = sized.map((row) => Math.max(0, ...row.map(along)));
  const span = sized.map((row) => row.reduce((sum, s) => sum + across(s), 0) + Math.max(0, row.length - 1) * gap);
  const widest = Math.max(0, ...span);
  const margin = PAD + (hasGroups ? GROUP_PAD + GROUP_HEAD : 0);
  const placed: PlacedNode[] = [];
  let at = margin;
  sized.forEach((row, r) => {
    let cross = margin + (widest - (span[r] ?? 0)) / 2;
    for (const s of row) {
      const a = at + ((thick[r] ?? 0) - along(s)) / 2;
      placed.push({ node: s.n, w: s.w, h: s.h, layer: r, x: down ? cross : a, y: down ? a : cross });
      cross += across(s) + gap;
    }
    at += (thick[r] ?? 0) + LAYER_GAP;
  });
  return placed;
}

/** A group's box: around its members, with room for its heading. */
function groupBox(group: GraphGroup, placed: PlacedNode[]): PlacedGroup {
  const members = placed.filter((p) => p.node.group === group.id);
  const x = Math.min(...members.map((p) => p.x)) - GROUP_PAD;
  const y = Math.min(...members.map((p) => p.y)) - GROUP_PAD - GROUP_HEAD;
  const w = Math.max(...members.map((p) => p.x + p.w)) + GROUP_PAD - x;
  const h = Math.max(...members.map((p) => p.y + p.h)) + GROUP_PAD - y;
  return { group, x, y, w, h };
}

export function layout(source: { nodes: unknown; edges?: unknown; groups?: unknown; direction?: unknown }): Layout {
  const { nodes, edges, groups, notes } = clean(source.nodes, source.edges, source.groups);
  const down = source.direction === "down";
  const layerOf = layers(nodes, edges);
  const count = Math.max(0, ...layerOf.values()) + 1;
  const rows: GraphNode[][] = Array.from({ length: nodes.length === 0 ? 0 : count }, () => []);
  for (const n of nodes) rows[layerOf.get(n.id) ?? 0]?.push(n);
  orderRows(rows, edges, layerOf);

  const placed = placeRows(rows, down, groups.length > 0);
  const byId = new Map(placed.map((p) => [p.node.id, p]));
  const placedEdges: PlacedEdge[] = edges.flatMap((edge) => {
    const a = byId.get(edge.from);
    const b = byId.get(edge.to);
    return a && b ? [routeEdge(edge, a, b, down)] : [];
  });
  const placedGroups: PlacedGroup[] = groups.map((group) => groupBox(group, placed));

  const right = Math.max(0, ...placed.map((p) => p.x + p.w), ...placedGroups.map((g) => g.x + g.w));
  const bottom = Math.max(0, ...placed.map((p) => p.y + p.h), ...placedGroups.map((g) => g.y + g.h), ...placedEdges.map((e) => e.ly + 8));
  return { width: Math.ceil(right + PAD), height: Math.ceil(bottom + PAD), nodes: placed, edges: placedEdges, groups: placedGroups, notes };
}
