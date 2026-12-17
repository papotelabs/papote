// What the workspace's plugins lend each shell slot, read from the `workspace/<slug>/plugins`
// snapshot. Pure, so the rules (order, addresses, failed plugins) are tested without a socket.

import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { Side } from "@bindings/Side";
import type { StatusView } from "@bindings/StatusView";
import type { TabEntry } from "@bindings/TabEntry";
import { NO_FACTS, whenHolds, type ShellFacts } from "./when";

/** Path parts the URL format keeps for Papote's own pages; a plugin tab cannot take them. */
const RESERVED = new Set(["conversations", "plugins", "customisations", "settings"]);

export interface PluginTab {
  plugin: PluginView;
  tab: TabEntry;
  /** Its part of the address: `/w/<ws>/<segment>`. */
  segment: string;
}

/**
 * The snapshot's plugins, in no order. An entry the server set to `null` (a plugin no longer
 * found, as after an uninstall) is gone.
 */
export function pluginViews(snapshot: PluginsSnapshot): PluginView[] {
  return Object.values(snapshot.plugins).filter((p): p is PluginView => p !== null);
}

/** Ids in code unit order (not the locale's). */
export function compareIds(a: string, b: string): number {
  if (a === b) return 0;
  return a < b ? -1 : 1;
}

/** Plugins in a stable order: by id. */
export function pluginList(snapshot: PluginsSnapshot | undefined): PluginView[] {
  if (!snapshot) return [];
  return pluginViews(snapshot).sort((a, b) => compareIds(a.id, b.id));
}

/**
 * The plugins that go with one of Papote's conversation providers, and the plugin their tabs
 * follow: the snapshot says nothing of providers (no manifest field names one), so the list is
 * kept here. Add a provider plugin's id when one ships.
 */
const PROVIDER_LEAD = "claude";
const PROVIDER_PLUGINS: ReadonlySet<string> = new Set(["mammouth", "mistral"]);

/**
 * The default order of the header tabs' plugins: by id, except that the provider plugins come
 * together right after Claude's (where it would be when it is not added), among them by id.
 */
export function compareTabPlugins(a: string, b: string): number {
  const lead = (id: string) => (PROVIDER_PLUGINS.has(id) ? PROVIDER_LEAD : id);
  const rank = (id: string) => (PROVIDER_PLUGINS.has(id) ? 1 : 0);
  return compareIds(lead(a), lead(b)) || rank(a) - rank(b) || compareIds(a, b);
}

/**
 * The header tabs plugins lend, in plugin order (`compareTabPlugins`) then manifest order: the
 * default order, which the person's saved one (state/tabOrder.ts) rearranges. A tab is addressed
 * by its bare id (`/w/dev/dice`); when two plugins lend the same id, the first keeps it and the
 * other is left out (see the report: an open question). A tab whose `when` does not hold for
 * `facts` is left out too, keeping its id from a later plugin; `null` lists every tab, `when` aside.
 */
export function pluginTabs(snapshot: PluginsSnapshot | undefined, facts: ShellFacts | null = NO_FACTS): PluginTab[] {
  const taken = new Set<string>();
  const tabs: PluginTab[] = [];
  const plugins = snapshot ? pluginViews(snapshot).sort((a, b) => compareTabPlugins(a.id, b.id)) : [];
  for (const plugin of plugins) {
    for (const tab of plugin.tabs) {
      const segment = tab.id.toLowerCase();
      if (RESERVED.has(segment) || taken.has(segment)) continue;
      taken.add(segment);
      if (facts !== null && !whenHolds(tab.when, plugin, facts)) continue;
      tabs.push({ plugin, tab, segment });
    }
  }
  return tabs;
}

/** The tab the address names; `/w/<ws>` alone is the first tab. */
export function tabAt(tabs: readonly PluginTab[], segment: string | null): PluginTab | null {
  if (segment === null) return tabs[0] ?? null;
  return tabs.find((t) => t.segment === segment) ?? null;
}

export interface PluginStatus {
  plugin: PluginView;
  item: StatusView;
  index: number;
}

/**
 * Where a `shell.status` item is drawn: one end of the status bar, or the top bar, after the
 * header tabs (`area: "header"`) or right after the workspace switcher (`area: "workspace"`).
 */
export type StatusPlace = Side | "header" | "workspace";

/** Whether `item` is drawn at `place`: a header or workspace item ignores its `side`. */
function drawnAt(item: StatusView, place: StatusPlace): boolean {
  if (place === "header" || place === "workspace") return item.area === place;
  return item.area !== "header" && item.area !== "workspace" && item.side === place;
}

/** Status items for one end of the bar, or the header, whose `when` holds for `facts`. */
export function statusItems(snapshot: PluginsSnapshot | undefined, place: StatusPlace, facts: ShellFacts = NO_FACTS): PluginStatus[] {
  const items: PluginStatus[] = [];
  for (const plugin of pluginList(snapshot)) {
    if (plugin.state === "failed") continue;
    plugin.status.forEach((item, index) => {
      if (drawnAt(item, place) && whenHolds(item.when, plugin, facts)) items.push({ plugin, item, index });
    });
  }
  return items;
}

/** The view path drawing `owner`'s cards of `kind`, or null (then the fallback shows). */
export function cardViewOf(snapshot: PluginsSnapshot | undefined, owner: string, kind: string): string | null {
  // Own keys only: an owner named `constructor` must not find Object's own function.
  if (!snapshot || !Object.hasOwn(snapshot.plugins, owner)) return null;
  const plugin = snapshot.plugins[owner];
  if (!plugin) return null;
  return plugin.cards.find((c) => c.kind === kind)?.view ?? null;
}

/**
 * Whether the work area should leave the tab the address names: it was shown, is gone now that
 * the plugins are read, and its plugin was removed from the workspace (`pluginGone`). The work
 * area then goes to the workspace's first tab, rather than "There is no tab". A tab missing for
 * any other reason (its plugin's view republished without its tabs for a moment, as while it
 * restarts) is waited for: leaving then would drop the person on the first tab for nothing.
 */
export function tabWentAway(lastShown: string | null, segment: string | null, found: boolean, ready: boolean, pluginGone: boolean): boolean {
  return ready && !found && pluginGone && segment !== null && segment === lastShown;
}

/**
 * Whether `plugin` is no longer added to the workspace the snapshot is of: absent, `null`, or not
 * added. A failed one is not gone: a manifest that cannot be read (as while it is rebuilt) also
 * reads as not added, and comes back.
 */
export function pluginGoneFrom(snapshot: PluginsSnapshot | undefined, plugin: string | null): boolean {
  if (plugin === null || !snapshot) return false;
  if (!Object.hasOwn(snapshot.plugins, plugin)) return true;
  const view = snapshot.plugins[plugin];
  return !view || (view.added === null && view.state !== "failed");
}
