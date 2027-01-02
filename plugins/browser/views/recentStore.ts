// The new-tab page's recent sites kept across reloads of Papote's page (tab.ts): the addresses the
// person's tabs went to, newest last, and the hosts the person removed, in the view's own store
// (`viewState`: Papote keeps it per plugin and workspace). Never an agent's page: only the person's
// tabs are remembered (tabsModel.ts `remember`). An address is kept without its user name, query or
// fragment, where a token would sit. A failed read is not "nothing kept": nothing is written over
// what may be kept, the new-tab page says the sites could not be read, and the next change reads
// again, as does a timer whose wait doubles after each failure.

import { viewState } from "@papote/plugin/view";
import { hostOf } from "./model.ts";
import { remember, securityOf, type Tab } from "./tabsModel.ts";

/** The store's key of the recent sites. */
export const RECENT_KEY = "browser.recent";
/** Addresses and removed hosts kept at most, and the longest address kept (a longer one is left out, not cut). */
export const MAX_SEEN = 30;
export const MAX_REMOVED = 50;
const MAX_URL = 1000;
/** The wait before a failed read is tried again, doubled after each failure, and the longest. */
export const RETRY_MS = 2000;
export const RETRY_MAX_MS = 60_000;
const MAX_HOST = 260;
/** The value's size at most, in characters of JSON, well under the store's 16 KiB: past it the oldest addresses go. */
const MAX_JSON = 12_000;

/** What is kept: the addresses, newest last, and the hosts removed. */
export interface Recent {
  seen: string[];
  removed: string[];
}

/** `url` as it is kept: an http(s) address without user name, query or fragment; `null` when none is kept. */
export function keptUrl(url: string): string | null {
  if (securityOf(url) === "none") return null;
  try {
    const u = new URL(url);
    u.username = "";
    u.password = "";
    u.search = "";
    u.hash = "";
    return u.href.length <= MAX_URL ? u.href : null;
  } catch {
    return null;
  }
}

const isHost = (v: unknown): v is string => typeof v === "string" && v !== "" && v.length <= MAX_HOST && !/\s/.test(v);
const strings = (v: unknown): unknown[] => (Array.isArray(v) ? (v as unknown[]) : []);

/** `r` bounded as it is written: each address kept (`keptUrl`) once, the newest {@link MAX_SEEN}, within {@link MAX_JSON}. */
export function recentValue(r: Recent): Recent {
  const seen: string[] = [];
  for (const url of [...r.seen].reverse()) {
    const kept = keptUrl(url);
    if (kept !== null && !seen.includes(kept)) seen.unshift(kept);
  }
  const value = { seen: seen.slice(-MAX_SEEN), removed: [...new Set(r.removed.filter(isHost))].slice(-MAX_REMOVED) };
  while (value.seen.length > 0 && JSON.stringify(value).length > MAX_JSON) value.seen.shift();
  return value;
}

/** What the store holds, read leniently: anything not shaped as kept is left out. */
export function readRecent(v: unknown): Recent {
  const r = typeof v === "object" && v !== null ? (v as { seen?: unknown; removed?: unknown }) : {};
  return recentValue({ seen: strings(r.seen).filter((u): u is string => typeof u === "string"), removed: strings(r.removed).filter(isHost) });
}

/** The host an address typed in the bar opens (the backend adds https:// to one without a scheme). */
export function typedHost(address: string): string {
  const text = address.trim();
  return hostOf(/^[a-z][a-z0-9+.-]*:\/\//i.test(text) ? text : `https://${text}`);
}

/** The recent sites and the removed hosts, read from the store once, written after each change. */
export class RecentStore {
  /** The addresses the person's tabs went to, newest last. */
  seen: string[] = [];
  /** The hosts the person removed. */
  readonly removed = new Set<string>();
  /** `loading` until the first read answers; `unreadable` after a read that failed: nothing is written then. */
  private state: "loading" | "ready" | "unreadable" = "loading";
  private reading: Promise<void> | null = null;
  /** Hosts listed again before the first read answered: the store's removal of them is stale. */
  private readonly unremoved = new Set<string>();
  /** Where each of the person's tabs was at the last list: a tab that moves to a removed host lists it again. */
  private urls = new Map<string, string>();
  private written = "";
  /** What a read after a failed one was last tried for: the same value is not read for again. */
  private tried = "";
  private queue: Promise<void> = Promise.resolve();
  private readonly changed: () => void;
  /** Failed reads in a row, and the timer of the next read they wait for. */
  private failures = 0;
  private retry: ReturnType<typeof setTimeout> | null = null;
  private stopped = false;

  /** `changed` is told once a read brought what was kept, and when a read failed (the page says so). */
  constructor(changed: () => void) {
    this.changed = changed;
  }

  /** Whether the last read failed: the sites listed are the view's own, and a list of none is not "none kept". */
  get unread(): boolean {
    return this.state === "unreadable";
  }

  /**
   * Reads what is kept, merged with what this view saw meanwhile; a failure keeps the view's own,
   * unwritten, and reads again after a wait that doubles ({@link RETRY_MS} to {@link RETRY_MAX_MS}).
   */
  load(): Promise<void> {
    if (this.retry !== null) clearTimeout(this.retry);
    this.retry = null;
    this.reading ??= (async () => {
      try {
        const kept = readRecent(await viewState.get(RECENT_KEY));
        this.state = "ready";
        this.failures = 0;
        this.seen = [...kept.seen.filter((u) => !this.seen.includes(u)), ...this.seen].slice(-MAX_SEEN);
        for (const host of kept.removed) if (!this.unremoved.has(host)) this.removed.add(host);
        this.changed();
        this.save();
      } catch (e) {
        this.state = "unreadable";
        this.failures += 1;
        // What the view holds now is not read for again at the next change: only a change is (`save`).
        this.tried = JSON.stringify(recentValue({ seen: this.seen, removed: [...this.removed] }));
        if (!this.stopped) this.retry = setTimeout(() => { void this.load(); }, Math.min(RETRY_MAX_MS, RETRY_MS * 2 ** (this.failures - 1)));
        console.warn("browser: the recent sites were not read", e);
        this.changed();
      } finally {
        this.reading = null;
      }
    })();
    return this.reading;
  }

  /** The view goes: no read waits any more. */
  stop(): void {
    this.stopped = true;
    if (this.retry !== null) clearTimeout(this.retry);
    this.retry = null;
  }

  /** A fresh tab list: where the person's tabs are is remembered, and a tab that went to a removed host from another lists it again. */
  tabs(list: readonly Tab[]): void {
    const urls = new Map<string, string>();
    for (const t of list) {
      if (t.agent !== null) continue;
      urls.set(t.id, t.url);
      const before = this.urls.get(t.id);
      const host = hostOf(t.url);
      if (before !== undefined && hostOf(before) !== host && t.loadError === null) this.relist(host);
    }
    this.urls = urls;
    this.seen = remember(this.seen, list, MAX_SEEN);
    this.save();
  }

  /** The person removed `host` from the recent sites. */
  remove(host: string): void {
    this.removed.add(host);
    this.unremoved.delete(host);
    this.save();
  }

  /** The person opened `address`, typed in the bar or a link clicked in Papote: its host, removed before, is listed again. */
  opened(address: string): void {
    this.relist(typedHost(address));
    this.save();
  }

  private relist(host: string): void {
    if (this.state !== "ready") this.unremoved.add(host);
    this.removed.delete(host);
  }

  /** Writes what changed, one write at a time; a failed write is tried again at the next change, and so is a failed read. */
  private save(): void {
    const value = recentValue({ seen: this.seen, removed: [...this.removed] });
    const json = JSON.stringify(value);
    if (json === this.written) return;
    if (this.state !== "ready") {
      if (this.state === "unreadable" && json !== this.tried) {
        this.tried = json;
        void this.load();
      }
      return;
    }
    this.written = json;
    this.queue = this.queue.then(() => viewState.set(RECENT_KEY, value)).catch((e: unknown) => {
      this.written = "";
      console.warn("browser: the recent sites were not kept", e);
    });
  }
}
