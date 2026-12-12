// Which lent view a `ui-slot` runs in a view slot that a plugin owns (a Dashboard panel), read from
// the `workspace/<slug>/plugins` snapshot's `slotViews` (wiki: Dashboard plugin, "How a panel is
// drawn"). Pure, so the rules are tested without a socket.

import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { SlotViewEntry } from "@bindings/SlotViewEntry";

/** What a `ui-slot` naming `slot` and `contribution` in a view of `host` runs. */
export type HostedLookup =
  /** The slot is not the hosting plugin's own: only its owner hosts views in it. */
  | { kind: "not-owner" }
  /** No added plugin lends that view to that slot (not added, removed, or never lent). */
  | { kind: "missing" }
  | { kind: "found"; plugin: PluginView; entry: SlotViewEntry };

/** Whether `slot` is one of `host`'s own (`dashboard.panel` for `dashboard`). */
export function ownsSlot(host: string, slot: string): boolean {
  return host !== "" && slot.length > host.length + 1 && slot.startsWith(`${host}.`);
}

/**
 * The view `contribution` (`<plugin>.<id>`, as `runner.runs`) lends to `slot`, when `host` owns
 * the slot. The plugin must be added (an available one lends nothing); whether the view is
 * offered now (its `when`, its plugin failed) is the owner's to know from `slot.list`.
 */
export function hostedViewOf(snapshot: PluginsSnapshot | undefined, host: string, slot: string, contribution: string): HostedLookup {
  if (!ownsSlot(host, slot)) return { kind: "not-owner" };
  return lentViewOf(snapshot, slot, contribution);
}

/** The widget `contribution` (`<plugin>.<id>`) names in the core slot `shell.widget`: any added plugin may offer one. */
export function widgetOf(snapshot: PluginsSnapshot | undefined, contribution: string): HostedLookup {
  return lentViewOf(snapshot, "shell.widget", contribution);
}

function lentViewOf(snapshot: PluginsSnapshot | undefined, slot: string, contribution: string): HostedLookup {
  const dot = contribution.lastIndexOf(".");
  if (dot <= 0 || dot === contribution.length - 1 || !snapshot) return { kind: "missing" };
  const pluginId = contribution.slice(0, dot);
  const id = contribution.slice(dot + 1);
  // Own keys only: a contribution named `constructor.x` must not find Object's own function.
  if (!Object.hasOwn(snapshot.plugins, pluginId)) return { kind: "missing" };
  const plugin = snapshot.plugins[pluginId];
  const added = plugin?.added ?? null;
  if (!plugin || added === null) return { kind: "missing" };
  const entry = plugin.slotViews.find((e) => e.slot === slot && e.id === id);
  return entry ? { kind: "found", plugin, entry } : { kind: "missing" };
}
