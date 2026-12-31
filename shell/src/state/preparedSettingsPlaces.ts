// The names of the places a prepared conversation is offered at, in words (wiki: Prepared
// conversations › Settings › Prepared conversations): Papote's own, a plugin's tab or pane, and a
// plugin's offer (`files.editor-selection` is "Files: editor selection"), from the names the
// plugins snapshot holds. The place itself stays the data; this is what the person reads.

import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { addedPlugins } from "../plugins/contributions";
import { pluginTabs } from "../plugins/slots";
import { pst } from "./preparedSettingsStrings";

/** The place of the New-conversation form's wand. */
export const START_PLACE = "start";
/** A message's menu. */
export const MESSAGE_PLACE = "conversation/message";
/** The ▾ part of the conversation list's ＋ New: it gives only `fact.workspace` and `fact.plugin`. */
export const NEW_MENU_PLACE = "new-menu";

/** The plugins', tabs' and panes' names, by id (a tab by its id lower case, a pane by `<plugin>:<id>`). */
export interface PlaceNames {
  plugins: ReadonlyMap<string, string>;
  tabs: ReadonlyMap<string, string>;
  panes: ReadonlyMap<string, string>;
}

const NO_NAMES: PlaceNames = { plugins: new Map(), tabs: new Map(), panes: new Map() };

export function placeNamesOf(snapshot: PluginsSnapshot | undefined): PlaceNames {
  const plugins = new Map<string, string>();
  const panes = new Map<string, string>();
  for (const p of addedPlugins(snapshot)) {
    plugins.set(p.id, p.name);
    for (const pane of p.panes) panes.set(`${p.id}:${pane.id}`, pane.title);
  }
  // The tab the router opens at an id: when two plugins lend one, its rule picks the owner, not the order they were added in.
  const tabs = new Map(pluginTabs(snapshot, null).map((t) => [t.segment, t.tab.title] as const));
  return { plugins, tabs, panes };
}

/** An id in words: `editor-selection` is "editor selection". */
function words(id: string): string {
  const out = id.replaceAll(/[-_]+/g, " ").trim();
  return out === "" ? id : out;
}

const TAB = /^tab:([^/]+)(\/title)?$/;
/** `pane:<plugin>:<id>/…` as the shell opens it, or a bare `pane:<id>/…` as an own preset may name it. */
const PANE = /^pane:(?:([^/:]+):)?([^/:]+)\/(title|item)$/;
/** A plugin's offer: `<plugin>.<offer name>`. */
const OFFER = /^([a-z0-9][a-z0-9-]*)\.(.+)$/;

function paneName(m: RegExpExecArray, names: PlaceNames): string {
  const plugin = m[1];
  const id = m[2] ?? "";
  const pane = (plugin === undefined ? undefined : names.panes.get(`${plugin}:${id}`)) ?? words(id);
  const place = pst(m[3] === "item" ? "place.paneItem" : "place.pane", { pane });
  return plugin === undefined ? place : pst("place.of", { plugin: names.plugins.get(plugin) ?? plugin, place });
}

/** A place in words: Papote's own, a tab, a pane, a plugin's offer; any other as written. */
export function placeName(place: string, names: PlaceNames = NO_NAMES): string {
  if (place === START_PLACE) return pst("place.start");
  if (place === MESSAGE_PLACE) return pst("place.message");
  if (place === NEW_MENU_PLACE) return pst("place.newMenu");
  const tab = TAB.exec(place);
  if (tab) {
    const id = (tab[1] ?? "").toLowerCase();
    return pst(tab[2] === undefined ? "place.tab" : "place.tabTitle", { tab: names.tabs.get(id) ?? names.plugins.get(id) ?? words(id) });
  }
  const pane = PANE.exec(place);
  if (pane) return paneName(pane, names);
  const offer = OFFER.exec(place);
  if (offer) return pst("place.of", { plugin: names.plugins.get(offer[1] ?? "") ?? offer[1] ?? "", place: words(offer[2] ?? "") });
  return place;
}
