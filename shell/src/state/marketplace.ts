// Settings › Marketplace's browsing: the plugins as cards, and the search, category, source and
// sort that narrow them. Pure, so the rules are tested without a page.
//
// The plugins this Papote has found (a local folder's, an installed one), which the
// `workspace/<slug>/plugins` snapshot lists in full, each with whether it is added to that
// workspace (`added`); their category, publisher, logo and keywords are the manifest's, as
// `PluginView` carries them. Then the plugins the saved sources list (`plugin.remoteList`), laid
// over them by id (marketRemote.ts): one card per plugin.

import type { PluginOrigin } from "@bindings/PluginOrigin";
import type { PluginMark } from "@bindings/PluginMark";
import type { PluginRef } from "@bindings/PluginRef";
import type { PluginState } from "@bindings/PluginState";
import type { RemotePlugin } from "@bindings/RemotePlugin";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { UnusableRoot } from "@bindings/UnusableRoot";
import { pluginList, pluginTabs } from "../plugins/slots";
import { MAX_WORDS, cleanQuery } from "./query";
import { pluginsCount } from "./pluginCountStrings";
import { unusableList } from "./unusable";
import { foundFacts, groupOf, groupsOf, listedFacts, type RemoteFacts } from "./marketRemote";
import { compareText, lastWhere } from "./compare";

/**
 * The one source this build has: the local plugin folder it was started with (the repo's `plugins/`
 * in a debug build, or `--plugins-dir`), read at start and unsigned. Not the Papote catalogue,
 * the signed remote one, which does not exist yet (wiki: Updates and distribution › Local folders).
 */
export const LOCAL_SOURCE = { id: "local", label: "Local folder" } as const;
export type SortOrder = "relevance" | "recent" | "name";

/** A plugin as a marketplace card shows it. */
export interface MarketItem {
  id: string;
  name: string;
  description: string;
  version: string;
  /** The manifest's `category`; null when it has none. */
  category: string | null;
  /** The manifest's `publisher.name` (display only: never the origin badge); null when absent. */
  publisher: string | null;
  /** The manifest's `logo`, a path for `plugin.asset`; null: the card shows its icon. */
  logo: string | null;
  /** The manifest's `icon` (a Lucide name or `.svg` path); absent: none declared, or only a source lists it (the puzzle). */
  icon?: string;
  /** The manifest's `mark` (the tile draws it before `icon`); absent: none declared, or only a source lists it. */
  mark?: PluginMark;
  /** The manifest's `keywords`, which the search matches too. */
  keywords: string[];
  /**
   * The group it counts in and is filtered by: its saved source's id (installed from it, or only
   * listed by it), or one without a source (marketRemote.ts: a local folder, a file, recovered).
   */
  source: string;
  /** `found`: this Papote has it (`PluginView`); `remote`: only a source lists it. */
  kind: "found" | "remote";
  /** What the sources say of it; null when none lists it. */
  remote: RemoteFacts | null;
  /**
   * A local folder's plugin (with the installed one of its id it hides) or an installed one (with
   * where that version came from: "From a file"). Absent from an older server: local.
   */
  origin?: PluginOrigin;
  /** Added to the workspace the page was opened in (`PluginView.added`). */
  added: boolean;
  /** Its process in the workspace the page was opened in. */
  state: PluginState;
  error: string | null;
  /** A refused `plugin.json` (`folder:<name>`): listed with its fault, never as usable. */
  refused: boolean;
  /** The plugins added to that workspace that require it: Remove is off while any. */
  requiredBy: PluginRef[];
  /**
   * The file roots it could not start with here (`unusableHere`, `noFolder` included, kept current
   * by the core when the folder is set or cleared); none from a server that sends none.
   */
  unusable: UnusableRoot[];
  /** Its first header tab's address segment, for Open; null when it lends none. */
  tab: string | null;
  /**
   * Its manifest says `experimental`: listed, with a badge, only while Settings › Experimental's
   * "Experimental plugins" is on ({@link withoutExperimental}). For a plugin only a source lists, the
   * source's own `experimental`. Absent: not experimental (an older server).
   */
  experimental?: boolean;
}

/**
 * The cards to list: an experimental plugin only while `show` (the "Experimental plugins" flag) is
 * on, unless it is added to the workspace, so the person can still find and remove it. Pure.
 */
export function withoutExperimental(items: readonly MarketItem[], show: boolean): MarketItem[] {
  return show ? [...items] : items.filter((i) => i.experimental !== true || i.added);
}

/** The cards, from the plugins snapshot, in id order. */
export function marketItems(snapshot: PluginsSnapshot | undefined): MarketItem[] {
  const tabs = new Map<string, string>();
  for (const t of pluginTabs(snapshot)) if (!tabs.has(t.plugin.id)) tabs.set(t.plugin.id, t.segment);
  return pluginList(snapshot).map((p) => ({
    id: p.id,
    name: p.name,
    description: p.description,
    version: p.version,
    category: p.category?.trim() || null,
    publisher: p.publisher?.name.trim() || null,
    logo: p.logo ?? null,
    icon: p.icon,
    mark: p.mark,
    keywords: p.keywords,
    source: groupOf(p.origin),
    kind: "found" as const,
    remote: null,
    origin: p.origin,
    added: p.added !== null,
    state: p.state,
    error: p.error,
    refused: p.id.startsWith("folder:"),
    // An older server sends none: nothing known to require it.
    requiredBy: Array.isArray(p.requiredBy) ? p.requiredBy : [],
    unusable: unusableList(p.unusableHere),
    tab: tabs.get(p.id) ?? null,
    experimental: p.experimental === true,
  }));
}

/**
 * The found cards with the sources' listing laid over them, in id order: a found plugin keeps its
 * card (a local copy shadows as before), a plugin only listed gets its own.
 */
export function withRemote(found: readonly MarketItem[], listed: readonly RemotePlugin[]): MarketItem[] {
  const byId = new Map(listed.map((r) => [r.id, r]));
  const out = found.map((item) => {
    const r = byId.get(item.id);
    return r === undefined ? item : { ...item, icon: item.icon ?? r.icon, mark: item.mark ?? r.mark, remote: foundFacts(item.origin, r) };
  });
  const have = new Set(found.map((i) => i.id));
  for (const r of listed) if (!have.has(r.id)) out.push(listedItem(r));
  return out.sort((a, b) => compareText(a.id, b.id));
}

/** A plugin only a source lists: not installed here, so not added anywhere. */
function listedItem(r: RemotePlugin): MarketItem {
  return {
    id: r.id,
    name: r.name?.trim() || r.id,
    description: r.description ?? "",
    version: r.version,
    category: r.category?.trim() || null,
    publisher: r.publisher?.trim() || null,
    logo: null,
    icon: r.icon,
    mark: r.mark,
    keywords: r.keywords,
    source: r.source,
    kind: "remote",
    remote: listedFacts(r),
    added: false,
    state: "idle",
    error: null,
    refused: false,
    requiredBy: [],
    unusable: [],
    tab: null,
    experimental: r.experimental === true,
  };
}

export { MAX_QUERY, MAX_WORDS } from "./query";

/** Lower case, accents off, spaces collapsed: "Écrire  VITE" → "ecrire vite". */
export function fold(text: string): string {
  return text.normalize("NFD").replace(/\p{M}+/gu, "").toLowerCase().replace(/\s+/g, " ").trim();
}

/** The query's words, folded and unique; none for a blank query. Plain text: no pattern syntax. */
export function queryWords(query: string): string[] {
  const words = fold(cleanQuery(query)).split(" ").filter((w) => w !== "");
  return [...new Set(words)].slice(0, MAX_WORDS);
}

/** An item with its fields folded once, so typing does not fold every card again. */
export interface IndexedItem {
  item: MarketItem;
  name: string;
  description: string;
  category: string;
  publisher: string;
  /** The keywords, folded, one per entry. */
  keywords: string[];
}

export function indexItems(items: readonly MarketItem[]): IndexedItem[] {
  return items.map((item) => ({
    item,
    name: fold(item.name),
    description: fold(item.description),
    category: fold(item.category ?? ""),
    publisher: fold(item.publisher ?? ""),
    keywords: item.keywords.map(fold).filter((k) => k !== ""),
  }));
}

/**
 * How well an item matches: every word must be found in its name, description, category,
 * publisher or keywords, else null. The name weighs most (its start most of all), a keyword the
 * word starts next, the description least.
 */
export function matchScore(entry: IndexedItem, words: readonly string[]): number | null {
  let score = 0;
  for (const w of words) {
    let best = 0;
    if (entry.name.startsWith(w)) best = 8;
    else if (entry.name.includes(` ${w}`)) best = 6;
    else if (entry.name.includes(w)) best = 5;
    else if (entry.keywords.some((k) => k === w || k.startsWith(w))) best = 4;
    else if (entry.category.includes(w) || entry.publisher.includes(w) || entry.keywords.some((k) => k.includes(w))) best = 3;
    else if (entry.description.includes(w)) best = 1;
    if (best === 0) return null;
    score += best;
  }
  return score;
}

export interface MarketFilter {
  query: string;
  /** A category as `categoriesOf` gives it; null for All. */
  category: string | null;
  /** "all", a saved source's id, or a group without one (marketRemote.ts: local, file). */
  source: string;
  sort: SortOrder;
}

/** Newest published first; a plugin no source dates goes last. */
function byPublished(a: MarketItem, b: MarketItem): number {
  const x = a.remote?.published ?? null;
  const y = b.remote?.published ?? null;
  if (x === y) return 0;
  if (x === null) return 1;
  if (y === null) return -1;
  return y - x;
}

function byName(a: MarketItem, b: MarketItem): number {
  const n = a.name.localeCompare(b.name, undefined, { sensitivity: "base" });
  return n !== 0 ? n : compareText(a.id, b.id);
}

/** The cards the filter keeps, in its order; relevance without a query is by name, as are ties. */
export function filterItems(entries: readonly IndexedItem[], filter: MarketFilter): MarketItem[] {
  const words = queryWords(filter.query);
  const category = filter.category === null ? null : fold(filter.category);
  const kept: { item: MarketItem; score: number }[] = [];
  for (const entry of entries) {
    if (filter.source !== "all" && !groupsOf(entry.item).includes(filter.source)) continue;
    if (category !== null && entry.category !== category) continue;
    const score = matchScore(entry, words);
    if (score !== null) kept.push({ item: entry.item, score });
  }
  kept.sort((a, b) => {
    if (filter.sort === "relevance" && b.score !== a.score) return b.score - a.score;
    if (filter.sort === "recent") {
      const d = byPublished(a.item, b.item);
      if (d !== 0) return d;
    }
    return byName(a.item, b.item);
  });
  return kept.map((k) => k.item);
}

/** The categories the cards have, once each (first spelling kept), by name: the chips. */
export function categoriesOf(items: readonly MarketItem[]): string[] {
  const seen = new Map<string, string>();
  for (const i of items) {
    const label = i.category?.trim();
    if (label && !seen.has(fold(label))) seen.set(fold(label), label);
  }
  return [...seen.values()].sort((a, b) => a.localeCompare(b, undefined, { sensitivity: "base" }));
}

/** The first character of the name as one sees it (an emoji or accented letter whole), capitalised: the logo's stand-in. */
export function initial(name: string): string {
  const first = new Intl.Segmenter(undefined, { granularity: "grapheme" }).segment(name.trim())[Symbol.iterator]().next();
  return first.done ? "?" : first.value.segment.toLocaleUpperCase();
}

/**
 * What a card says it came from: "Local folder", the file an installed one was read from, or the
 * name of the source it was installed from (`sourceName` gives it from the id).
 */
export function sourceLine(origin: PluginOrigin | undefined, sourceName: (id: string) => string = (id) => id): string {
  if (origin?.kind !== "installed") return LOCAL_SOURCE.label;
  const o = origin.origin;
  if (o.kind === "file") return `from ${lastWhere(o.path.split(/[\\/]/), (x) => x !== "") ?? o.path}`;
  return o.kind === "source" ? sourceName(o.id) : "installed";
}

/** "1 plugin", "3 plugins". */
export function pluginCount(n: number): string {
  return pluginsCount(n);
}

/** The names of the plugins whose installed version came from source `id`, by name. */
export function installedFromSource(items: readonly MarketItem[], id: string): string[] {
  return items
    .filter((i) => i.origin?.kind === "installed" && i.origin.origin.kind === "source" && i.origin.origin.id === id)
    .map((i) => i.name)
    .sort((a, b) => a.localeCompare(b, undefined, { sensitivity: "base" }));
}
