// What the Docker tab keeps of the person's choices past a tab switch, a reload or a restart
// (`keptState()` of @papote/plugin/view, whose header is the manual): Show every container, and on
// Connections the project, Graph or Table and the focused service. What is shown (the page, the
// container whose log is open) is the address's. Never kept: Up's and Stop engine's confirmations,
// which are the person's press each time. A kept project or focus the engine no longer lists falls
// back to the default when read (tab.ts).

import { keptState } from "@papote/plugin/view";

/** The longest name kept (a compose project, a service). */
const MAX_NAME = 200;

/** A name, or null, as kept; undefined for anything else. */
export function readName(v: unknown): string | null | undefined {
  return typeof v === "string" && v !== "" && v.length <= MAX_NAME ? v : undefined;
}

const kept = keptState();

/** Show every container on the machine, not only the workspace's. */
export const keptAll = kept.field("containers.all", false, (v) => (typeof v === "boolean" ? v : undefined));
/** Connections drawn as a graph or a table. */
export const keptShape = kept.field<"graph" | "table">("conn.shape", "graph", (v) => (v === "graph" || v === "table" ? v : undefined));
/** The compose project Connections shows; null: the one the backend opens. */
export const keptProject = kept.field<string | null>("conn.project", null, readName);
/** The service the graph focuses on. */
export const keptFocus = kept.field<string | null>("conn.focus", null, readName);
