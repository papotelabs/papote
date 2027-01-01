// Each tab's own state (model.ts `TabState`), without the view runtime (tested in
// test/tabStates.test.ts). The window draws one tab; the others keep theirs here while another is
// shown, so a call's answer touches only the tab it was made for (an open that fails late, a
// refusal), and a tab shown again shows what it had: its load, its failure, what was typed in it.

import type { TabState } from "./model.ts";
import { initial } from "./model.ts";
import { isNewTab, type Tab } from "./tabsModel.ts";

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
  };
}

/**
 * The state tab `tab` is shown with: what it kept (`kept`) of its call in flight, its load, its
 * refusal and what the person typed, else its address. Its page's stream and history are read
 * again (`live` and `history` start over), and a notice of another time is not shown again.
 */
export function restored(kept: TabState | undefined, tab: Tab | undefined): TabState {
  const fresh: TabState = { ...initial(), address: tab !== undefined && tab.agent === null && !isNewTab(tab) ? tab.url : "" };
  if (kept === undefined) return fresh;
  const held = kept.editing || kept.opening !== null || kept.refused !== null;
  // A call's failure that came while the tab was hidden is shown; any other old notice is not.
  return { ...fresh, address: held ? kept.address : fresh.address, editing: kept.editing, asked: kept.asked, busy: kept.busy, refused: kept.refused, opening: kept.opening, opened: kept.opened, error: kept.unread };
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
