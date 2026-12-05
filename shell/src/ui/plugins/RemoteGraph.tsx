// `ui-graph` of a view (wiki: Graph widget): the nodes and edges laid out (graphLayout.ts), drawn
// as an SVG of the page in the theme's colours, shown with zoom, pan and maximise as `ui-svg`
// (DiagramViewer.tsx). A node is a button: pressing it, or Enter or Space on it, sends `select`.
// The drawing is made again only when the graph changes, so a view reading the same graph again
// keeps the zoom; `selected` only moves the outline.

import { Show, createEffect, createMemo } from "solid-js";
import type { Tone } from "@papote/plugin";
import { textOf } from "../../plugins/components";
import { DiagramViewer } from "../lib/diagrams/DiagramViewer";
import { layout, type Layout } from "../lib/diagrams/graphLayout";
import { bind, type Part } from "./remoteCtx";

const SVG = "http://www.w3.org/2000/svg";

/** Each class written whole, so Tailwind finds it (look.ts). */
const BOX: Record<Tone, string> = {
  neutral: "fill-surface stroke-border-strong",
  primary: "fill-accent-soft stroke-accent",
  success: "fill-ok-bg stroke-ok-text",
  warning: "fill-pending-bg stroke-pending-text",
  danger: "fill-bad-bg stroke-bad-text",
};
const INK: Record<Tone, string> = {
  neutral: "fill-text",
  primary: "fill-accent-text",
  success: "fill-ok-text",
  warning: "fill-pending-text",
  danger: "fill-bad-text",
};
const LINE: Record<Tone, string> = {
  neutral: "stroke-muted",
  primary: "stroke-accent",
  success: "stroke-ok-text",
  warning: "stroke-pending-text",
  danger: "stroke-bad-text",
};
const HEAD: Record<Tone, string> = {
  neutral: "fill-muted",
  primary: "fill-accent",
  success: "fill-ok-text",
  warning: "fill-pending-text",
  danger: "fill-bad-text",
};
const TONES: ReadonlySet<Tone> = new Set<Tone>(["neutral", "primary", "success", "warning", "danger"]);

function toneOf(value: unknown): Tone {
  return TONES.has(value as Tone) ? (value as Tone) : "neutral";
}

function make<K extends keyof SVGElementTagNameMap>(tag: K, attrs: Record<string, string | number>, parent?: Element): SVGElementTagNameMap[K] {
  const e = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, String(v));
  parent?.appendChild(e);
  return e;
}

function text(words: string, attrs: Record<string, string | number>, parent: Element, max: number): void {
  const t = make("text", attrs, parent);
  // Cut to the box: about 7 px a character at 12 px.
  const room = Math.max(4, Math.floor(max / 6.6));
  t.textContent = words.length > room ? `${words.slice(0, room - 1)}…` : words;
  if (words.length > room) make("title", {}, t).textContent = words;
}

function drawGroup(svg: SVGSVGElement, p: Layout["groups"][number]): void {
  const box = make("g", { class: "ui-graph-group" }, svg);
  make("rect", { x: p.x, y: p.y, width: p.w, height: p.h, rx: 8, class: "fill-surface-2 stroke-border", "stroke-dasharray": "4 3" }, box);
  text(p.group.label, { x: p.x + 8, y: p.y + 13, class: "fill-muted", "font-size": 11, "font-weight": 600 }, box, p.w - 16);
}

function drawEdge(svg: SVGSVGElement, e: Layout["edges"][number], prefix: string): void {
  const tone = toneOf(e.edge.tone);
  const line = make("g", { class: "ui-graph-edge", "data-from": e.edge.from, "data-to": e.edge.to }, svg);
  const dash: Record<string, string> = e.edge.dashed ? { "stroke-dasharray": "5 4" } : {};
  make("path", { d: e.path, fill: "none", "stroke-width": 1.5, class: LINE[tone], "marker-end": `url(#${prefix}-${tone})`, ...dash }, line);
  if (!e.edge.label) return;
  text(e.edge.label, { x: e.lx, y: e.ly, "text-anchor": "middle", "font-size": 10, class: "fill-muted stroke-surface", "paint-order": "stroke", "stroke-width": 3 }, line, 120);
}

function drawNode(svg: SVGSVGElement, p: Layout["nodes"][number]): void {
  const tone = toneOf(p.node.tone);
  const words = p.node.label ?? p.node.id;
  const detail = p.node.detail;
  const dim: Record<string, number> = p.node.dim ? { opacity: 0.45 } : {};
  const node = make("g", {
    class: "ui-graph-node cursor-pointer outline-none",
    "data-graph-node": p.node.id,
    tabindex: 0,
    role: "button",
    "aria-label": detail ? `${words}, ${detail}` : words,
    ...dim,
  }, svg);
  make("rect", { x: p.x, y: p.y, width: p.w, height: p.h, rx: 6, "stroke-width": 1.2, class: BOX[tone] }, node);
  const cx = p.x + p.w / 2;
  text(words, { x: cx, y: p.y + (detail ? 19 : 20), "text-anchor": "middle", "font-size": 12, "font-weight": 600, class: INK[tone] }, node, p.w - 12);
  if (detail) text(detail, { x: cx, y: p.y + 35, "text-anchor": "middle", "font-size": 10, class: "fill-muted" }, node, p.w - 12);
}

/** The drawing of a laid-out graph; `prefix` keeps its marker ids apart from another graph's. */
export function draw(g: Layout, label: string, prefix: string): SVGSVGElement {
  const svg = make("svg", { viewBox: `0 0 ${g.width} ${g.height}`, width: g.width, height: g.height, role: "group", "aria-label": label, class: "ui-graph-drawing font-sans" });
  const defs = make("defs", {}, svg);
  for (const tone of TONES) {
    const m = make("marker", { id: `${prefix}-${tone}`, viewBox: "0 0 10 10", refX: 9, refY: 5, markerWidth: 7, markerHeight: 7, orient: "auto-start-reverse" }, defs);
    make("path", { d: "M0,0 L10,5 L0,10 z", class: HEAD[tone] }, m);
  }
  for (const p of g.groups) drawGroup(svg, p);
  for (const e of g.edges) drawEdge(svg, e, prefix);
  for (const p of g.nodes) drawNode(svg, p);
  return svg;
}

let drawn = 0;

export const RemoteGraph: Part = (props) => {
  const prefix = `graph-${++drawn}`;
  // The graph as text: equal text, same drawing (a view reading it again keeps the zoom).
  const key = createMemo(() => JSON.stringify([props.node.props.nodes, props.node.props.edges, props.node.props.groups, props.node.props.direction]));
  const graph = createMemo(() => {
    key();
    const p = props.node.props;
    return layout({ nodes: p.nodes, edges: p.edges, groups: p.groups, direction: p.direction });
  });
  const label = () => textOf(props.node.props.label) || "Graph";
  const fit = () => (props.node.props.fit === "none" ? "none" : "width");
  const svg = createMemo(() => draw(graph(), label(), prefix));

  // The outline of the selected node, without drawing again.
  createEffect(() => {
    const selected = textOf(props.node.props.selected);
    for (const n of svg().querySelectorAll<SVGGElement>("[data-graph-node]")) {
      const on = n.dataset.graphNode === selected && selected !== "";
      n.setAttribute("aria-pressed", String(on));
      const rect = n.querySelector("rect");
      rect?.setAttribute("stroke-width", on ? "2.6" : "1.2");
      rect?.classList.toggle("stroke-accent", on);
    }
  });

  const select = (target: EventTarget | null) => {
    const node = (target as Element | null)?.closest<SVGElement>("[data-graph-node]");
    const id = node?.dataset.graphNode;
    if (id != null) props.ctx.rt.event(props.node.id, "select", { id });
  };

  return (
    <div
      ref={(el) => { bind(el, props.node.id, props.ctx); }}
      class="ui-graph"
      data-node={props.node.id}
      onClick={(e) => { select(e.target); }}
      onKeyDown={(e) => {
        if ((e.key === "Enter" || e.key === " ") && e.target.closest("[data-graph-node]")) {
          e.preventDefault();
          select(e.target);
        }
      }}
    >
      <Show when={graph().nodes.length > 0} fallback={<p class="ui-text" data-emphasis="low" role="note">{textOf(props.node.props.empty) || "Nothing to draw."}</p>}>
        <Show when={svg()} keyed>
          {(drawing) => <DiagramViewer svg={drawing} label={label()} fit={fit()} zoom inPage />}
        </Show>
      </Show>
      <Show when={graph().notes.length > 0}>
        <p class="ui-text" data-emphasis="low" role="note">{graph().notes.join(" ")}</p>
      </Show>
    </div>
  );
};
