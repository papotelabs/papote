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
}
