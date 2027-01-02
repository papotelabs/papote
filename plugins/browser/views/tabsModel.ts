// The Browser tab's tabs, without the view runtime (tested in test/tabsModel.test.ts): the list
// `page.tabs` answers, checked at the boundary, and what the strip, the address bar's site mark,
// the banner and the share dialog say about each tab.

import { hostOf } from "./model.ts";

/** What a share lets a conversation do (`BrowserAccessLevel`). */
export type Level = "read" | "control";
/** How long a share lasts (`BrowserShareDuration`). */
export type Duration = "turn" | "untilStopped";

/** A conversation's access to a person's tab (`BrowserTabShare`). */
export interface Share {
  conversation: string;
  level: Level;
  site: string;
  duration: Duration;
}

/** What a `ui-browser` names to draw a tab: `{ tab: 3 }` or `{ conversation: "c_…" }`. */
export type PageRef = { tab: number } | { conversation: string };

/** One tab, as the list gives it (`BrowserTab`), the part the view uses. */
export interface Tab {
  /** `t3`, or the conversation id for an agent's page. */
  id: string;
  page: PageRef;
  /** The conversation whose page it is; `null` for the person's own tabs. */
  agent: string | null;
  url: string;
  title: string;
  loading: boolean;
  closed: boolean;
  shares: Share[];
  /** The engine's code (`net::ERR_CONNECTION_REFUSED`) while the tab shows the engine's own error page; `null` otherwise. */
  loadError: string | null;
  /** While `loading`, where the main frame's navigation under way goes; `null` when nothing loads, the engine has not asked yet, or from an older core that never says. */
  loadingUrl: string | null;
}

/** `page.tabs`' answer: the tabs and the id of the active one. */
export interface Tabs {
  tabs: Tab[];
  active: string | null;
}

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;

function readShare(v: unknown): Share | null {
  if (!isRecord(v) || typeof v.conversation !== "string") return null;
  if (v.level !== "read" && v.level !== "control") return null;
  return { conversation: v.conversation, level: v.level, site: typeof v.site === "string" ? v.site : "", duration: v.duration === "turn" ? "turn" : "untilStopped" };
}

function readPage(v: unknown): PageRef | null {
  if (!isRecord(v)) return null;
  if (typeof v.tab === "number" && Number.isInteger(v.tab)) return { tab: v.tab };
  if (typeof v.conversation === "string") return { conversation: v.conversation };
  return null;
}

/** One tab of the list, or `null` when it is not shaped as a tab. */
export function readTab(v: unknown): Tab | null {
  if (!isRecord(v) || typeof v.id !== "string") return null;
  const page = readPage(v.page);
  if (page === null) return null;
  const shares = Array.isArray(v.shares) ? v.shares.map(readShare).filter((s): s is Share => s !== null) : [];
  return {
    id: v.id,
    page,
    agent: "conversation" in page ? page.conversation : null,
    url: typeof v.url === "string" ? v.url : "",
    title: typeof v.title === "string" ? v.title : "",
    loading: v.loading === true,
    closed: v.closed === true,
    shares,
    loadError: typeof v.loadError === "string" && v.loadError !== "" ? v.loadError : null,
    loadingUrl: typeof v.loadingUrl === "string" && v.loadingUrl !== "" ? v.loadingUrl : null,
  };
}

/** `page.tabs`' answer checked: the tabs that are shaped as tabs, and the active id when it is one of them; `null` when it is no list. */
export function readTabs(v: unknown): Tabs | null {
  if (!isRecord(v) || !Array.isArray(v.tabs)) return null;
  const tabs = v.tabs.map(readTab).filter((t): t is Tab => t !== null);
  const active = typeof v.active === "string" && tabs.some((t) => t.id === v.active && t.agent === null) ? v.active : null;
  return { tabs, active };
}

/** Whether two lists draw the same. */
export function sameTabs(a: Tabs | null, b: Tabs): boolean {
  return a !== null && JSON.stringify(a) === JSON.stringify(b);
}

/** The active tab, if any. */
export function activeOf(t: Tabs | null): Tab | undefined {
  return t?.tabs.find((x) => x.id === t.active);
}

/** Whether the tab shows the new-tab page: the person's own, with no address yet. */
export function isNewTab(tab: Tab | undefined): boolean {
  return tab === undefined || (tab.agent === null && (tab.url === "" || tab.url === "about:blank"));
}

/**
 * The person's active tab a clicked link may load in rather than open a new one: still the new-tab
 * page, not loading, shared with no agent, and `busy` (a call or an open runs in it) false.
 */
export function blankActive(list: Tabs | null, busy: (id: string) => boolean): Tab | undefined {
  const t = activeOf(list);
  return t !== undefined && isNewTab(t) && !t.loading && t.loadError === null && t.shares.length === 0 && !busy(t.id) ? t : undefined;
}

/** What `ui-browser`'s `page` prop gets for a tab: the tab, or the person's active one when none. */
export function pageProp(tab: Tab | undefined): "person" | PageRef {
  return tab === undefined ? "person" : tab.page;
}

/** A conversation's short id, its last characters: what tells two apart when their titles do not. */
export const shortId = (conversation: string): string => conversation.slice(-6);

/**
 * The listed conversations' titles, by id, trimmed: a title two or more share carries the short id
 * (`same`), and an empty one stays empty (the caller says Untitled).
 */
export function distinctTitles(listed: readonly Candidate[], same: (title: string, id: string) => string): Map<string, string> {
  const byId = new Map(listed.map((c) => [c.id, c.title.trim()]));
  const count = new Map<string, number>();
  for (const title of byId.values()) if (title !== "") count.set(title, (count.get(title) ?? 0) + 1);
  return new Map([...byId].map(([id, title]) => [id, (count.get(title) ?? 0) > 1 ? same(title, shortId(id)) : title]));
}

/** The conversations a tab list names: the agents' pages and the shares, each once. */
export function namedConversations(tabs: readonly Tab[]): string[] {
  return [...new Set(tabs.flatMap((t) => [...(t.agent === null ? [] : [t.agent]), ...t.shares.map((s) => s.conversation)]))];
}

/** An agent's name for the strip: the conversation's title when known, else a short id. */
export function agentName(conversation: string, names: ReadonlyMap<string, string>, fallback: (id: string) => string): string {
  const known = names.get(conversation)?.trim();
  return known !== undefined && known !== "" ? known : fallback(conversation.slice(-6));
}

/**
 * The tab's title in the strip: its title (page content), else its host, else "New tab" (or the
 * agent's page). A failed load is named by its host: the title is then the engine's error page's
 * ("Privacy error"), not the site's (QA f_01MB9RATX3DWFBJF6KTR6R0WK6).
 */
export function tabTitle(tab: Tab, labels: { newTab: string; agentPage: string }): string {
  const title = ownTitle(tab);
  if (title !== "") return title;
  if (tab.url === "" || tab.url === "about:blank") return tab.agent === null ? labels.newTab : labels.agentPage;
  return hostOf(tab.url);
}

/** The page's own title, trimmed; empty when there is none, or when the load failed (the title is the error page's). */
export function ownTitle(tab: Tab): string {
  return tab.loadError === null ? tab.title.trim() : "";
}

/** The share that controls the tab, when one does (at most one at a time). */
export function controllerOf(tab: Tab): Share | undefined {
  return tab.shares.find((s) => s.level === "control");
}

/** The names of the conversations the tab is shared with, the controller first. */
export function sharedWith(tab: Tab, name: (conversation: string) => string): string[] {
  const ordered = [...tab.shares].sort((a, b) => Number(b.level === "control") - Number(a.level === "control"));
  return ordered.map((s) => name(s.conversation));
}

/** How the address bar marks the tab's site: `certificate` for a page that failed its certificate (chromeModel.ts `siteKind`). */
export type Security = "local" | "secure" | "insecure" | "certificate" | "none";

const LOCAL = new Set(["localhost", "127.0.0.1", "[::1]"]);

/** The mark of an address by its scheme alone: a local host, https, plain http, or nothing to mark. The bar's mark also weighs the load (`siteKind`). */
export function securityOf(url: string): Exclude<Security, "certificate"> {
  let parsed: URL;
  try {
    parsed = new URL(url);
  } catch {
    return "none";
  }
  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return "none";
  if (LOCAL.has(parsed.hostname)) return "local";
  return parsed.protocol === "https:" ? "secure" : "insecure";
}

/** The addresses kept for the recent sites after a fresh tab list: each web address a person's tab is at goes last, and one that failed to load is dropped. */
export function remember(seen: readonly string[], tabs: readonly Tab[], max = 30): string[] {
  let out = [...seen];
  for (const t of tabs) {
    if (t.agent !== null || securityOf(t.url) === "none") continue;
    out = out.filter((u) => u !== t.url);
    if (t.loadError === null) out.push(t.url);
  }
  return out.slice(-max);
}

/**
 * The sites for the new-tab page: the hosts of the open tabs and of what was typed, newest first,
 * once each, at most `max`; never a host the person removed, nor a tab's address that did not load.
 */
export function recentSites(tabs: readonly Tab[], typed: readonly string[], removed: ReadonlySet<string> = new Set(), max = 8): { host: string; url: string }[] {
  const seen = new Set<string>(removed);
  const out: { host: string; url: string }[] = [];
  const urls = [...typed].reverse().concat(tabs.filter((t) => t.agent === null && t.loadError === null).map((t) => t.url).reverse());
  for (const url of urls) {
    if (securityOf(url) === "none") continue;
    const host = hostOf(url);
    if (seen.has(host)) continue;
    seen.add(host);
    out.push({ host, url });
    if (out.length === max) break;
  }
  return out;
}

/** What the share dialog collects. */
export interface ShareDraft {
  conversation: string;
  level: Level;
  duration: Duration;
}

/** `page.share`'s params for the draft; `null` while no conversation is chosen. */
export function shareParams(tab: Tab, draft: ShareDraft): Record<string, string> | null {
  if (draft.conversation === "") return null;
  return { tab: tab.id, conversation: draft.conversation, level: draft.level, duration: draft.duration };
}

/** A conversation the dialog may offer, from `page.conversations` (when the backend lists them) or from the tabs. */
export interface Candidate {
  id: string;
  title: string;
}

/**
 * The dialog's candidates, this workspace's conversations only: the listed ones (`page.conversations`
 * lists the plugin's own workspace), then the agent pages of the tab list (the host keeps only this
 * workspace's) that the list lacks. Never a conversation known only from a share label (one the list
 * left out, such as one that just ended): kept on the tab so the person sees who reads it, not
 * offered as a new reader. Tabs and shares are each workspace's own, so a label names no other's.
 */
export function candidates(listed: readonly Candidate[], tabs: readonly Tab[], names: ReadonlyMap<string, string>, fallback: (id: string) => string): Candidate[] {
  const out = new Map<string, Candidate>(listed.map((c) => [c.id, c]));
  for (const tab of tabs) {
    if (tab.agent !== null && !out.has(tab.agent)) out.set(tab.agent, { id: tab.agent, title: agentName(tab.agent, names, fallback) });
  }
  return [...out.values()];
}

/** Why `page.conversations` failed: the plugin's missing grant (the core says "not granted"), or something else. */
export function listFailure(message: string): "denied" | "other" {
  return /not granted|permission/i.test(message) ? "denied" : "other";
}

/** `page.conversations`' answer checked (`{ conversations: [{ id, title }] }`); rows of another shape are left out. */
export function readCandidates(v: unknown): Candidate[] {
  if (!isRecord(v) || !Array.isArray(v.conversations)) return [];
  return v.conversations.flatMap((c): Candidate[] => (isRecord(c) && typeof c.id === "string" ? [{ id: c.id, title: typeof c.title === "string" ? c.title : "" }] : []));
}
