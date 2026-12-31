// Settings › Prepared conversations' pure part (wiki: Prepared conversations › Screens › 4): the
// list's groups, its filter and counts by place (a preset shows at each of its `places`), the places
// a preset can be offered at and the facts each gives, and the edits of the list (show or hide, a
// place's switch). The editor's form is preparedForm.ts's. No store, no socket: tested without a page.

import type { MenuPlace } from "@bindings/MenuPlace";
import type { MissingSetup } from "@bindings/MissingSetup";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import type { PresetChange } from "@bindings/PresetChange";
import type { PresetEdit } from "@bindings/PresetEdit";
import { CONVERSATION_ITEM_PLACE, addedPlugins, normalizePlace } from "../plugins/contributions";
import { OWN } from "./preparedMenu";
import { MESSAGE_PLACE, NEW_MENU_PLACE, START_PLACE, placeName, placeNamesOf, type PlaceNames } from "./preparedSettingsPlaces";
import { pst } from "./preparedSettingsStrings";

export { NEW_MENU_PLACE, START_PLACE, placeNamesOf, type PlaceNames };

/** The facts every place gives (`fact.workspace`, `fact.plugin`). */
export const ALWAYS_FACTS: readonly string[] = ["workspace", "plugin"];

/** The id of a place's row, which holds its wand switch (the New menu's: its ▾ part). */
export function placeRowId(place: string): string {
  return `place:${place}`;
}

/** The places a preset is offered at, as the shell opens them: a plugin's bare pane id is its own, a tab id lower case. */
export function placesOfPreset(preset: Pick<PreparedPreset, "plugin" | "places">): string[] {
  if (preset.plugin === OWN) return [...preset.places];
  return preset.places.map((p) => normalizePlace(preset.plugin, p));
}

/**
 * The facts a core place gives besides ALWAYS_FACTS, as the core knows them (`core_facts` in
 * `crates/papote-core/src/plugin/prepared.rs`); null when the shell cannot know them: a pane's
 * item (its view sets the row's facts) or a plugin's own menu place.
 */
export function coreFacts(place: string): string[] | null {
  if (place === START_PLACE || place === NEW_MENU_PLACE) return [];
  if (place === MESSAGE_PLACE) return ["conversation", "message", "role"];
  if (place === CONVERSATION_ITEM_PLACE) return ["conversation", "title", "workPlace", "folder"];
  if (place.startsWith("tab:")) return ["tab"];
  if (place.startsWith("pane:") && place.endsWith("/title")) return ["pane"];
  return null;
}

export interface PlaceOption {
  /** As the shell opens it. */
  place: string;
  /** The place in words (preparedSettingsPlaces.ts). */
  label: string;
  /** The name of the plugin that offers or names it; null for Papote's own. */
  plugin: string | null;
  /** Its facts beyond ALWAYS_FACTS; null when unknown. */
  facts: string[] | null;
}

function coreOption(place: string, names: PlaceNames, offered?: ReadonlyMap<string, string[]>): PlaceOption {
  return { place, label: placeName(place, names), plugin: null, facts: coreFacts(place) ?? offered?.get(place) ?? null };
}

/** The context fields each plugin-offered place gives (`menuPlaces` of the plugins' views), by full place name. */
function offeredFacts(plugins: readonly { menuPlaces?: MenuPlace[] }[]): Map<string, string[]> {
  const out = new Map<string, string[]>();
  for (const p of plugins) for (const m of p.menuPlaces ?? []) if (!out.has(m.place)) out.set(m.place, [...m.context]);
  return out;
}

/** Papote's own places, offered first: the New menu, Start, a message. */
export const PAPOTE_PLACES: readonly string[] = [NEW_MENU_PLACE, START_PLACE, MESSAGE_PLACE];

/**
 * The places a preset of the person's own can be offered at: Papote's (the New menu, `start`, a
 * message), then those the workspace's plugins name with a `shell.menu` entry or a preset, each
 * once, by plugin. `keep` (an own preset's current places) is listed even when no plugin names
 * them now. A conversation's own menu (`conversation/item`) is none of them: it takes no preset.
 */
export function placesOf(snapshot: PluginsSnapshot | undefined, presets: readonly PreparedPreset[], keep: readonly string[]): PlaceOption[] {
  const names = placeNamesOf(snapshot);
  const out: PlaceOption[] = PAPOTE_PLACES.map((p) => coreOption(p, names));
  const plugins = addedPlugins(snapshot);
  const offered = offeredFacts(plugins);
  const seen = new Set(out.map((o) => o.place));
  const push = (place: string, plugin: string | null) => {
    // A conversation's own menu takes no preset (the core refuses one there): never offered.
    if (seen.has(place) || place === CONVERSATION_ITEM_PLACE) return;
    seen.add(place);
    out.push({ ...coreOption(place, names, offered), plugin });
  };
  for (const p of plugins) {
    for (const m of p.menus) push(normalizePlace(p.id, m.place), p.name);
    for (const m of p.menuPlaces ?? []) push(m.place, p.name);
  }
  for (const p of presets) {
    if (p.plugin === OWN) continue;
    for (const place of placesOfPreset(p)) push(place, names.plugins.get(p.plugin) ?? p.plugin);
  }
  for (const place of keep) if (place !== "") push(place, null);
  return out;
}

/** A place in words, the plugins' names from `names` (placeNamesOf); the place as written when unknown. */
export function placeLabel(place: string, names?: PlaceNames): string {
  return placeName(place, names);
}

export interface PresetGroup {
  /** OWN, or the plugin's id. */
  key: string;
  presets: PreparedPreset[];
}

/** The person's own first, then each plugin's, in the order `prepared.list` gives them. */
export function groupPresets(presets: readonly PreparedPreset[]): PresetGroup[] {
  const own: PreparedPreset[] = [];
  const byPlugin = new Map<string, PreparedPreset[]>();
  for (const p of presets) {
    if (p.plugin === OWN) {
      own.push(p);
      continue;
    }
    const list = byPlugin.get(p.plugin);
    if (list) list.push(p);
    else byPlugin.set(p.plugin, [p]);
  }
  const groups: PresetGroup[] = own.length > 0 ? [{ key: OWN, presets: own }] : [];
  for (const [key, list] of byPlugin) groups.push({ key, presets: list });
  return groups;
}

/** The list's filter: every preset, the hidden ones, or those shown at one place. */
export type PresetFilter = { kind: "all" } | { kind: "hidden" } | { kind: "place"; place: string };

export function matchesFilter(preset: PreparedPreset, filter: PresetFilter): boolean {
  if (filter.kind === "all") return true;
  if (filter.kind === "hidden") return preset.hidden;
  return placesOfPreset(preset).includes(filter.place);
}

/** Each place that has a preset, with how many show there (a preset counts at each of its places), in order of first appearance. */
export function placeCounts(presets: readonly PreparedPreset[]): { place: string; count: number }[] {
  const counts = new Map<string, number>();
  for (const p of presets) {
    for (const place of new Set(placesOfPreset(p))) counts.set(place, (counts.get(place) ?? 0) + 1);
  }
  return [...counts].map(([place, count]) => ({ place, count }));
}

/**
 * The places the switches are listed for: each place with a preset, each whose switch is off, and
 * always the New menu, whose ▾ part shows in a workspace with or without a preset there; never a
 * message, which draws no wand (its presets are its right-click's alone).
 */
export function wandPlaces(presets: readonly PreparedPreset[], wandHidden: readonly string[]): string[] {
  const places = placeCounts(presets).map((p) => p.place);
  for (const place of [...wandHidden, NEW_MENU_PLACE]) if (!places.includes(place)) places.push(place);
  return places.filter((place) => place !== MESSAGE_PLACE);
}

/** The line flagging a setup field the workspace lacks. */
export function missingText(m: MissingSetup): string {
  const key = ({ agent: "missing.agent", provider: "missing.provider", model: "missing.model" } as const)[m.field];
  return pst(key, { value: m.value });
}

/**
 * The person's whole state of a preset as a change: what an own preset is, what a plugin's is
 * narrowed from. Its places (own), inputs, prompt and syntax always go with it, so a write of
 * another field (hidden, order) loses none of them.
 */
export function changeOf(preset: PreparedPreset): PresetChange {
  const change: PresetChange = {
    title: preset.title, prompt: preset.prompt, syntax: preset.syntax, inputs: preset.inputs.map((i) => ({ ...i })), hidden: preset.hidden,
  };
  if (preset.icon !== undefined) change.icon = preset.icon;
  if (preset.choice !== undefined) change.choice = preset.choice;
  if (preset.order !== undefined) change.order = preset.order;
  if (preset.plugin === OWN) change.places = [...preset.places];
  return change;
}

/** The edit that shows or hides a preset, its other fields as they are. */
export function hiddenEdit(preset: PreparedPreset, hidden: boolean): PresetEdit {
  const change = changeOf(preset);
  if (hidden) change.hidden = true;
  else delete change.hidden;
  return { id: preset.id, preset: change };
}

/** The edit of a place's switch (the wand's; the New menu's ▾ part): off keeps a row, on removes it. */
export function wandEdit(place: string, shown: boolean): PresetEdit {
  return { id: placeRowId(place), preset: shown ? {} : { wandHidden: true } };
}
