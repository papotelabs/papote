// What the workspace's plugins lend the slots of piece 4 (wiki: Plugin manifest, "The slots
// Files needs"): panes, menus, viewers, commands, search providers and link schemes, read from
// the `workspace/<slug>/plugins` snapshot with `when` evaluated. Pure, so the order and the
// rules are tested without a page.

import type { CommandEntry } from "@bindings/CommandEntry";
import type { LinkEntry } from "@bindings/LinkEntry";
import type { MenuEntry } from "@bindings/MenuEntry";
import type { PaneEntry } from "@bindings/PaneEntry";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { SearchEntry } from "@bindings/SearchEntry";
import type { ViewerEntry } from "@bindings/ViewerEntry";
import { globMatch } from "./glob";
import { compareIds, pluginTabs, pluginViews, type PluginTab } from "./slots";
import { whenHolds, type ShellFacts } from "./when";

/** The added plugins in the order they were added (then by id): "the person's plugin order". */
export function addedPlugins(snapshot: PluginsSnapshot | undefined): PluginView[] {
  if (!snapshot) return [];
  return pluginViews(snapshot)
    .filter((p) => p.added !== null)
    .sort((a, b) => {
      const at = (a.added?.addedAt ?? 0) - (b.added?.addedAt ?? 0);
      return at === 0 ? compareIds(a.id, b.id) : at;
    });
}

// ---------- Links ----------

export interface LinkOwner {
  plugin: PluginView;
  link: LinkEntry;
}

/** Scheme → its owner: the first added plugin claiming it (conflicts at add are piece 15). */
export function linkOwners(snapshot: PluginsSnapshot | undefined): Map<string, LinkOwner> {
  const owners = new Map<string, LinkOwner>();
  for (const plugin of addedPlugins(snapshot)) {
    for (const link of plugin.links) if (!owners.has(link.scheme)) owners.set(link.scheme, { plugin, link });
  }
  return owners;
}

/**
 * The open file, for `when.file`: the sub-path of the shown tab when that tab is lent by the
 * owner of `file:` links (Files), `server/src/main.rs` for `/w/dev/files/server/src/main.rs`.
 * Any other tab's sub-path is not a file. Read from the tabs as lent, before `when`, so a tab
 * hidden by `when.file` cannot change which file is open.
 */
export function openFile(snapshot: PluginsSnapshot | undefined, segment: string | null, path: readonly string[]): string | null {
  if (segment === null || path.length === 0) return null;
  const owner = linkOwners(snapshot).get("file");
  if (!owner) return null;
  const tab = pluginTabs(snapshot, null).find((t) => t.segment === segment);
  return tab?.plugin.id === owner.plugin.id ? path.join("/") : null;
}

// ---------- Panes ----------

export interface PluginPane {
  plugin: PluginView;
  pane: PaneEntry;
  /** Its name in the address, `?pane=<plugin>:<id>`. */
  key: string;
}

const paneKey = (plugin: PluginView, pane: PaneEntry) => `${plugin.id}:${pane.id}`;

/** Panes on `bar` whose `when` holds: by `order` (absent last), the owner's first, plugin order, manifest order. */
function panesOn(snapshot: PluginsSnapshot | undefined, bar: (p: PaneEntry) => boolean, owner: string | null, facts: ShellFacts): PluginPane[] {
  const found: { entry: PluginPane; rank: [number, number, number, number] }[] = [];
  addedPlugins(snapshot).forEach((plugin, pluginIndex) => {
    plugin.panes.forEach((pane, index) => {
      if (!bar(pane) || !whenHolds(pane.when, plugin, facts)) return;
      const rank: [number, number, number, number] = [pane.order ?? Number.POSITIVE_INFINITY, plugin.id === owner ? 0 : 1, pluginIndex, index];
      found.push({ entry: { plugin, pane, key: paneKey(plugin, pane) }, rank });
    });
  });
  found.sort((a, b) => {
    for (let i = 0; i < 4; i++) {
      const d = (a.rank[i] ?? 0) - (b.rank[i] ?? 0);
      if (d !== 0 && !Number.isNaN(d)) return d;
    }
    return 0;
  });
  return found.map((f) => f.entry);
}

/** The panes of a tab's left column (`bar: "tab:<tab id>"`, named as the address names the tab). */
export function tabPanes(snapshot: PluginsSnapshot | undefined, tab: PluginTab | null, facts: ShellFacts): PluginPane[] {
  if (!tab) return [];
  const bar = `tab:${tab.segment}`;
  return panesOn(snapshot, (p) => p.bar.toLowerCase() === bar, tab.plugin.id, facts);
}

/** The panes of the right bar (`bar: "right"`), after Conversations and Activity. */
export function rightPanes(snapshot: PluginsSnapshot | undefined, facts: ShellFacts): PluginPane[] {
  return panesOn(snapshot, (p) => p.bar === "right", null, facts);
}

/** `?pane=none` shows no pane; without `?pane`, the first; an unknown one, none. */
export const NO_PANE = "none";

/** The pane the address opens among `panes`. */
export function openPane(panes: readonly PluginPane[], param: string | null): PluginPane | null {
  if (param === null) return panes[0] ?? null;
  return panes.find((p) => p.key === param) ?? null;
}

// ---------- Menus ----------

/** A menu's place as the shell opens it: a bare pane id is the declaring plugin's own (`pane:<plugin>:<id>/…`), a tab id lower case. */
export function normalizePlace(plugin: string, place: string): string {
  const pane = /^pane:([^/:]+)\/(title|item)$/.exec(place);
  if (pane) return `pane:${plugin}:${pane[1] ?? ""}/${pane[2] ?? ""}`;
  const tab = /^tab:([^/]+)\/title$/.exec(place);
  if (tab) return `tab:${(tab[1] ?? "").toLowerCase()}/title`;
  return place;
}

/**
 * The place of a conversation's own menus (a list row's right-click, the open conversation's ⋯
 * and its header's right-click; state/conversationPluginItems.ts). Its entries run a `handler`, a
 * `command` or a `copy`: the core refuses a `submenu` and a preset (`prepared`) there.
 */
export const CONVERSATION_ITEM_PLACE = "conversation/item";

export interface MenuItem {
  plugin: PluginView;
  entry: MenuEntry;
  /** The entry's title, or its command's. */
  title: string;
  icon: string | null;
  /** Keys shown beside it, as written (the command's, or the entry's display key). */
  keys: string[];
  /** The command it runs, for a `command` item. */
  command: CommandEntry | null;
}

export interface MenuBlock {
  plugin: PluginView;
  /** Items by group; a separator between groups. */
  groups: MenuItem[][];
}

/** The keys shown beside an item: its command's, else its own display key. */
function menuKeys(entry: MenuEntry, command: CommandEntry | null): string[] {
  if (command) return command.keys;
  return entry.keys === undefined ? [] : [entry.keys];
}

/** The item `entry` makes at `place`, or null when it is a preset's or its `when` (or its command's) does not hold. */
function menuItemOf(plugin: PluginView, entry: MenuEntry, place: string, facts: ShellFacts): MenuItem | null {
  // A preset comes from `prepared.list`, the person's changes applied (plugins/preparedMenu.ts).
  if (entry.prepared !== undefined) return null;
  if (normalizePlace(plugin.id, entry.place) !== place || !whenHolds(entry.when, plugin, facts)) return null;
  const command = entry.command === undefined ? null : (plugin.commands.find((c) => c.id === entry.command) ?? null);
  if (entry.command !== undefined && (!command || !whenHolds(command.when, plugin, facts))) return null;
  return {
    plugin,
    entry,
    title: entry.title ?? command?.title ?? entry.id,
    icon: entry.icon ?? command?.icon ?? null,
    keys: menuKeys(entry, command),
    command,
  };
}

/** The items of `plugin` at `place` whose `when` holds, by group (in the order first declared), each group as declared. */
function menuGroups(plugin: PluginView, place: string, facts: ShellFacts): Map<string, MenuItem[]> {
  const groups = new Map<string, MenuItem[]>();
  for (const entry of plugin.menus) {
    const item = menuItemOf(plugin, entry, place, facts);
    if (!item) continue;
    const group = entry.group ?? "";
    const list = groups.get(group) ?? [];
    list.push(item);
    groups.set(group, list);
  }
  return groups;
}

/**
 * The items every running plugin lends `place` whose `when` holds for `context`: one block per
 * plugin, the owner's (the plugin whose view or tab the menu opened on) first, then in plugin
 * order. Inside a block, groups in the order they are first declared, items by `priority`
 * (higher first), then as declared.
 */
export function menuBlocks(
  snapshot: PluginsSnapshot | undefined,
  place: string,
  context: Readonly<Record<string, unknown>>,
  file: string | null,
  owner: string | null,
): MenuBlock[] {
  const facts: ShellFacts = { file, context };
  const blocks: MenuBlock[] = [];
  for (const plugin of addedPlugins(snapshot)) {
    if (plugin.state === "failed") continue;
    const groups = menuGroups(plugin, place, facts);
    if (groups.size === 0) continue;
    // Array.prototype.sort is stable: equal priorities keep their declaration order.
    const sorted = [...groups.values()].map((items) => [...items].sort((a, b) => b.entry.priority - a.entry.priority));
    blocks.push({ plugin, groups: sorted });
  }
  const at = blocks.findIndex((b) => b.plugin.id === owner);
  if (at > 0) blocks.unshift(...blocks.splice(at, 1));
  return blocks;
}

// ---------- Viewers ----------

/** What a `shell.viewer` slot shows: `{ name, path?, mime, size?, source }`. */
export interface ViewerTarget {
  name: string;
  path?: string;
  mime: string;
}

export interface ViewerChoice {
  plugin: PluginView;
  viewer: ViewerEntry;
  /** `<plugin>.<id>`: the person's choice names it so. */
  key: string;
  /** 3: a glob matched; 2: the exact mime; 1: a `type/*` mime. */
  rank: number;
}

function rankOf(viewer: ViewerEntry, target: ViewerTarget): number {
  const where = target.path ?? target.name;
  if (viewer.match.glob.some((g) => globMatch(g, where))) return 3;
  const mime = target.mime.split(";")[0]?.trim().toLowerCase() ?? "";
  if (mime === "") return 0;
  if (viewer.match.mime.includes(mime)) return 2;
  const type = mime.split("/")[0] ?? "";
  return viewer.match.mime.some((m) => m.endsWith("/*") && m.slice(0, -2) === type) ? 1 : 0;
}

/** Every viewer of a running plugin matching `target`, best first: specificity, `priority`, plugin order. */
export function viewersFor(snapshot: PluginsSnapshot | undefined, target: ViewerTarget): ViewerChoice[] {
  const found: ViewerChoice[] = [];
  for (const plugin of addedPlugins(snapshot)) {
    if (plugin.state === "failed") continue;
    for (const viewer of plugin.viewers) {
      const rank = rankOf(viewer, target);
      if (rank > 0) found.push({ plugin, viewer, key: `${plugin.id}.${viewer.id}`, rank });
    }
  }
  // Stable: equal rank and priority keep plugin then manifest order.
  return found.sort((a, b) => b.rank - a.rank || b.viewer.priority - a.viewer.priority);
}

/** The viewer to draw: the person's choice when it matches, else the best match, else none. */
export function pickViewer(snapshot: PluginsSnapshot | undefined, target: ViewerTarget, choice: string | null): ViewerChoice | null {
  const all = viewersFor(snapshot, target);
  return (choice === null ? undefined : all.find((v) => v.key === choice)) ?? all[0] ?? null;
}

// ---------- Commands and search (the Ctrl K palette, piece 8) ----------

export interface PluginCommand {
  plugin: PluginView;
  command: CommandEntry;
  /** `<plugin>.<id>`, as `notify`'s `command` and the key bindings name it. */
  key: string;
}

/** The commands of the running plugins whose `when` holds, in plugin then manifest order. */
export function commandList(snapshot: PluginsSnapshot | undefined, facts: ShellFacts): PluginCommand[] {
  const out: PluginCommand[] = [];
  for (const plugin of addedPlugins(snapshot)) {
    if (plugin.state === "failed") continue;
    for (const command of plugin.commands) {
      if (whenHolds(command.when, plugin, facts)) out.push({ plugin, command, key: `${plugin.id}.${command.id}` });
    }
  }
  return out;
}

export interface SearchProvider {
  plugin: PluginView;
  provider: SearchEntry;
  key: string;
}

/** The search providers asked for a query, in plugin order (wiki: Core slot handlers, "shell.search"). */
export function searchProviders(snapshot: PluginsSnapshot | undefined, facts: ShellFacts): SearchProvider[] {
  const out: SearchProvider[] = [];
  for (const plugin of addedPlugins(snapshot)) {
    if (plugin.state === "failed") continue;
    for (const provider of plugin.search) {
      if (whenHolds(provider.when, plugin, facts)) out.push({ plugin, provider, key: `${plugin.id}.${provider.id}` });
    }
  }
  return out;
}
