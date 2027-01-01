// The Docker tab's Connections page, as drawn from what the tab holds: the graph, the table and the
// Mermaid dialog. The state and the toolbar stay in `tab.ts`, which passes what each needs.

import { el, type Child, type ElementNode } from "@papote/plugin/view";
import { plain } from "./answers.ts";
import { graphOf, type Connections, type Container, type Link, type Svc } from "./model.ts";
import { linksTable, servicesTable } from "./rows.ts";
import type { Strings } from "./strings.ts";

/** What the graph shows and does: the open project, the focused service, a press and a right-click on a node. */
export interface GraphOptions {
  project: string | null;
  focus: string | null;
  select: (id: string) => void;
  contextmenu: (service: string, at: { x: number; y: number }) => void;
}

/** The services as the `ui-graph` widget (the logic is graphOf, in model.ts); pressing a node focuses it. */
export function graphView(w: Strings, services: Svc[], links: Link[], shared: Set<string>, o: GraphOptions): ElementNode {
  const { nodes, edges } = graphOf(services, links, shared, o.focus);
  return el("ui-graph", {
    label: w.t("conn.graphLabel", { project: plain(o.project ?? w.t("conn.theProject")) }),
    nodes,
    edges,
    groups: shared.size > 0 ? [{ id: "shared", label: w.t("conn.shared") }] : [],
    selected: o.focus,
    focus: "neighbours",
    edgeLabels: "selected",
    legend: [
      { label: w.t("conn.legendSeen"), kind: "edge" },
      { label: w.t("conn.legendConfigured"), kind: "edge", dashed: true },
    ],
    empty: w.t("conn.noService"),
    // Its zoom and pan, kept by the shell per project, come back when it is drawn again.
    keep: `graph:${o.project ?? ""}`,
  }, [], {
    select: (e) => { o.select(e.id); },
    contextmenu: (e) => { if (e.key !== undefined) o.contextmenu(e.key, { x: e.x, y: e.y }); },
  });
}

/** What the right-click menu of a graph node shows and does. */
export interface NodeMenuOptions {
  /** The containers that run the service. */
  containers: readonly Container[];
  focused: boolean;
  busy: boolean;
  /** Called before an action runs: the menu is no longer open. */
  dismiss: () => void;
  /** The menu was closed with no action: it goes away. */
  close: () => void;
  focus: () => void;
  logs: (c: Container) => void;
  start: (ids: string[]) => void;
  stop: (ids: string[]) => void;
}

/** The menu of a node: the actions the Containers table offers for its container(s), and the focus. */
export function nodeMenuOf(w: Strings, menu: { service: string; at: { x: number; y: number } }, o: NodeMenuOptions): ElementNode {
  const first = o.containers[0];
  const running = o.containers.filter((c) => c.state === "running").map((c) => c.id);
  const stopped = o.containers.filter((c) => c.state !== "running").map((c) => c.id);
  const act = (run: () => void) => () => { o.dismiss(); run(); };
  const item = (label: string, select: () => void, more: Record<string, unknown> = {}) => el("ui-menu-item", { label, ...more }, [], { select });
  const items: ElementNode[] = [item(o.focused ? w.t("menu.clearFocus") : w.t("menu.focus"), act(o.focus))];
  if (first) items.push(item(w.t("action.logs"), act(() => o.logs(first)), { icon: "scroll-text", disabled: o.busy }));
  if (stopped.length > 0) items.push(item(w.t("action.start"), act(() => o.start(stopped)), { icon: "play", disabled: o.busy }));
  if (running.length > 0) items.push(item(w.t("action.stop"), act(() => o.stop(running)), { icon: "square", disabled: o.busy }));
  if (!first) items.push(item(w.t("menu.noContainer"), o.close, { disabled: true }));
  return el("ui-menu", { open: true, at: menu.at, label: w.t("menu.label", { name: plain(menu.service) }) }, items, { close: o.close });
}

/** The connections as Mermaid text, with a Copy button; `close` shuts the dialog. */
export function mermaidDialog(w: Strings, text: string, close: () => void): ElementNode {
  return el("ui-dialog", { open: true, title: w.t("mermaid.title") }, [
    el("ui-text", { size: "small" }, [w.t("mermaid.text")]),
    el("ui-code-block", { label: w.t("mermaid.label"), text, language: "mermaid", copyLabel: w.t("mermaid.copy"), copiedLabel: w.t("mermaid.copied") }),
    el("ui-button", { emphasis: "low" }, [w.t("mermaid.close")], { press: close }),
  ], { close });
}

/** The table shape: the services, then who calls whom. */
export function tableView(w: Strings, c: Extract<Connections, { state: "available" }>, shared: Set<string>): Child[] {
  const callers = new Map<string, Set<string>>();
  for (const l of c.links) callers.set(l.to, (callers.get(l.to) ?? new Set()).add(l.from));
  const out: Child[] = [el("ui-heading", { level: 3 }, [w.t("conn.services")])];
  out.push(
    servicesTable(w, c.services, (name) => (shared.has(name) ? (callers.get(name)?.size ?? 0) : null)),
    el("ui-heading", { level: 3 }, [w.t("conn.callsWhom")]),
  );
  if (c.links.length === 0) out.push(el("ui-empty", { title: w.t("conn.noLink"), text: w.t("conn.noLinkText") }));
  else out.push(linksTable(w, c.links));
  out.push(el("ui-text", { size: "small" }, [w.t("conn.kept")]));
  return out;
}
