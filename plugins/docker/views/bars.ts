// The Docker tab's page toolbars, under its tabs, drawn from what the tab passes: Containers' (Show
// every container; start every stopped container of the project, or stop every running one) and
// Connections' (the project, Graph / Table, the focus and the scan's badge as controls; the scans
// and Copy as Mermaid as actions). The state stays in `tab.ts`.

import { el, type ElementNode, type ToolbarItem } from "@papote/plugin/view";
import { plain } from "./answers.ts";
import { scanBadge } from "./rows.ts";
import type { Container, Scan } from "./model.ts";
import type { Strings } from "./strings.ts";

export interface ContainersBar {
  list: Container[];
  busy: boolean;
  all: boolean;
  start(ids: string[]): void;
  stop(ids: string[]): void;
  every(on: boolean): void;
}

/** The Containers page's toolbar: Show every container as its control; Start stopped, Stop running. */
export function containersBar(w: Strings, b: ContainersBar): ElementNode {
  const stopped = b.list.filter((c) => c.inProject && c.state !== "running").map((c) => c.id);
  const running = b.list.filter((c) => c.inProject && c.state === "running").map((c) => c.id);
  const items: ToolbarItem[] = [];
  if (stopped.length > 0) items.push({ key: "start", label: w.plural("containers.startStopped", stopped.length), icon: "play", disabled: b.busy });
  if (running.length > 0) items.push({ key: "stop", label: w.plural("containers.stopRunning", running.length), icon: "square", disabled: b.busy, show: "auto" });
  const press: Record<string, () => void> = { start: () => b.start(stopped), stop: () => b.stop(running) };
  const every = el("ui-checkbox", { label: w.t("containers.every"), checked: b.all }, [], { change: (e) => b.every(e.checked) });
  return el("ui-page-toolbar", { label: w.t("containers.label"), overflowLabel: w.t("containers.more"), items }, [every], { press: ({ key }) => { press[key]?.(); } });
}

export type ConnectionsAction = "scan" | "single" | "longer" | "stop" | "mermaid";

export interface ConnectionsBar {
  projects: string[];
  project: string | null;
  /** A project is open, so there is something to scan and draw. */
  open: boolean;
  scan: Scan | null | undefined;
  busy: boolean;
  shape: "graph" | "table";
  focus: string | null;
  scanSeconds: number;
  setProject(project: string): void;
  setShape(shape: "graph" | "table"): void;
  clearFocus(): void;
  act(key: ConnectionsAction): void;
}

const ACTIONS: readonly ConnectionsAction[] = ["scan", "single", "longer", "stop", "mermaid"];

/** The project switch, when the workspace has several compose projects. */
function projectSwitch(w: Strings, b: ConnectionsBar): ElementNode {
  return el("ui-segmented", { label: w.t("conn.project"), collapse: true, value: b.project ?? "", options: b.projects.map((p) => ({ value: p, label: plain(p) })) }, [], {
    change: ({ value }) => {
      const next = b.projects.find((p) => p === value);
      if (next !== undefined) b.setProject(next);
    },
  });
}

/** The Connections page's toolbar; null when it has nothing to hold. */
export function connectionsBar(w: Strings, b: ConnectionsBar): ElementNode | null {
  const controls: ElementNode[] = b.projects.length > 1 ? [projectSwitch(w, b)] : [];
  const items: ToolbarItem[] = [];
  if (b.open) {
    const s = b.scan;
    const running = s?.state === "running";
    const off = b.busy || running;
    controls.push(el("ui-segmented", { label: w.t("conn.showAs"), value: b.shape, options: [{ value: "graph", label: w.t("conn.graph") }, { value: "table", label: w.t("conn.table") }] }, [], {
      change: ({ value }) => b.setShape(value === "table" ? "table" : "graph"),
    }));
    if (b.focus) controls.push(el("ui-chip", { selected: true, label: w.t("conn.focus", { name: plain(b.focus) }) }, [], { press: () => b.clearFocus() }));
    if (s) controls.push(scanBadge(w, s, running));
    items.push(
      { key: "scan", label: w.t("conn.scan", { seconds: b.scanSeconds }), tone: "primary", disabled: off },
      { key: "single", label: w.t("conn.single"), disabled: off, show: "auto" },
      { key: "longer", label: w.t("conn.longer"), disabled: off, show: "auto" },
      ...(running ? [{ key: "stop", label: w.t("conn.stop"), tone: "danger" as const }] : []),
      { key: "mermaid", label: w.t("conn.mermaid"), show: "auto" },
    );
  }
  if (controls.length === 0 && items.length === 0) return null;
  return el("ui-page-toolbar", { label: w.t("tab.connections"), overflowLabel: w.t("conn.more"), items }, controls, {
    press: ({ key }) => {
      const action = ACTIONS.find((a) => a === key);
      if (action) b.act(action);
    },
  });
}
