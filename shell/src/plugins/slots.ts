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
 * The plugins that show a provider Papote runs conversations on (Claude Code, Gemini CLI, Mistral, Mammouth, OpenAI):
 * their tabs sit together. Known by id, for no manifest field says a plugin is one.
 */
export const PROVIDER_PLUGINS: ReadonlySet<string> = new Set(["claude", "gemini", "mammouth", "mistral", "openai"]);

/**
 * Plugins in tab order: by id, but the provider plugins all at the first one's place, by id
 * among them; the others keep their order.
 */
export function tabPluginOrder(plugins: readonly PluginView[]): PluginView[] {
  const providers = plugins.filter((p) => PROVIDER_PLUGINS.has(p.id));
  const at = plugins.findIndex((p) => PROVIDER_PLUGINS.has(p.id));
  if (at < 0) return [...plugins];
  // Every plugin before `at` is not a provider plugin, so `others` starts with them.
  const others = plugins.filter((p) => !PROVIDER_PLUGINS.has(p.id));
  return [...others.slice(0, at), ...providers, ...others.slice(at)];
}

/**
 * The header tabs plugins lend, in plugin (`tabPluginOrder`) then manifest order, each tab with
 * an `after` moved behind the plugin it names (see `followed`). A tab is addressed by its bare
 * id (`/w/dev/dice`); when two plugins lend the same id, the first keeps it and the other is
 * left out (see the report: an open question). A tab whose `when` does not hold for `facts` is
 * left out too, once placed, keeping its id from a later plugin; `null` lists every tab, `when`
 * aside.
 */
export function pluginTabs(snapshot: PluginsSnapshot | undefined, facts: ShellFacts | null = NO_FACTS): PluginTab[] {
  const taken = new Set<string>();
  const tabs: PluginTab[] = [];
  for (const plugin of tabPluginOrder(pluginList(snapshot))) {
    for (const tab of plugin.tabs) {
      const segment = tab.id.toLowerCase();
      if (RESERVED.has(segment) || taken.has(segment)) continue;
      taken.add(segment);
      tabs.push({ plugin, tab, segment });
    }
  }
  const placed = followed(tabs);
  return facts === null ? placed : placed.filter((t) => whenHolds(t.tab.when, t.plugin, facts));
}

/**
 * `tabs` (in id order) with each tab whose `after` names another plugin with tabs here moved
 * just behind that plugin's last tab, after those already moved there, in id order. A tab whose
 * `after` names its own plugin or one without tabs, or whose references lead back to it (a
 * cycle), keeps its place.
 */
function followed(tabs: readonly PluginTab[]): PluginTab[] {
  const byPlugin = new Map<string, PluginTab[]>();
  for (const t of tabs) byPlugin.set(t.plugin.id, [...(byPlugin.get(t.plugin.id) ?? []), t]);
  const target = (t: PluginTab): string | null => {
    const after = t.tab.after;
    return after !== undefined && after !== t.plugin.id && byPlugin.has(after) ? after : null;
  };
  /** The tabs whose place `t`'s depends on: its target's own tabs that move too. */
  const deps = (t: PluginTab): PluginTab[] => {
    const after = target(t);
    return after === null ? [] : (byPlugin.get(after) ?? []).filter((u) => target(u) !== null);
  };
  const inCycle = (start: PluginTab): boolean => {
    const seen = new Set<PluginTab>();
    const stack = deps(start);
    for (let u = stack.pop(); u !== undefined; u = stack.pop()) {
      if (u === start) return true;
      if (seen.has(u)) continue;
      seen.add(u);
      stack.push(...deps(u));
    }
    return false;
  };
  const moving = new Set(tabs.filter((t) => target(t) !== null && !inCycle(t)));
  const list = tabs.filter((t) => !moving.has(t));
  const behind = new Map<string, PluginTab>();
  const done = new Set<PluginTab>();
  const place = (t: PluginTab, after: string): void => {
    if (done.has(t)) return;
    done.add(t);
    // What `t` follows is placed first; none of it is in a cycle, so this ends.
    for (const u of byPlugin.get(after) ?? []) {
      const next = target(u);
      if (next !== null && moving.has(u)) place(u, next);
    }
    const lastOwn = list.reduce((last, u, i) => (u.plugin.id === after ? i : last), -1);
    const previous = behind.get(after);
    const at = Math.max(lastOwn, previous === undefined ? -1 : list.indexOf(previous));
    list.splice(at + 1, 0, t);
    behind.set(after, t);
  };
  for (const t of tabs) {
    const after = target(t);
    if (after !== null && moving.has(t)) place(t, after);
  }
  return list;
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
