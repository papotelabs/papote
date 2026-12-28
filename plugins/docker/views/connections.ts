// The Docker tab's Connections page, as drawn from what the tab holds: the graph, the table and the
// Mermaid dialog. The state and the toolbar stay in `tab.ts`, which passes what each needs.

import { el, type Child, type ElementNode } from "@papote/plugin/view";
import { plain } from "./answers.ts";
import { graphOf, type Connections, type Link, type Svc } from "./model.ts";
import { linksTable, servicesTable } from "./rows.ts";

/** What the graph shows and does: the open project, the focused service, a press and a right-click on a node. */
export interface GraphOptions {
  project: string | null;
  focus: string | null;
  select: (id: string) => void;
  contextmenu: (service: string, at: { x: number; y: number }) => void;
}

/** The services as the `ui-graph` widget (the logic is graphOf, in model.ts); pressing a node focuses it. */
export function graphView(services: Svc[], links: Link[], shared: Set<string>, o: GraphOptions): ElementNode {
  const { nodes, edges } = graphOf(services, links, shared, o.focus);
  return el("ui-graph", {
    label: `Services of ${plain(o.project ?? "the project")} and who calls whom`,
    nodes,
    edges,
    groups: shared.size > 0 ? [{ id: "shared", label: "Shared" }] : [],
    selected: o.focus,
    focus: "neighbours",
    edgeLabels: "selected",
    legend: [
      { label: "Seen by a scan", kind: "edge" },
      { label: "Configured", kind: "edge", dashed: true },
    ],
    empty: "No service.",
  }, [], {
    select: (e) => { o.select(e.id); },
    contextmenu: (e) => { if (e.key !== undefined) o.contextmenu(e.key, { x: e.x, y: e.y }); },
  });
}

/** The connections as Mermaid text, with a Copy button; `close` shuts the dialog. */
export function mermaidDialog(text: string, close: () => void): ElementNode {
  return el("ui-dialog", { open: true, title: "Connections as Mermaid" }, [
    el("ui-text", { size: "small" }, ["Copy it with the button: a dashed arrow is configured, a solid one was seen by a scan."]),
    el("ui-code-block", { label: "Mermaid", text, language: "mermaid", copyLabel: "Copy Mermaid", copiedLabel: "Copied" }),
    el("ui-button", { emphasis: "low" }, ["Close"], { press: close }),
  ], { close });
}

/** The table shape: the services, then who calls whom. */
export function tableView(c: Extract<Connections, { state: "available" }>, shared: Set<string>): Child[] {
  const callers = new Map<string, Set<string>>();
  for (const l of c.links) callers.set(l.to, (callers.get(l.to) ?? new Set()).add(l.from));
  const out: Child[] = [el("ui-heading", { level: 3 }, ["Services"])];
  out.push(
    servicesTable(c.services, (name) => (shared.has(name) ? (callers.get(name)?.size ?? 0) : null)),
    el("ui-heading", { level: 3 }, ["Who calls whom"]),
  );
  if (c.links.length === 0) out.push(el("ui-empty", { title: "No link known", text: "Nothing in the compose configuration names another service. Run a scan while the app is in use to see the links it makes." }));
  else out.push(linksTable(c.links));
  out.push(el("ui-text", { size: "small" }, ["Only service names, ports and variable names are kept, never a value. A link nobody used during a scan is not seen."]));
  return out;
}
