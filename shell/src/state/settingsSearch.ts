// Settings' search (the box above the side list, ui/settings/SettingsSearch.tsx): which sub-pages a
// typed text finds. A sub-page is found by its category's and its own label, or by one of the
// cards it holds: the shell places of `crates/papote-core/src/places.json` whose route is that
// page (their title and description, as `find_place` reads them) and the page's own lead. A page
// the side list does not show (MCP servers while its flag is off) is not searched. Pure: the words
// come in as labels, the places as the parsed table.

import {
  SETTINGS_CATEGORY_IDS,
  pageIdOf,
  visiblePages,
  type PageGates,
  type SettingsCategoryId,
  type SettingsPageId,
} from "./settingsCategories";

/** A card or setting of a sub-page, as the search reads it. */
export interface SearchCard {
  /** Its title, shown under the page it was found on; empty for a page's lead. */
  title: string;
  description: string;
  /** The fragment that brings it into view (`#<anchor>`, state/settingsAnchor.ts), when it has one. */
  anchor: string | null;
}

/** One entry of the side list the search may find: a sub-page, or a plugin's own page. */
export interface SearchEntry {
  category: SettingsCategoryId;
  categoryLabel: string;
  /** The sub-page; null for a plugin's own page. */
  page: SettingsPageId | null;
  /** The plugin whose settings page it is; null for a sub-page of the tree. */
  plugin: string | null;
  label: string;
  cards: readonly SearchCard[];
}

/** An entry the text found, and the card it was found by when its labels alone did not match. */
export interface SearchHit {
  entry: SearchEntry;
  card: SearchCard | null;
}

/** The labels of the tree, as the side list writes them. */
export interface SearchLabels {
  category: (id: SettingsCategoryId) => string;
  page: (id: SettingsPageId) => string;
}

/** Lower case, accents off: "Débit" is found by "debit". */
function fold(text: string): string {
  return text.normalize("NFD").replace(/\p{M}+/gu, "").toLowerCase();
}

/** The words of a typed text, folded; none for a blank one. */
export function searchWords(query: string): string[] {
  return fold(query).split(/[^\p{L}\p{N}]+/u).filter((w) => w !== "");
}

function text(row: object, key: string): string | null {
  const value: unknown = Object.hasOwn(row, key) ? (row as Record<string, unknown>)[key] : undefined;
  return typeof value === "string" ? value : null;
}

/** The sub-page a place's route is on or under (`/settings/plugins/marketplace/install/file`); null off Settings. */
function pageOfRoute(route: string): SettingsPageId | null {
  const parts = /^\/settings\/([^/?#]+)\/([^/?#]+)/.exec(route);
  return parts === null ? null : pageIdOf(parts[1] ?? null, parts[2] ?? null);
}

/**
 * The cards of each sub-page, from the parsed places table: every place whose route is a Settings
 * page, in the table's order. A row that is not a place, or is elsewhere in the shell, is skipped.
 */
export function placeCards(table: unknown): Map<SettingsPageId, SearchCard[]> {
  const cards = new Map<SettingsPageId, SearchCard[]>();
  if (!Array.isArray(table)) return cards;
  for (const row of table as unknown[]) {
    if (typeof row !== "object" || row === null) continue;
    const page = pageOfRoute(text(row, "route") ?? "");
    const title = text(row, "title");
    if (page === null || title === null) continue;
    const card: SearchCard = { title, description: text(row, "description") ?? "", anchor: text(row, "anchor") };
    cards.set(page, [...(cards.get(page) ?? []), card]);
  }
  return cards;
}

/**
 * What the search reads, in the side list's order: the sub-pages the list shows under `gates`
 * with their cards, then under Plugins one entry per plugin added to the workspace.
 */
export function searchEntries(
  gates: PageGates,
  labels: SearchLabels,
  cards: ReadonlyMap<SettingsPageId, readonly SearchCard[]>,
  plugins: readonly { id: string; name: string }[] = [],
): SearchEntry[] {
  return SETTINGS_CATEGORY_IDS.flatMap((category) => {
    const categoryLabel = labels.category(category);
    const pages = visiblePages(category, gates).map((page): SearchEntry => ({
      category, categoryLabel, page, plugin: null, label: labels.page(page), cards: cards.get(page) ?? [],
    }));
    const own = category !== "plugins" ? [] : plugins.map((p): SearchEntry => ({
      category, categoryLabel, page: null, plugin: p.id, label: p.name, cards: [],
    }));
    return [...pages, ...own];
  });
}

/**
 * The entries `query` finds, in their order; null for a blank text (nothing is searched). Every
 * word must be in the entry's labels (its category's and its own), or in those and one card's
 * title and description: two words never match across two cards.
 */
export function searchSettings(query: string, entries: readonly SearchEntry[]): SearchHit[] | null {
  const words = searchWords(query);
  if (words.length === 0) return null;
  const found = (hay: string) => words.every((w) => hay.includes(w));
  const hits: SearchHit[] = [];
  for (const entry of entries) {
    const labels = fold(`${entry.categoryLabel} ${entry.label}`);
    if (found(labels)) {
      hits.push({ entry, card: null });
      continue;
    }
    const card = entry.cards.find((c) => found(`${labels} ${fold(c.title)} ${fold(c.description)}`));
    if (card !== undefined) hits.push({ entry, card });
  }
  return hits;
}

/** The hits under their categories, both in the side list's order. */
export interface HitGroup {
  category: SettingsCategoryId;
  label: string;
  hits: SearchHit[];
}

export function hitsByCategory(hits: readonly SearchHit[]): HitGroup[] {
  const groups: HitGroup[] = [];
  for (const hit of hits) {
    const last = groups.at(-1);
    if (last?.category === hit.entry.category) last.hits.push(hit);
    else groups.push({ category: hit.entry.category, label: hit.entry.categoryLabel, hits: [hit] });
  }
  return groups;
}
