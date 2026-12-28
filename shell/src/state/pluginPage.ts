// The parts of a plugin's settings page below its form (mockup generic/plugin-settings.html): what
// it lends, what it may touch, who uses it, and its log. Pure: the page's components read these.

import type { Adds } from "@bindings/Adds";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { WorkspaceEntry } from "@bindings/WorkspaceEntry";
import { pluginTabs } from "../plugins/slots";
import { pluginSettingsHref } from "./routes";
import { addRows, type AddRow } from "./storePage";

/** The id of "What it may touch", and the address fragment a refusal card links to it with. */
export const GRANTS_ANCHOR = "plugin-grants";

/** A plugin's settings page in the workspace `ws`, at "What it may touch". */
export function pluginGrantsHref(plugin: string, ws: string | null = null): string {
  return `${pluginSettingsHref(plugin, ws)}#${GRANTS_ANCHOR}`;
}

/** "What it lends": the store page's rows, but its settings, which are the page itself. `nameOf`: a plugin's name, for another plugin's slot. */
export function lentRows(adds: Adds, nameOf?: (plugin: string) => string | null): AddRow[] {
  return addRows(adds, nameOf).filter((r) => r.key !== "settings");
}

/**
 * The address segment of the tab `plugin` lends that the workspace's tab strip shows (its first
 * one not hidden by the person), or null: its page's Open goes there.
 */
export function shownTabOf(snapshot: PluginsSnapshot | undefined, plugin: string, hidden: readonly string[]): string | null {
  return pluginTabs(snapshot).find((t) => t.plugin.id === plugin && !hidden.includes(t.segment))?.segment ?? null;
}

/**
 * The id of the secret a permission item names (`secret:email/imap1Password`, or as a manifest
 * asks it, `secret:imap1Password`) for plugin `plugin`; null for any other item.
 */
export function secretIdOf(item: string, plugin: string): string | null {
  if (!item.startsWith("secret:")) return null;
  const rest = item.slice("secret:".length);
  return rest.startsWith(`${plugin}/`) ? rest.slice(plugin.length + 1) : rest;
}

/**
 * The title a person knows a secret item by, from `titles` (the `"type": "secret"` setting's
 * title, else the label `permissions.secrets` gives it) by id; null when it has none: the item
 * is shown as it is.
 */
export function secretTitleOf(item: string, plugin: string, titles: Readonly<Record<string, string | undefined>>): string | null {
  const id = secretIdOf(item, plugin);
  if (id === null || !Object.hasOwn(titles, id)) return null;
  return titles[id]?.trim() || null;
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
