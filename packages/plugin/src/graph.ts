// `ui-graph`'s contract (wiki: Graph widget): boxes and arrows the shell lays out and draws, with
// zoom, pan and maximise as `ui-svg`. The view gives the nodes and edges; the shell places them.

import type { Tone } from "./contract.js";

/** The most nodes and edges drawn; past them, the rest is left out and the widget says so. */
export const MAX_GRAPH_NODES = 500;
export const MAX_GRAPH_EDGES = 2000;

export interface GraphNode {
  /** Unique among the nodes; what `select` answers and edges name. */
  id: string;
  /** Its words in the box; `id` when absent. */
  label?: string;
  /** A second, smaller line: an image, a state. */
  detail?: string;
  /** The box's colour; `neutral` when absent. */
  tone?: Tone;
  /** The `id` of a group it is drawn inside. */
  group?: string;
  /** Drawn faded: not the focus, not running. */
  dim?: boolean;
  /** A short mark on the box's top-right corner (a count, `!`, `2/3`), at most 12 characters shown. */
  badge?: string;
  /** The badge's colour; `neutral` when absent. */
  badgeTone?: Tone;
}

export interface GraphEdge {
  from: string;
  to: string;
  /** Words on the arrow: a port. */
  label?: string;
  tone?: Tone;
  /** Drawn dashed: declared, not seen. */
  dashed?: boolean;
}

export interface GraphGroup {
  id: string;
  label: string;
  /** The heading can be pressed to fold the group into one box: the shell sends `toggle`. */
  collapsible?: boolean;
  /**
   * Drawn as one box (`label`, the count of its nodes), the arrows of its nodes joined to it. The
   * view owns this: it flips it on `toggle`.
   */
  collapsed?: boolean;
}

/** One line of a graph's legend: a colour (a box, or an arrow when `kind` is `edge`) and what it means. */
export interface GraphLegendItem {
  label: string;
  tone?: Tone;
  kind?: "node" | "edge";
  /** For an `edge`: drawn dashed. */
  dashed?: boolean;
}

/** `contextmenu` of a `ui-graph`: `key` is the node's `id`, absent on empty space; `x`, `y` as any `contextmenu`. */
export interface GraphContextMenu {
  key?: string;
  x: number;
  y: number;
  via: "mouse" | "key";
}

/** `toggle` of a `ui-graph`: a group's heading, or its folded box, was pressed; `collapsed` is what it should become. */
export interface GraphToggle {
  id: string;
  collapsed: boolean;
}

/** The events of a `ui-graph`. */
export interface GraphEvents {
  /** A node was pressed (or Enter on it): its `id`. */
  select: { id: string };
  /** Right-click (or the Menu key) on a node: give `x`, `y` to a `ui-menu`'s `at`. Sent only if the view listens. */
  contextmenu: GraphContextMenu;
  /** A collapsible group's heading, or the box that stands for a collapsed group, was pressed. */
  toggle: GraphToggle;
}

/** The props of a `ui-graph`. */
export interface GraphProps {
  /** What it shows, for assistive software: required. */
  label: string;
  nodes: GraphNode[];
  edges?: GraphEdge[];
  /** Boxes around nodes that name them. */
  groups?: GraphGroup[];
  /** Where arrows point: `right` (the default) or `down`. */
  direction?: "right" | "down";
  /** A node drawn as chosen (outlined). */
  selected?: string | null;
  /** `width` (the default): fitted to the column; `none`: drawn at its own size. */
  fit?: "width" | "none";
  /** Said in its place when there is no node. */
  empty?: string;
  /** `all` (the default): every arrow's label; `selected`: only the labels of the arrows of the `selected` node. */
  edgeLabels?: "all" | "selected";
  /** `neighbours`: with a `selected` node, the nodes and arrows not touching it are drawn faded. */
  focus?: "neighbours";
  /** A small overview of the whole graph in a corner; pressing a box in it sends `select`. */
  minimap?: boolean;
  /** What the colours and dashes mean, listed under the drawing. */
  legend?: GraphLegendItem[];
}
