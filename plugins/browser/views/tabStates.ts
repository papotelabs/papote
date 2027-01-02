// Each tab's own state (model.ts `TabState`), without the view runtime (tested in
// test/tabStates.test.ts). The window draws one tab; the others keep theirs here while another is
// shown, so a call's answer touches only the tab it was made for (an open that fails late, a
// refusal), and a tab shown again shows what it had: its load, its failure, what was typed in it.

import type { TabState } from "./model.ts";
import { barOf, initial } from "./model.ts";
import { isNewTab, ownTitle, type Tab } from "./tabsModel.ts";

/** The states of the tabs not shown, and the count of each tab's calls (an answer applies only while it is its tab's latest). */
export function tabStates(): {
  keep(id: string, s: TabState): void;
  take(id: string): TabState | undefined;
  peek(id: string): TabState | undefined;
  /** Keeps only the tabs of `ids` (the others closed); `""`, the calls made while no tab was shown, stays. */
  only(ids: ReadonlySet<string>): void;
  /** A new call of tab `id`: its number. */
  nextRun(id: string): number;
  /** The number of tab `id`'s latest call. */
  lastRun(id: string): number;
  /** Tab `id` takes over the calls made while no tab was shown (`""`): their answers are its own. */
  adopt(id: string): void;
  /**
   * A fresh list `tabs`: each state kept follows its tab as the shown one does (`listedAtRest`,
   * `loadEnded`, `followLoad`, `may` its `mayFollow`), so the strip names where a hidden tab's load
   * went or ended, not the address it had when left.
   */
  follow(tabs: readonly Tab[], may: (tab: Tab) => boolean): void;
} {
  const kept = new Map<string, TabState>();
  const runs = new Map<string, number>();
  return {
    keep: (id, s) => { kept.set(id, s); },
    take: (id) => {
      const s = kept.get(id);
      kept.delete(id);
      return s;
    },
    peek: (id) => kept.get(id),
    only: (ids) => {
      for (const id of [...kept.keys()]) if (!ids.has(id)) kept.delete(id);
      for (const id of [...runs.keys()]) if (id !== "" && !ids.has(id)) runs.delete(id);
    },
    nextRun: (id) => {
      const n = (runs.get(id) ?? 0) + 1;
      runs.set(id, n);
      return n;
    },
    lastRun: (id) => runs.get(id) ?? 0,
    adopt: (id) => {
      const n = runs.get("");
      if (n === undefined) return;
      runs.delete("");
      // A call of the tab's own made since is newer: it stays the latest.
      if ((runs.get(id) ?? 0) < n) runs.set(id, n);
    },
    follow: (tabs, may) => {
      for (const [id, s] of kept) {
        const tab = tabs.find((t) => t.id === id);
        if (tab !== undefined) kept.set(id, followLoad(loadEnded(listedAtRest(s, tab), tab), tab, may(tab)));
      }
    },
  };
}

/**
 * The state tab `tab` is shown with: what it kept (`kept`) of its call in flight, its load, its
 * refusal and what the person typed, else its address. Its page's stream and history are read
 * again (`live` and `history` start over), and a notice of another time is not shown again.
 */
export function restored(kept: TabState | undefined, tab: Tab | undefined, may = false): TabState {
  const fresh: TabState = { ...initial(), address: tab !== undefined && tab.agent === null && !isNewTab(tab) ? tab.url : "" };
  if (kept === undefined) return followLoad(fresh, tab, may);
  const held = kept.editing || kept.opening !== null || kept.refused !== null;
  // A call's failure that came while the tab was hidden is shown; any other old notice is not.
  const back = { ...fresh, address: held ? kept.address : fresh.address, editing: kept.editing, asked: kept.asked, busy: kept.busy, refused: kept.refused, opening: kept.opening, opened: kept.opened, error: kept.unread, taken: kept.taken };
  return followLoad(back, tab, may);
}

/**
 * The person's tabs whose load was under way when the view started (`prev` null: the first list it
 * applies), each with the page it had on screen. A tab leaves for good once a list shows it at rest
 * or at another page (its load committed): a load it begins after is the page's, or an agent's.
 */
export function startLoads(prev: ReadonlyMap<string, string> | null, tabs: readonly Tab[]): Map<string, string> {
  const next = new Map<string, string>();
  for (const t of tabs) if (t.agent === null && t.loading && (prev === null || prev.get(t.id) === t.url)) next.set(t.id, t.url);
  return next;
}

/**
 * Whether the bar may show where tab `tab`'s load goes (`followLoad`): only for the load under way
 * when the view started (`startLoads`), or on a tab that loaded nothing yet, with no page on screen
 * to lend its content to another address. A load a page starts keeps the page's address until it
 * commits, as in any browser: else a page could send itself to a slow bank.example and stay on
 * screen under that address.
 */
export const mayFollow = (starts: ReadonlyMap<string, string> | null, tab: Tab | undefined): boolean =>
  tab !== undefined && tab.agent === null && (isNewTab(tab) || (starts !== null && starts.get(tab.id) === tab.url));

/** Whether the bar shows the tab's own load under way (`followLoad`), not an address the view opens. */
export const followsLoad = (s: TabState): boolean => s.opening !== null && s.opening === s.taken;

/** `url` as the engine writes it (`https://docs.rs` is `https://docs.rs/`); the text itself when it is no URL. */
const hrefOf = (url: string): string => {
  try {
    return new URL(url).href;
  } catch {
    return url;
  }
};

/**
 * Whether the bar shows an address that the page on screen is not, and not what the person types:
 * one being loaded (the tab's load under way, or one opened from the bar), or a link's address
 * waiting for their Enter (model.ts `offered`: a URL check's thumbnail, a `?open=`). That page's
 * site mark would vouch for an address that did not load, so the bar shows none. A plain Reload
 * opens nothing; a link to the page's own address keeps its mark.
 */
export const unloaded = (s: TabState, tab: Tab | undefined): boolean => {
  if (tab === undefined) return false;
  if (s.opening !== null && !s.editing) return s.opening !== tab.url;
  return s.asked !== null && s.editing && s.address === s.asked && hrefOf(s.asked) !== hrefOf(tab.url);
};

/**
 * The tab loads what the view did not ask for, and `may` (`mayFollow`) allows it: the bar shows
 * where it goes (`loadingUrl`, its redirects too) with the loading state, as for an address opened
 * in the bar. Never over what the person types, a link's address in the bar, a refusal, a call of
 * the view's or an address it opens, nor a load Stop let go. Once the tab is at rest, `loadEnded`
 * gives the bar back to the page; a load that left no page (still about:blank) gives back the
 * new-tab page; a load no longer allowed (it committed) gives it back to the page on screen.
 */
export function followLoad(s: TabState, tab: Tab | undefined, may: boolean): TabState {
  if (tab === undefined || tab.agent !== null) return s;
  const back = { ...s, taken: null, opening: null, address: s.editing ? s.address : barOf(tab.url) };
  if (!tab.loading) {
    if (s.taken === null) return s;
    return followsLoad(s) && tab.loadError === null ? back : { ...s, taken: null };
  }
  if (!may) return followsLoad(s) ? back : s;
  const url = tab.loadingUrl;
  if (url === null || url === s.taken || s.busy || s.editing || s.refused !== null || (s.opening !== null && !followsLoad(s))) return s;
  return { ...s, opening: url, opened: null, address: url, taken: url };
}

/**
 * The address tab `tab` (state `s`) loads that its strip title names, the bar being allowed to
 * show it: the person's open or a load the bar follows (`s.opening`), the open of a view before a
 * reload not begun yet (`waiting`, openRecord.ts), else the tab's load when `may` (`mayFollow`),
 * never one a page started. Only for a tab with no title of its own (a new tab, an error page),
 * which would else be titled "New tab" or the old address's host; `null` otherwise.
 */
export function loadingAddress(tab: Tab, s: TabState, may: boolean, waiting: string | null): string | null {
  if (tab.agent !== null || ownTitle(tab) !== "") return null;
  const url = s.opening ?? waiting ?? (tab.loading && may ? tab.loadingUrl : null);
  return url !== null && barOf(url) !== "" ? url : null;
}

/** Lists read after the open answered that show the tab at rest where it began, for its load to count as ended there. */
const AT_REST = 2;

/**
 * The load the person asked for ended: no call runs and the tab no longer loads. The bar follows
 * the page again, unless the load failed (the tab shows the engine's error page), where the address
 * asked for names that page and stays. A tab still at about:blank has not loaded it yet: the core's
 * list says so before the load starts, and answers a tab's last state while another call holds it:
 * so does a tab still at the page the open began at, until it was seen loading, moved on, or was
 * listed at rest there twice after the open answered (`listedAtRest`).
 */
export function loadEnded(s: TabState, tab: Tab | undefined): TabState {
  if (s.opening === null || s.busy || tab === undefined || tab.loadError !== null || isNewTab(tab)) return s;
  if (tab.loading) return s.opened !== null && !s.opened.loading ? { ...s, opened: { ...s.opened, loading: true } } : s;
  // Still the page the open began at, never seen loading: the list may be the core's last saved state.
  if (s.opened !== null && !s.opened.loading && s.opened.quiet < AT_REST && tab.url === s.opened.from) return s;
  return { ...s, opening: null, address: s.editing ? s.address : tab.url };
}

/**
 * One tab list read after the person's open answered, showing the tab not loading, at the page the
 * open began at: an address that redirects to the page shown (http://example.com on
 * https://example.com/) lands there, and the bar shows the real address again once this was seen
 * twice (QA f_01MB9R4CX1P4H8NFDD179PS5GJ). Any other list changes nothing.
 */
export function listedAtRest(s: TabState, tab: Tab | undefined): TabState {
  const o = s.opened;
  if (s.busy || s.opening === null || o === null || o.loading || tab === undefined) return s;
  if (tab.loading || tab.loadError !== null || tab.url !== o.from) return s;
  return { ...s, opened: { ...o, quiet: o.quiet + 1 } };
}
