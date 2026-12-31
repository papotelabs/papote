// Which presets a place offers (wiki: Prepared conversations › The wand button and the menu
// items): from `prepared.list`, the visible ones of the place whose plugin runs and whose `when`
// holds, in the person's order, else `group` then `priority`; each disabled with "needs …" when the
// place lacks a fact its prompt names. And how they join a `shell.menu`: after the items of their
// plugin's block, the person's own in a block of their own, last. Pure: tested without a page.

import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import { addedPlugins, normalizePlace, type MenuBlock, type MenuItem } from "../plugins/contributions";
import { whenHolds } from "../plugins/when";
import { factsLacking } from "./prepared";
import { prt } from "./preparedStrings";
import { compareText } from "./compare";

/** The plugin id of the person's own presets. */
export const OWN = "own";

/** The place of the conversation list's split ＋ New button's ▾ part. */
export const NEW_MENU = "new-menu";

/** The icon of a preset that names none. */
export const WAND = "wand";

export interface PresetItem {
  preset: PreparedPreset;
  /** The plugin that shipped it; null for the person's own. */
  plugin: PluginView | null;
  /** Its `data-menu-item`: `prepared.<plugin>.<entry id>`, `prepared.own.<n>`. */
  id: string;
  icon: string;
  /** The facts its prompt names that the place does not give: it is disabled while any is. */
  missing: string[];
}

/** Where a menu or a wand stands: the request's place and facts, and the open file for `when`. */
export interface PresetPlace {
  workspace: string;
  place: string;
  context: Readonly<Record<string, unknown>>;
  file: string | null;
}

/** The place `place` of a preset as the shell opens it: a plugin's bare pane id is its own, a tab id lower case. */
function shellPlace(plugin: string, place: string): string {
  return plugin === OWN ? place : normalizePlace(plugin, place);
}

/** The first place a preset is offered at, as the shell opens it. */
export function placeOfPreset(preset: Pick<PreparedPreset, "plugin" | "place">): string {
  return shellPlace(preset.plugin, preset.place);
}

/**
 * The preset's own `places` entry for the place the shell opened (`pane:explorer/item` for the
 * shell's `pane:files:explorer/item`): what the core holds, so what `prepared.render` and
 * `prepared.start` take. The shell's own when none matches.
 */
export function corePlace(preset: Pick<PreparedPreset, "plugin" | "place" | "places">, at: string): string {
  const listed = preset.places.length > 0 ? preset.places : [preset.place];
  return listed.find((place) => shellPlace(preset.plugin, place) === at) ?? at;
}

/** Every place a preset is offered at, as the shell opens them (`place` alone when `places` is empty). */
export function placesOfPreset(preset: Pick<PreparedPreset, "plugin" | "place" | "places">): string[] {
  const listed = preset.places.length > 0 ? preset.places : [preset.place];
  return listed.map((place) => shellPlace(preset.plugin, place));
}

/**
 * The person's order first (`order`, lower first), then the rest by `group` (in the order each is
 * first listed) and `priority` (higher first); otherwise as listed: the sort is stable.
 */
function sortPresets(list: PreparedPreset[]): PreparedPreset[] {
  const groups = new Map<string, number>();
  for (const p of list) {
    const key = `${p.plugin}\u0000${p.group ?? ""}`;
    if (!groups.has(key)) groups.set(key, groups.size);
  }
  const groupAt = (p: PreparedPreset) => groups.get(`${p.plugin}\u0000${p.group ?? ""}`) ?? 0;
  return [...list].sort((a, b) => {
    if (a.order !== undefined && b.order !== undefined) return a.order - b.order;
    if (a.order !== undefined) return -1;
    if (b.order !== undefined) return 1;
    return groupAt(a) - groupAt(b) || b.priority - a.priority;
  });
}

/** The presets `at` offers, visible and in order, each with what of the place's facts it lacks. */
export function presetsAt(presets: readonly PreparedPreset[] | undefined, snapshot: PluginsSnapshot | undefined, at: PresetPlace): PresetItem[] {
  if (!presets || presets.length === 0) return [];
  const running = new Map<string, PluginView>();
  for (const p of addedPlugins(snapshot)) if (p.state !== "failed") running.set(p.id, p);
  const facts = { file: at.file, context: at.context };
  const shown = presets.filter((p) => {
    if (p.hidden || !placesOfPreset(p).includes(at.place)) return false;
    if (p.plugin === OWN) return true;
    const plugin = running.get(p.plugin);
    return plugin !== undefined && whenHolds(p.when, plugin, facts);
  });
  return sortPresets(shown).map((preset) => ({
    preset,
    plugin: preset.plugin === OWN ? null : (running.get(preset.plugin) ?? null),
    id: `prepared.${preset.id}`,
    icon: preset.icon ?? WAND,
    missing: factsLacking(preset.uses.fact, at.context),
  }));
}

/** What the New menu says a preset does: "asks 3 things", "shows the message first" (env only), or "opens in the composer". */
export function startsHow(preset: PreparedPreset): string {
  if (!preset.needsDialog) return prt("starts.composer");
  const asked = preset.inputs.length;
  if (asked === 0) return prt("starts.preview");
  return prt(asked === 1 ? "starts.askOne" : "starts.ask", { count: asked });
}

/** The second line of a preset in the New menu: what it needs when disabled, else its setup and how it starts. */
export function newMenuDetail(item: PresetItem): string {
  return needsOf(item) ?? [setupSummary(item.preset.choice), startsHow(item.preset)].filter((s) => s !== "").join(" · ");
}

/** "needs path, lines" for a preset that cannot start here; undefined for one that can. */
export function needsOf(item: PresetItem): string | undefined {
  return item.missing.length === 0 ? undefined : prt("needs", { facts: item.missing.join(", ") });
}

/** A setup as the wand's list says it: agent, provider, model and effort as set, `·` between. */
export function setupSummary(choice: ChoicePatch | undefined): string {
  if (!choice) return "";
  const parts: string[] = [];
  if (choice.agent !== undefined) parts.push(choice.agent);
  if (choice.provider !== undefined) parts.push(choice.provider);
  if (choice.model !== undefined) parts.push(choice.model);
  if (choice.effort !== undefined && choice.effort !== null) parts.push(prt("effort", { effort: choice.effort }));
  return parts.join(" · ");
}

/** Who shipped it, as the wand's list names it: the plugin's name, or "you". */
export function sourceOf(item: PresetItem): string {
  return item.plugin?.name ?? prt("from.own");
}

/** The second line of a preset in the wand's list: what it needs when disabled, else where it is from and its setup. */
export function wandDetail(item: PresetItem): string {
  return needsOf(item) ?? [sourceOf(item), setupSummary(item.preset.choice)].filter((s) => s !== "").join(" · ");
}

/** What the list depends on in the plugins' snapshot: each plugin's id, version, state and whether it is added. */
export function pluginsKey(snapshot: PluginsSnapshot | undefined): string {
  if (!snapshot) return "";
  const parts: string[] = [];
  for (const [key, p] of Object.entries(snapshot.plugins)) {
    if (p) parts.push(`${key}@${p.version}:${p.state}:${p.added === null ? "-" : "+"}`);
  }
  parts.sort(compareText);
  return parts.join("|");
}

/** One block of a `shell.menu`: a plugin's items and presets, or the person's own presets. */
export interface MenuSection {
  /** The plugin's id, or OWN. */
  key: string;
  /** Its head: the plugin's name, or Papote's for the person's own. */
  name: string;
  /** The plugin's items by group (none for the person's own). */
  groups: MenuItem[][];
  /** Its presets, after a separator. */
  presets: PresetItem[];
}

/**
 * The plugins' blocks with each preset added to its plugin's block (a block of its own when the
 * plugin lends the place nothing else: the owner's first, else after the others), and the
 * person's own presets in a block of their own, last.
 */
export function menuSections(blocks: readonly MenuBlock[], presets: readonly PresetItem[], owner: string | null): MenuSection[] {
  const sections: MenuSection[] = blocks.map((b) => ({ key: b.plugin.id, name: b.plugin.name, groups: b.groups, presets: [] }));
  const own: PresetItem[] = [];
  for (const item of presets) {
    if (item.plugin === null) {
      own.push(item);
      continue;
    }
    let section = sections.find((s) => s.key === item.plugin?.id);
    if (!section) {
      section = { key: item.plugin.id, name: item.plugin.name, groups: [], presets: [] };
      if (item.plugin.id === owner) sections.unshift(section);
      else sections.push(section);
    }
    section.presets.push(item);
  }
  if (own.length > 0) sections.push({ key: OWN, name: prt("block.own"), groups: [], presets: own });
  return sections;
}
