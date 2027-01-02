// `ui-graph` of a view (wiki: Graph widget): the nodes and edges laid out (graphLayout.ts), drawn
// as an SVG of the page in the theme's colours, shown with zoom, pan and maximise as `ui-svg`
// (DiagramViewer.tsx). A node is a button: pressing it, or Enter or Space on it, sends `select`;
// a right-click or the Menu key on it sends `contextmenu` (when the view listens); the heading of
// a collapsible group, or the box of a collapsed one, sends `toggle`. Collapsed groups are folded
// into one box before the layout (graphModel.ts). A badge sits on a box's corner; a minimap, a
// legend, the focus on the neighbours of the selected node and the edge labels of that node are
// drawn from props. The drawing is made again only when the graph changes, so a view reading the
// same graph again keeps the zoom; `selected`, `focus` and `edgeLabels` only restyle it.

import { For, Show, createEffect, createMemo, untrack } from "solid-js";
import type { Tone } from "@papote/plugin";
import { textOf, toneOf } from "../../plugins/components";
import { DiagramViewer } from "../lib/diagrams/DiagramViewer";
import { clean, layout, type Layout } from "../lib/diagrams/graphLayout";
import { collapseGroups, legendOf, neighbourhood } from "../lib/diagrams/graphModel";
import { isMenuKey } from "../lib/menuKey";
import { bind, flag, keepOf, keyMenuPoint, viewPoint, type Part } from "./remoteCtx";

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
const MINI_W = 150;
const MINI_H = 100;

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
  const open = p.group.collapsible === true;
  const box = make("g", open ? { class: "ui-graph-group cursor-pointer outline-none", "data-graph-group": p.group.id, tabindex: 0, role: "button", "aria-label": `${p.group.label}, fold` } : { class: "ui-graph-group" }, svg);
  make("rect", { x: p.x, y: p.y, width: p.w, height: p.h, rx: 8, class: "fill-surface-2 stroke-border", "stroke-dasharray": "4 3" }, box);
  if (open) make("rect", { x: p.x, y: p.y, width: p.w, height: 18, rx: 8, fill: "transparent" }, box);
  text(`${open ? "▾ " : ""}${p.group.label}`, { x: p.x + 8, y: p.y + 13, class: "fill-muted", "font-size": 11, "font-weight": 600 }, box, p.w - 16);
}

function drawEdge(svg: SVGSVGElement, e: Layout["edges"][number], prefix: string): void {
  const tone = toneOf(e.edge.tone);
  const line = make("g", { class: "ui-graph-edge", "data-from": e.edge.from, "data-to": e.edge.to }, svg);
  const dash: Record<string, string> = e.edge.dashed ? { "stroke-dasharray": "5 4" } : {};
  make("path", { d: e.path, fill: "none", "stroke-width": 1.5, class: LINE[tone], "marker-end": `url(#${prefix}-${tone})`, ...dash }, line);
  if (!e.edge.label) return;
  text(e.edge.label, { x: e.lx, y: e.ly, "text-anchor": "middle", "font-size": 10, class: "fill-muted stroke-surface", "paint-order": "stroke", "stroke-width": 3, "data-graph-edge-label": "" }, line, 120);
}

/** The short mark on a box's top-right corner. */
function drawBadge(node: SVGElement, p: Layout["nodes"][number]): void {
  const mark = typeof p.node.badge === "string" ? p.node.badge.trim() : "";
  if (mark === "") return;
  const shown = mark.length > 12 ? `${mark.slice(0, 11)}…` : mark;
  const tone = toneOf(p.node.badgeTone);
  const w = Math.max(16, shown.length * 6.2 + 10);
  const x = p.x + p.w - w + 4;
  const y = p.y - 7;
  const badge = make("g", { class: "ui-graph-badge" }, node);
  make("rect", { x, y, width: w, height: 14, rx: 7, "stroke-width": 1, class: BOX[tone] }, badge);
  make("text", { x: x + w / 2, y: y + 10.5, "text-anchor": "middle", "font-size": 9, "font-weight": 700, class: INK[tone] }, badge).textContent = shown;
}

function drawNode(svg: SVGSVGElement, p: Layout["nodes"][number]): void {
  const tone = toneOf(p.node.tone);
  const words = p.node.label ?? p.node.id;
  const detail = p.node.detail;
  const dim: Record<string, number> = p.node.dim ? { opacity: 0.45 } : {};
  const badge = typeof p.node.badge === "string" && p.node.badge.trim() !== "" ? p.node.badge.trim() : "";
  const spoken = [words, detail, badge].filter(Boolean).join(", ");
  const node = make("g", {
    class: "ui-graph-node cursor-pointer outline-none",
    "data-graph-node": p.node.id,
    tabindex: 0,
    role: "button",
    "aria-label": spoken,
    ...dim,
  }, svg);
  make("rect", { x: p.x, y: p.y, width: p.w, height: p.h, rx: 6, "stroke-width": 1.2, class: BOX[tone] }, node);
  const cx = p.x + p.w / 2;
  text(words, { x: cx, y: p.y + (detail ? 19 : 20), "text-anchor": "middle", "font-size": 12, "font-weight": 600, class: INK[tone] }, node, p.w - 12);
  if (detail) text(detail, { x: cx, y: p.y + 35, "text-anchor": "middle", "font-size": 10, class: "fill-muted" }, node, p.w - 12);
  drawBadge(node, p);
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

/** A small overview of the whole layout: boxes and thin lines, no words; its boxes carry `data-graph-node` too. */
export function drawMinimap(g: Layout): SVGSVGElement {
  const scale = Math.min(1, MINI_W / Math.max(1, g.width), MINI_H / Math.max(1, g.height));
  const svg = make("svg", { viewBox: `0 0 ${g.width} ${g.height}`, width: Math.max(1, Math.round(g.width * scale)), height: Math.max(1, Math.round(g.height * scale)), role: "group", "aria-label": "Overview", class: "ui-graph-minimap block" });
  for (const p of g.groups) make("rect", { x: p.x, y: p.y, width: p.w, height: p.h, rx: 8, class: "fill-surface-2 stroke-border" }, svg);
  for (const e of g.edges) make("path", { d: e.path, fill: "none", "stroke-width": 1, "vector-effect": "non-scaling-stroke", class: LINE[toneOf(e.edge.tone)] }, svg);
  for (const p of g.nodes) {
    make("rect", { x: p.x, y: p.y, width: p.w, height: p.h, rx: 4, "stroke-width": 1, "vector-effect": "non-scaling-stroke", class: `${BOX[toneOf(p.node.tone)]} cursor-pointer`, "data-graph-node": p.node.id }, svg);
  }
  return svg;
}

/** The ids of the nodes of `svg` set to the outline of a chosen one. */
function outline(svg: SVGSVGElement, selected: string, width: [string, string]): void {
  for (const n of svg.querySelectorAll<SVGElement>("[data-graph-node]")) {
    const on = n.dataset.graphNode === selected && selected !== "";
    if (n.classList.contains("ui-graph-node")) n.setAttribute("aria-pressed", String(on));
    const rect = n.tagName === "rect" ? n : n.querySelector("rect");
    rect?.setAttribute("stroke-width", on ? width[0] : width[1]);
    rect?.classList.toggle("stroke-accent", on);
  }
}

let drawn = 0;

/** Dims the nodes and arrows outside `near` (when given), and hides the arrow labels not touching `id` when `onlySelected`. */
function applyFocus(root: SVGElement, id: string, near: Set<string> | null, onlySelected: boolean): void {
  for (const n of root.querySelectorAll<SVGElement>("[data-graph-node]")) n.style.opacity = near && !near.has(n.dataset.graphNode ?? "") ? "0.25" : "";
  for (const e of root.querySelectorAll<SVGElement>(".ui-graph-edge")) {
    const touches = id !== "" && (e.dataset.from === id || e.dataset.to === id);
    e.style.opacity = near && !touches ? "0.15" : "";
    for (const l of e.querySelectorAll<SVGElement>("[data-graph-edge-label]")) l.style.display = onlySelected && !touches ? "none" : "";
  }
}

export const RemoteGraph: Part = (props) => {
  const prefix = `graph-${++drawn}`;
  // The graph as text: equal text, same drawing (a view reading it again keeps the zoom).
  const key = createMemo(() => JSON.stringify([props.node.props.nodes, props.node.props.edges, props.node.props.groups, props.node.props.direction]));
  // Only `key` is tracked: a prop record with equal JSON must not draw the graph again.
  const folded = createMemo(() => {
    key();
    return untrack(() => {
      const p = props.node.props;
      const c = clean(p.nodes, p.edges, p.groups);
      return { ...collapseGroups(c.nodes, c.edges, c.groups), notes: c.notes, direction: p.direction };
    });
  });
  const graph = createMemo(() => {
    const f = folded();
    const l = layout({ nodes: f.nodes, edges: f.edges, groups: f.groups, direction: f.direction });
    return { ...l, notes: [...f.notes, ...l.notes] };
  });
  const label = () => textOf(props.node.props.label) || "Graph";
  const fit = () => (props.node.props.fit === "none" ? "none" : "width");
  const svg = createMemo(() => draw(graph(), label(), prefix));
  const mini = createMemo(() => (flag(props.node.props.minimap) && graph().nodes.length > 0 ? drawMinimap(graph()) : null));
  const legend = createMemo(() => legendOf(props.node.props.legend));
  // The chosen node as drawn: one of a collapsed group stands for its box.
  const selected = () => {
    const id = textOf(props.node.props.selected);
    return folded().hidden.get(id) ?? id;
  };

  // The outline of the selected node, without drawing again.
  createEffect(() => {
    const id = selected();
    outline(svg(), id, ["2.6", "1.2"]);
    const m = mini();
    if (m) outline(m, id, ["2.4", "1"]);
  });

  // Focus on the neighbours of the selected node, and the labels of its arrows only.
  createEffect(() => {
    const root = svg();
    const id = selected();
    const g = graph();
    const near = props.node.props.focus === "neighbours" && id !== "" ? neighbourhood(id, g.nodes.map((p) => p.node), g.edges.map((e) => e.edge)) : null;
    const onlySelected = props.node.props.edgeLabels === "selected";
    applyFocus(root, id, near, onlySelected);
  });

  /** The node or group heading `target` is in, as what pressing it means. */
  const press = (target: EventTarget | null): void => {
    const el = target as Element | null;
    const id = el?.closest<SVGElement>("[data-graph-node]")?.dataset.graphNode;
    if (id != null) {
      const group = folded().boxes.get(id);
      if (group === undefined) props.ctx.rt.event(props.node.id, "select", { id });
      else props.ctx.rt.event(props.node.id, "toggle", { id: group, collapsed: false });
      return;
    }
    const heading = el?.closest<SVGElement>("[data-graph-group]")?.dataset.graphGroup;
    if (heading != null) props.ctx.rt.event(props.node.id, "toggle", { id: heading, collapsed: true });
  };

  /** A right-click or the Menu key on a node: `contextmenu` with its id, when the view listens. */
  const menu = (e: Event, at: { x: number; y: number }, via: "mouse" | "key"): void => {
    const id = (e.target as Element | null)?.closest<SVGElement>("[data-graph-node]")?.dataset.graphNode;
    if (id == null || !props.ctx.rt.tree.listens(props.node.id, "contextmenu")) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    props.ctx.rt.event(props.node.id, "contextmenu", { key: id, ...at, via });
  };

  return (
    <div
      ref={(el) => {
        // Before `bind`'s own listeners, so a node's menu carries its id and the empty space's does not.
        el.addEventListener("contextmenu", (e) => { menu(e, viewPoint(props.ctx, e.clientX, e.clientY), "mouse"); });
        el.addEventListener("keydown", (e) => { if (isMenuKey(e)) menu(e, keyMenuPoint(props.ctx, e.target), "key"); });
        bind(el, props.node.id, props.ctx);
      }}
      class="ui-graph"
      role="presentation"
      data-node={props.node.id}
      onClick={(e) => { press(e.target); }}
      onKeyDown={(e) => {
        if ((e.key === "Enter" || e.key === " ") && (e.target.closest("[data-graph-node]") ?? e.target.closest("[data-graph-group]"))) {
          e.preventDefault();
          press(e.target);
        }
      }}
    >
      <Show when={graph().nodes.length > 0} fallback={<p class="ui-text" data-emphasis="low" role="note">{textOf(props.node.props.empty) || "Nothing to draw."}</p>}>
        <div class="relative">
          <Show when={svg()} keyed>
            {(drawing) => <DiagramViewer svg={drawing} label={label()} fit={fit()} zoom inPage keep={keepOf(props.node)} />}
          </Show>
          <Show when={mini()}>
            {(m) => <div class="ui-graph-minimap-box absolute inset-be-2 inset-s-2 z-1 rounded-sm border border-border bg-surface/90 p-1 shadow-pop">{m()}</div>}
          </Show>
        </div>
      </Show>
      <Show when={legend().length > 0}>
        <ul class="ui-graph-legend m-0 mt-1 flex list-none flex-wrap gap-x-3 gap-y-1 p-0 text-xs text-muted" aria-label="Legend">
          <For each={legend()}>
            {(item) => (
              <li class="flex items-center gap-1">
                <svg width="16" height="10" aria-hidden="true">
                  <Show
                    when={item.kind === "edge"}
                    fallback={<rect x="1" y="1" width="14" height="8" rx="2" stroke-width="1.2" class={BOX[toneOf(item.tone)]} />}
                  >
                    <line x1="0" y1="5" x2="16" y2="5" stroke-width="1.5" stroke-dasharray={item.dashed ? "4 3" : undefined} class={LINE[toneOf(item.tone)]} />
                  </Show>
                </svg>
                {item.label}
              </li>
            )}
          </For>
        </ul>
      </Show>
      <Show when={graph().notes.length > 0}>
        <p class="ui-text" data-emphasis="low" role="note">{graph().notes.join(" ")}</p>
      </Show>
    </div>
  );
};
