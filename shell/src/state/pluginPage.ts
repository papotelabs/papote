// The parts of a plugin's settings page below its form (mockup generic/plugin-settings.html): what
// it lends, what it may touch, who uses it, and its log. Pure: the page's components read these.

import type { Adds } from "@bindings/Adds";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { WorkspaceEntry } from "@bindings/WorkspaceEntry";
import { pluginSettingsHref } from "./routes";
import { addRows, type AddRow } from "./storePage";

/** The id of "What it may touch", and the address fragment a refusal card links to it with. */
export const GRANTS_ANCHOR = "plugin-grants";

/** A plugin's settings page in the workspace `ws`, at "What it may touch". */
export function pluginGrantsHref(plugin: string, ws: string | null = null): string {
  return `${pluginSettingsHref(plugin, ws)}#${GRANTS_ANCHOR}`;
}

/** "What it lends": the store page's rows, but its settings, which are the page itself. */
export function lentRows(adds: Adds): AddRow[] {
  return addRows(adds).filter((r) => r.key !== "settings");
}

/** The kinds of resource a grant can hold, as "What it may touch" names those it holds none of. */
export type TouchKind = "files" | "network" | "programs" | "secrets";

/** The kinds the grant `p` gives nothing of, in a fixed order. */
export function untouched(p: PluginPermissions): TouchKind[] {
  const out: TouchKind[] = [];
  if (p.files.read.length + p.files.write.length + p.files.cache.length === 0) out.push("files");
  if (p.network.length === 0) out.push("network");
  if (p.programs.always.length + p.programs.detect.length === 0) out.push("programs");
  if (p.secrets.length === 0) out.push("secrets");
  return out;
}

/** The workspaces `plugin` is added to, in the order the list has them (by slug). */
export function workspacesUsing(list: readonly WorkspaceEntry[], plugin: string): WorkspaceEntry[] {
  return list.filter((w) => w.plugins.some((p) => p.id === plugin));
}
