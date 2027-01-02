// The person's last open, kept a few seconds across a reload of Papote's page (tab.ts). The engine
// may not have begun a load yet when the view that starts reads its first tab list: the bar would
// show the old page's address until the load ends. The view keeps `{tab, url, at}` in its store as
// the person opens an address; the view that starts and finds one at most OPEN_FRESH_MS old shows
// that address, and follows the tab's load only when its `loadingUrl` is that same address (then
// its redirects, tabStates.ts `mayFollow`). A load the page starts itself is never followed (no
// spoofing), and the bar never shows the record once the tab is at rest beyond that short time.
// The record is forgotten once its load ended, stopped or failed, its tab closed, another address
// was opened, or it is too old; only while the store still holds it, never a newer one another
// window of Papote wrote. An address with a user name or password is never kept. A tab
// that showed the engine's error page when the address was asked keeps that page until the load
// commits: that older error is not the record's failure, which is a new error page (another
// address, or another code); asked again over its own error page, an address ends at once.

import { call, viewState } from "@papote/plugin/view";
import { errorPageOf } from "./loadError.ts";
import type { History } from "./model.ts";
import type { Tab } from "./tabsModel.ts";

/** The store's key of the record. */
export const OPEN_KEY = "browser.open";
/** How old a record may be for a view that starts to show it, in ms. */
export const OPEN_FRESH_MS = 5000;
const MAX_URL = 2000;
const LOCAL = ["localhost", "127.0.0.1", "[::1]"];

export interface OpenRecord {
  tab: string;
  url: string;
  at: number;
}

/**
 * The address the backend opens for what the bar holds (plugin.rs `address_of`: `http://` before a
 * local host, `https://` before any other), as the engine writes it, without its fragment; `null`
 * for one that is no http(s) URL, or carries a user name or password.
 */
export function openedUrl(address: string): string | null {
  const text = address.trim();
  let full = text;
  if (!/^[a-z][a-z0-9+.-]*:\/\//i.test(text)) {
    const host = text.split(/[/?#]/)[0] ?? "";
    const colon = host.lastIndexOf(":");
    const name = colon < 0 ? host : host.slice(0, colon);
    full = `${LOCAL.includes(name) || host.startsWith("[::1]") ? "http" : "https"}://${text}`;
  }
  try {
    const u = new URL(full);
    if ((u.protocol !== "http:" && u.protocol !== "https:") || u.username !== "" || u.password !== "") return null;
    u.hash = "";
    return u.href.length <= MAX_URL ? u.href : null;
  } catch {
    return null;
  }
}

/** What the store holds, read leniently: `null` unless it is a record as one is written. */
export function readOpen(v: unknown): OpenRecord | null {
  if (typeof v !== "object" || v === null) return null;
  const { tab, url, at } = v as Record<string, unknown>;
  if (typeof tab !== "string" || !/^[\w-]{1,64}$/.test(tab) || typeof url !== "string" || openedUrl(url) !== url) return null;
  return typeof at === "number" && Number.isFinite(at) ? { tab, url, at } : null;
}

/** Whether record `r` is recent enough to show at `now` (a clock set back makes it too old). */
export const isFresh = (r: OpenRecord, now: number): boolean => now >= r.at && now - r.at <= OPEN_FRESH_MS;

/**
 * What a view that started does with the record `r` it read, at a tab list showing its tab as
 * `tab` (`first`: that tab's address in the first list read, `over` the engine's error page it
 * showed there, `errorPageOf`): `follow` the tab's load, which is the address asked for; `wait`
 * for it, the tab still at rest at the page it had, its error page the same; else `drop` it (the
 * tab is gone, an agent's, failed, loads another address, moved, or the record is too old).
 */
export function resumeOf(r: OpenRecord, tab: Tab | undefined, first: string, now: number, over: string | null = null): "follow" | "wait" | "drop" {
  if (tab === undefined || tab.agent !== null || !isFresh(r, now)) return "drop";
  if (tab.loading) return tab.loadingUrl !== null && openedUrl(tab.loadingUrl) === r.url ? "follow" : "drop";
  return tab.url === first && errorPageOf(tab) === over && openedUrl(tab.url) !== r.url ? "wait" : "drop";
}

/** Whether tab `tab`'s error page is the one it showed when record `r` was made (`over`), not the record's own failure. */
const olderError = (r: OpenRecord, tab: Tab, over: string | null): boolean =>
  over !== null && errorPageOf(tab) === over && openedUrl(tab.url) !== r.url;

/** The record in the view's store: written at the person's open, taken up by a view that starts, forgotten once done. */
export class OpenStore {
  /**
   * The record this view wrote or took up, whether its tab was listed loading since, and the
   * engine's error page the tab showed when it was asked (`undefined` until a view that starts reads its first list).
   */
  private mine: { r: OpenRecord; seen: boolean; over: string | null | undefined } | null = null;
  /** The record read at start whose load the bar waits for, with its tab's address and error page in the first list (`first` `null` before it). */
  private pending: { r: OpenRecord; first: string | null; over: string | null } | null = null;
  private queue: Promise<void> = Promise.resolve();

  /** Reads the record a view before kept; a failed read shows nothing (the bar shows the page, as with no record). */
  async start(now: number): Promise<void> {
    try {
      const r = readOpen(await viewState.get(OPEN_KEY));
      if (r === null || !isFresh(r, now)) return;
      this.pending = { r, first: null, over: null };
      this.mine = { r, seen: false, over: undefined };
    } catch (e) {
      console.warn("browser: the last open was not read", e);
    }
  }

  /**
   * The person opened `address` in tab `tab`, which showed the engine's error page `over`
   * (`errorPageOf`) then: its record replaces any older one (none is kept for an address with credentials).
   */
  opened(tab: string | null, address: string, now: number, over: string | null = null): void {
    this.pending = null;
    const url = tab === null ? null : openedUrl(address);
    const r = tab !== null && url !== null ? { tab, url, at: now } : null;
    this.mine = r === null ? null : { r, seen: false, over };
    this.write(r);
  }

  /** Tab `tab`'s load was stopped, or its open failed: its record goes. */
  stopped(tab: string | null): void {
    if (this.pending?.r.tab === tab) this.pending = null;
    if (this.mine?.r.tab === tab) this.forget();
  }

  /** The address the bar shows for tab `tab` while the load asked for has not begun; `null`: none. */
  waiting(tab: Tab | undefined): string | null {
    const p = this.pending;
    return p !== null && p.first !== null && tab?.id === p.r.tab ? p.r.url : null;
  }

  /**
   * A fresh tab list. The load the bar waits for is followed once its tab loads that address: the
   * tab is answered (`follow`, for tab.ts's `starts`), else the record is let go as `resumeOf` says;
   * `moved`: what the bar waits for changed. The record goes once its tab was seen loading and is
   * at rest again, failed (an error page other than the one it showed when asked), closed, or the
   * record is too old.
   */
  list(tabs: readonly Tab[], now: number): { follow: Tab | null; moved: boolean } {
    let follow: Tab | null = null;
    const p = this.pending;
    const before = p?.first ?? null;
    if (p !== null) {
      const tab = tabs.find((t) => t.id === p.r.tab);
      const first = p.first ?? tab?.url ?? "";
      const over = p.first === null ? errorPageOf(tab) : p.over;
      const next = resumeOf(p.r, tab, first, now, over);
      if (next === "follow") follow = tab ?? null;
      this.pending = next === "wait" ? { r: p.r, first, over } : null;
      if (this.mine?.r === p.r && this.mine.over === undefined) this.mine = { ...this.mine, over };
      if (next === "drop" && this.mine?.r === p.r) this.forget();
    }
    const m = this.mine;
    if (m !== null) {
      const tab = tabs.find((t) => t.id === m.r.tab);
      const seen = m.seen || tab?.loading === true;
      // A tab that loads still shows the error page it had: the engine swaps it only when the load commits.
      const failed = tab !== undefined && tab.loadError !== null && !tab.loading && !olderError(m.r, tab, m.over ?? null);
      if (tab === undefined || failed || !isFresh(m.r, now) || (seen && !tab.loading)) this.forget();
      else this.mine = { ...m, seen };
    }
    return { follow, moved: (this.pending?.first ?? null) !== before };
  }

  /** Lets this view's record go: removed from the store only while the store still holds it, never a newer one another window of Papote wrote since. */
  private forget(): void {
    const r = this.mine?.r;
    this.mine = null;
    if (r === undefined) return;
    this.write(async () => {
      const now = readOpen(await viewState.get(OPEN_KEY));
      if (now !== null && now.tab === r.tab && now.url === r.url && now.at === r.at) await viewState.set(OPEN_KEY, null);
    });
  }

  /** One write at a time (`r`, or what `r` does); a failed one is told in the console (a record a view cannot clear is too old in seconds). */
  private write(r: OpenRecord | null | (() => Promise<void>)): void {
    this.queue = this.queue.then(() => (typeof r === "function" ? r() : viewState.set(OPEN_KEY, r))).catch((e: unknown) => {
      console.warn("browser: the last open was not kept", e);
    });
  }
}

/** Where tab `id` went after an open that succeeded; a failed read (the engine swapping to its error page) is no notice: the poll catches up. */
export async function openedHistory(id: string): Promise<History | null> {
  try {
    return await call<History>("page.history", { tab: id });
  } catch {
    return null;
  }
}
