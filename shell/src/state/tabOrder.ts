// The person's order of the header tabs and the ones they hid (wiki: App shell and workspace, the
// top bar), per workspace, kept per machine in localStorage under `papote.tabs.<slug>` as
// `{ order, hidden }`, both of tab segments. A tab the stored order does not hold (a plugin added
// later) comes at the end, shown, or right after the tabs of the plugin its `after` names when the
// order holds them and that plugin is in its group (stable or experimental); a stored segment whose tab is gone is ignored, and kept, so a
// plugin that comes back finds its place. The work area's addresses keep pluginTabs' order
// (`tabAt`: `/w/<ws>` is its first tab): this order is the strip's and the "All tabs" list's only.
// The functions are pure over segments, so they are tested alone (test/tabOrder.test.ts).

import { createSignal } from "solid-js";
import { applyMove, type ReorderTarget } from "../ui/lib/listOrder";
import { readStoredJson, writeStored } from "./browserStorage";
import { lastWhere } from "./compare";

export interface TabPrefs {
  /** Segments in the person's order; may hold some no tab has now. */
  order: readonly string[];
  /** Segments hidden from the strip. */
  hidden: readonly string[];
}

export const NO_PREFS: TabPrefs = { order: [], hidden: [] };

export const tabPrefsKey = (slug: string): string => `papote.tabs.${slug}`;

const strings = (value: unknown): string[] =>
  Array.isArray(value) ? [...new Set((value as unknown[]).filter((s): s is string => typeof s === "string"))] : [];

/** Stored prefs: their text entries, once each; anything else, none. */
export function parseTabPrefs(value: unknown): TabPrefs {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return NO_PREFS;
  const { order, hidden } = value as Record<string, unknown>;
  return { order: strings(order), hidden: strings(hidden) };
}

/**
 * A tab as arrangeTabs reads it: its segment, and the plugin it follows (`tab.after`) and whether
 * that plugin is experimental, when pluginTabs gives them.
 */
export interface ArrangedTab {
  segment: string;
  plugin?: { id: string; experimental?: boolean };
  tab?: { after?: string };
}

/** Whether two tabs' plugins are in the same group of pluginTabs' order: stable, or experimental. */
const sameGroup = (a: ArrangedTab, b: ArrangedTab): boolean => (a.plugin?.experimental === true) === (b.plugin?.experimental === true);

/**
 * `tabs` in the person's order: those `order` holds in its order, then the others as they come.
 * A tab it does not hold whose `after` plugin has tabs it holds, in the same group (stable or
 * experimental, as pluginTabs reads `after`), goes right after them instead (after the ones placed
 * there before it, in pluginTabs' order).
 */
export function arrangeTabs<T extends ArrangedTab>(tabs: readonly T[], prefs: TabPrefs): T[] {
  const at = new Map(prefs.order.map((s, i) => [s, i]));
  const placed = tabs.filter((t) => at.has(t.segment)).sort((a, b) => (at.get(a.segment) ?? 0) - (at.get(b.segment) ?? 0));
  const rest: T[] = [];
  const behind = new Map<string, T>();
  for (const t of tabs) {
    if (at.has(t.segment)) continue;
    const after = t.tab?.after;
    const lastKept = after === undefined || after === t.plugin?.id
      ? -1
      : placed.reduce((last, u, i) => (u.plugin?.id === after && at.has(u.segment) && sameGroup(t, u) ? i : last), -1);
    if (after === undefined || lastKept < 0) {
      rest.push(t);
      continue;
    }
    const previous = behind.get(after);
    placed.splice(Math.max(lastKept, previous === undefined ? -1 : placed.indexOf(previous)) + 1, 0, t);
    behind.set(after, t);
  }
  return [...placed, ...rest];
}

/** The tabs the strip shows, in the person's order. */
export function visibleTabs<T extends { segment: string }>(tabs: readonly T[], prefs: TabPrefs): T[] {
  const hidden = new Set(prefs.hidden);
  return arrangeTabs(tabs, prefs).filter((t) => !hidden.has(t.segment));
}

/** The order once `all` (every tab now, in the person's order) is the new one; stored segments of gone tabs stay after it. */
function withOrder(prefs: TabPrefs, all: readonly string[]): TabPrefs {
  const now = new Set(all);
  return { ...prefs, order: [...all, ...prefs.order.filter((s) => !now.has(s))] };
}

/** `all` (every tab's segment, in the person's order) once `segment` moves to `to` among them (the "All tabs" list). */
export function movedTo(prefs: TabPrefs, all: readonly string[], segment: string, to: ReorderTarget): TabPrefs {
  return withOrder(prefs, applyMove([all], [segment], { ...to, group: 0 })[0] ?? [...all]);
}

/** Where in `rest` a dropped tab goes: before `before`, else after `last`, else at the end. */
function insertIndex(rest: readonly string[], before: string | null, last: string | undefined): number {
  if (before !== null) return rest.indexOf(before);
  return last === undefined ? rest.length : rest.indexOf(last) + 1;
}

/**
 * `segment` dropped in the strip before `before`, a shown tab (null: after the last shown one),
 * `all` every tab in the person's order. Hidden tabs keep their places among the others.
 */
export function movedBefore(prefs: TabPrefs, all: readonly string[], segment: string, before: string | null, visible: readonly string[]): TabPrefs {
  const rest = all.filter((s) => s !== segment);
  const index = insertIndex(rest, before, lastWhere(visible, (s) => s !== segment));
  if (index < 0) return prefs;
  return withOrder(prefs, [...rest.slice(0, index), segment, ...rest.slice(index)]);
}

/**
 * `segment` one place left (`-1`) or right (`1`) among the shown tabs `visible`: past its shown
 * neighbour. Null at the strip's edge, or when it is not shown.
 */
export function steppedTo(prefs: TabPrefs, all: readonly string[], segment: string, step: -1 | 1, visible: readonly string[]): TabPrefs | null {
  const i = visible.indexOf(segment);
  const neighbour = i < 0 ? undefined : visible[i + step];
  if (neighbour === undefined) return null;
  if (step < 0) return movedBefore(prefs, all, segment, neighbour, visible);
  return movedBefore(prefs, all, segment, visible[i + 2] ?? null, visible);
}

/** `segment` hidden (`hide`) or shown again. */
export function withHidden(prefs: TabPrefs, segment: string, hide: boolean): TabPrefs {
  const rest = prefs.hidden.filter((s) => s !== segment);
  return { ...prefs, hidden: hide ? [...rest, segment] : rest };
}

/** Reset order: pluginTabs' order again; the hidden tabs stay hidden. */
export function resetOrder(prefs: TabPrefs): TabPrefs {
  return { ...prefs, order: [] };
}

/** What storage held for each workspace, read the first time it is asked for. */
const stored = new Map<string, TabPrefs>();
/** What the person changed in this session, by workspace. */
const [changed, setChanged] = createSignal<ReadonlyMap<string, TabPrefs>>(new Map());

/** The prefs of `slug`. Reactive. */
export function tabPrefs(slug: string): TabPrefs {
  const mine = changed().get(slug);
  if (mine) return mine;
  let read = stored.get(slug);
  if (!read) {
    read = parseTabPrefs(readStoredJson(tabPrefsKey(slug)));
    stored.set(slug, read);
  }
  return read;
}

/** Keeps `prefs` for `slug`, in memory even when storage refuses them. */
export function saveTabPrefs(slug: string, prefs: TabPrefs): void {
  setChanged((m) => new Map(m).set(slug, prefs));
  const empty = prefs.order.length === 0 && prefs.hidden.length === 0;
  writeStored(tabPrefsKey(slug), empty ? null : JSON.stringify(prefs));
}
