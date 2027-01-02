// What the Browser tab (tab.ts) keeps of itself in the view's store (`keptState`, per plugin and
// workspace), so the person finds it as they left it after a tab switch (the view's worker stops),
// a reload or a restart. Tested in test/keptTabs.test.ts.
//
// - **The bar of each page tab** (`browser.bar`): the text typed and not opened yet. Cleared once
//   opened, or once the bar follows the page again. Never an address a `browser:` link offered
//   (`?open=`): the link may come from a secret conversation, and this store is on disk, so an
//   offer lives in memory only, and removes what the tab kept before. Never typed text that would
//   open as an address with a user part, a query or a fragment (typedAddress.ts `holdsCredential`).
// - **The person's page tabs** (`browser.session`): their addresses, in order, and the one in
//   front. The engine keeps its tabs only while Papote runs: a view that finds it with none after
//   a restart puts them back, the one in front opened, the others as new tabs that open their
//   address when the person selects them (`browser.pending`, by the engine's tab id). An address
//   is kept as the recent sites keep it (recentStore.ts `keptUrl`): no user name, query or
//   fragment, where a token would sit. Never a share, never an agent's page, never the history.
//   Bounded well under the store's 16 KiB (a write over it is refused, leaving an older session),
//   and never written over while a restore runs, nor after one that made no tab. A tab whose page
//   the engine closed while Papote runs is pageClosed.ts's (a tab with an address, never pending).
//
// Kept elsewhere in the same store: the recent sites (recentStore.ts), the person's last open for a
// few seconds across a reload (openRecord.ts `browser.open`), the URL check panel's form, fold and
// last result (panel/). The agent's page shown is in the address (`?agent=`, arrive.ts).

import { keptState } from "@papote/plugin/view";
import { hostOf, initial, typed, type TabState } from "./model.ts";
import type { ListOrder } from "./listOrder.ts";
import { keptUrl } from "./recentStore.ts";
import { addressRefusal, holdsCredential } from "./typedAddress.ts";
import { isNewTab, readTab, type Tab, type Tabs } from "./tabsModel.ts";

/** The longest bar text kept; a longer one is not kept. */
export const MAX_BAR_TEXT = 4000;
/** Page tabs kept at most. */
export const MAX_TABS = 30;
/** The session's JSON at most, in characters, well under the store's 16 KiB: past it the addresses furthest from the front go. */
export const MAX_SESSION_JSON = 12_000;

/** A tab's bar as kept: the text typed. */
export interface BarKept {
  text: string;
}

/** The person's page tabs as kept: their addresses in order, and the index of the one in front. */
export interface Session {
  urls: string[];
  front: number;
}

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;

/** A kept bar, or undefined when it is not one (an offer, or text that may hold a credential, is never read back). */
export function readBar(v: unknown): BarKept | undefined {
  if (!isRecord(v) || typeof v.text !== "string" || v.text.trim() === "" || v.text.length > MAX_BAR_TEXT) return undefined;
  if (v.offer !== undefined || holdsCredential(v.text)) return undefined;
  return { text: v.text };
}

/** A kept address: one `keptUrl` leaves as it is. */
export function readUrl(v: unknown): string | undefined {
  return typeof v === "string" && keptUrl(v) === v ? v : undefined;
}

/** `s` within {@link MAX_SESSION_JSON}: the addresses furthest from the front dropped first (the later one of two as far). */
export function boundSession(s: Session): Session {
  const urls = [...s.urls];
  let front = s.front;
  while (urls.length > 1 && JSON.stringify({ urls, front }).length > MAX_SESSION_JSON) {
    const drop = urls.length - 1 - front >= front ? urls.length - 1 : 0;
    urls.splice(drop, 1);
    if (drop < front) front -= 1;
  }
  return { urls, front };
}

/** A kept session, its addresses checked; undefined when none is left. */
export function readSession(v: unknown): Session | undefined {
  if (!isRecord(v) || !Array.isArray(v.urls)) return undefined;
  const urls = (v.urls as unknown[]).map(readUrl).filter((u): u is string => u !== undefined).slice(0, MAX_TABS);
  if (urls.length === 0) return undefined;
  const front = typeof v.front === "number" && Number.isInteger(v.front) && v.front >= 0 && v.front < urls.length ? v.front : 0;
  return { urls, front };
}

const kept = keptState();
/** Each page tab's bar, by the engine's tab id. */
export const bars = kept.map("browser.bar", readBar, { max: MAX_TABS, typed: true });
/** The person's page tabs, for a restart. */
export const session = kept.field<Session | null>("browser.session", null, (v) => readSession(v) ?? undefined);
/** The tabs put back blank after a restart, and the address each opens when selected. */
export const pending = kept.map("browser.pending", readUrl, { max: MAX_TABS });
/** A restore of the kept session: running (the session is held), or over with no tab made ("none" is not written); `null`: none, or one that made tabs. */
let restoring: "running" | "failed" | null = null;

/** The state tab `id` is shown with when it kept nothing this session: its kept bar, else none. */
export function keptBarState(id: string | null): TabState | undefined {
  const bar = id === null ? undefined : bars.get(id);
  return bar === undefined ? undefined : typed(initial(), bar.text);
}

/**
 * `s`, what was done while no tab was shown, when it holds anything for the first tab shown to take
 * over (typed text, a call, a link's ask, a refusal, an open); else undefined, so that tab's own bar
 * kept from before is shown.
 */
export function holding(s: TabState | undefined): TabState | undefined {
  return s !== undefined && (s.editing || s.busy || s.asked !== null || s.refused !== null || s.opening !== null || s.opened !== null || s.taken !== null) ? s : undefined;
}

/** What the bar holds that may be kept: typed text, never an offer nor an address that may carry a credential; else nothing. */
export function barOfState(s: TabState): BarKept | null {
  if (s.asked !== null || !s.editing || s.opening !== null) return null;
  if (s.address.trim() === "" || s.address.length > MAX_BAR_TEXT || holdsCredential(s.address)) return null;
  return { text: s.address };
}

/** Keeps tab `id`'s bar as `s` has it (removed once it holds nothing that may be kept). */
export function keepBar(id: string | null, s: TabState): void {
  if (id === null) return;
  const next = barOfState(s);
  const now = bars.get(id);
  if (next === null) {
    if (now !== undefined) bars.delete(id);
    return;
  }
  if (now?.text !== next.text) bars.set(id, next);
}

/** The person's page tabs of `tabs`, as kept: a blank tab is left out, a pending one keeps its address. */
export function sessionOf(tabs: Tabs): Session | null {
  const urls: string[] = [];
  let front = 0;
  for (const t of tabs.tabs) {
    if (t.agent !== null) continue;
    const url = pending.get(t.id) ?? (isNewTab(t) ? null : keptUrl(t.url));
    if (url === null || urls.length === MAX_TABS) continue;
    if (t.id === tabs.active) front = urls.length;
    urls.push(url);
  }
  return urls.length === 0 ? null : boundSession({ urls, front });
}

/**
 * After a fresh list: each tab's kept bar and pending address go with the tab, and the session
 * follows the list; not while a restore runs, and "none" not after a restore that made no tab (the
 * kept tabs would be gone for good): a list with the person's pages writes them again.
 */
export function followTabs(tabs: Tabs): void {
  const byId = new Map(tabs.tabs.map((t) => [t.id, t]));
  bars.prune((id) => byId.has(id));
  pending.prune((id) => { const t = byId.get(id); return t !== undefined && t.agent === null && isNewTab(t); });
  const next = sessionOf(tabs);
  if (restoring === "running" || (restoring === "failed" && next === null)) return;
  if (JSON.stringify(next) !== JSON.stringify(session.get())) session.set(next);
}

/** Whether the person has no page tab: the engine started anew (a restart), or they closed them all. */
export const noOwnTab = (tabs: Tabs): boolean => !tabs.tabs.some((t) => t.agent === null);

/**
 * Puts the kept page tabs back in an engine that has none: the one in front opened on its address
 * (checked as a typed one, then by the backend), the others new tabs that open theirs when
 * selected. Answers whether a tab was made; a failed call is skipped, never retried. The kept
 * session is held from its call (synchronous) until it ends.
 */
export async function restoreSession(raw: (handler: string, args: Record<string, unknown>) => Promise<unknown>, order: Pick<ListOrder, "begin" | "end">): Promise<boolean> {
  const kept = session.get();
  if (kept === null) return false;
  restoring = "running";
  // Each call is an action on the list (listOrder.ts): a read it overlaps is dropped, and read again after.
  const call = async (handler: string, args: Record<string, unknown>): Promise<unknown> => {
    const n = order.begin();
    try {
      const answer = await raw(handler, args);
      order.end(n, true);
      return answer;
    } catch (e) {
      order.end(n, false);
      throw e;
    }
  };
  for (const id of pending.ids()) pending.delete(id); // the ids of an engine that is gone
  let frontId: string | null = null;
  let made = false;
  for (const [i, url] of kept.urls.entries()) {
    const opens = i === kept.front && addressRefusal(url) === null;
    try {
      const tab = readTab(await call("page.tab_new", opens ? { url } : {}));
      made = true;
      if (tab === null) continue;
      if (i === kept.front) frontId = tab.id;
      if (!opens && addressRefusal(url) === null) pending.set(tab.id, url);
    } catch (e) {
      console.warn("browser: a kept tab was not put back", e);
    }
  }
  if (frontId !== null && kept.urls.length > 1) await call("page.tab_activate", { tab: frontId }).catch(() => undefined);
  restoring = made ? null : "failed";
  return made;
}

/** What the first tab of a view that found the engine with none of the person's needs (tab.ts). */
export interface FirstTabDeps {
  call(handler: string, args: Record<string, unknown>): Promise<unknown>;
  order: Pick<ListOrder, "begin" | "end">;
  /** Reads the list until a read applies (listOrder.ts `freshRead`). */
  freshList(): Promise<unknown>;
  /** Makes one new tab (tab.ts `act`). */
  newTab(): Promise<void>;
}

/** At the view's first list: puts the kept page tabs back, then reads the list; with none kept, or none made, one new tab. */
export async function restoreOrNew(d: FirstTabDeps): Promise<void> {
  if (await restoreSession(d.call, d.order)) await d.freshList();
  else await d.newTab();
}

/** The strip's tabs: a pending one is titled by the host it will open, not "New tab". */
export function titled(tabs: readonly Tab[]): Tab[] {
  return tabs.map((t) => {
    const url = t.agent === null && isNewTab(t) ? pending.get(t.id) : undefined;
    return url === undefined ? t : { ...t, title: hostOf(url) };
  });
}

/** The address tab `t` opens now it is shown: a pending one's, taken once. */
export function takePending(t: Tab | undefined): string | null {
  if (t === undefined || t.agent !== null || !isNewTab(t)) return null;
  const url = pending.get(t.id);
  if (url === undefined) return null;
  pending.delete(t.id);
  return url;
}
