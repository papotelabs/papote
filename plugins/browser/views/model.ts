// The Browser tab's state, without the view runtime (tested in test/model.test.ts): the address
// bar's text, where the page is in its history, and what the bar shows while a call runs.

/** `browser.history`'s answer (the core's `BrowserHistory`). */
export interface History {
  url: string;
  title: string;
  canGoBack: boolean;
  canGoForward: boolean;
}

export interface TabState {
  /** What the address bar holds: what the person types, else the page's address. */
  address: string;
  /** Whether the person changed the bar since the page last moved: a page move does not overwrite it. */
  editing: boolean;
  history: History | null;
  /** Whether the person's page is open (`ui-browser`'s `live`). */
  live: boolean;
  /** A call runs (open, back, forward, reload): Reload shows Stop meanwhile. */
  busy: boolean;
  /** The last failure, the core's words: a call's, the page's stream's or the agents' list's. */
  error: string | null;
  /** An address a `browser:` link asked for, in the bar, waiting for the person's Enter. */
  asked: string | null;
}

export const initial = (): TabState => ({ address: "", editing: false, history: null, live: false, busy: false, error: null, asked: null });

/** The bar's text changed by the person. */
export function typed(s: TabState, address: string): TabState {
  return { ...s, address, editing: true };
}

/** The page moved: the bar follows unless the person is typing in it. */
export function moved(s: TabState, history: History): TabState {
  return { ...s, history, address: s.editing ? s.address : history.url, error: null };
}

/** A call started; `submitted` when it was the bar's own (Enter): the bar stops being edited. */
export function started(s: TabState, submitted = false): TabState {
  return { ...s, busy: true, error: null, asked: null, editing: submitted ? false : s.editing };
}

/** The tab's own call ended, with its failure if any: Reload shows again. */
export function finished(s: TabState, error: string | null = null): TabState {
  return { ...s, busy: false, error };
}

/**
 * A failure that is not the running call's (the agents' list, the page's stream, a link naming no
 * page), or `null` to clear one: shown, while a call that runs still shows Stop.
 */
export function failed(s: TabState, error: string | null): TabState {
  return { ...s, error };
}

/**
 * A `browser:` link asked for `url`: it goes in the bar, held there as if typed, and opens only on
 * the person's Enter. The link's text may come from an agent or a cloned page, and the person's
 * page is signed in as them: they see the whole address before anything is asked of it.
 */
export function offered(s: TabState, url: string): TabState {
  return { ...s, address: url, editing: true, asked: url, error: null };
}

/** The tab's title for the page: its title, else its address, else none. */
export function pageTitle(h: History | null): string {
  if (!h) return "";
  return h.title.trim() !== "" ? h.title.trim() : h.url;
}

/** An agent's open page (`page.agents`, the core's `BrowserAgentPage`). */
export interface AgentPage {
  conversation: string;
  url: string;
  title: string;
}

/** The picker's value for the person's own page. */
export const MINE = "person";

/** The host of `url`, or the address itself when it is not a URL. */
export function hostOf(url: string): string {
  try {
    return new URL(url).host || url;
  } catch {
    return url;
  }
}

/**
 * The picker's options: the person's page first, then each agent's page, named by its host
 * (never its title alone: that is page content) and its conversation's short id.
 */
export function pickerOptions(agents: readonly AgentPage[], labels: { mine: string; agent: string; busy: string }): { value: string; label: string; detail?: string }[] {
  return [
    { value: MINE, label: labels.mine },
    ...agents.map((a) => ({
      value: a.conversation,
      label: `${labels.agent} ${a.conversation.slice(-6)} · ${a.url === "" ? labels.busy : hostOf(a.url)}`,
      ...(a.url === "" ? {} : { detail: a.url }),
    })),
  ];
}

/** What is watched once the list changed: the same agent's page while it is listed, else the person's. */
export function stillWatched(watching: string, agents: readonly AgentPage[]): string {
  return watching === MINE || agents.some((a) => a.conversation === watching) ? watching : MINE;
}

/** Whether two lists show the same in the picker. */
export function sameAgents(a: readonly AgentPage[], b: readonly AgentPage[]): boolean {
  return a.length === b.length && a.every((x, i) => x.conversation === b[i]?.conversation && x.url === b[i]?.url);
}

/** What a `browser:` link asks of the tab (the route's query, piece 14). */
export type LinkAsk = { kind: "open"; url: string } | { kind: "agent"; conversation: string };

/**
 * The tab's ask in the address's query: `?open=<url>` (the person's page goes there) or
 * `?agent=<conversation id>` (the watch view). Anything else, or an `open` that is not an
 * http(s) address, asks nothing: the route is data a link carried, checked again here.
 */
export function linkAsk(query: Record<string, string>): LinkAsk | null {
  const conversation = query.agent;
  if (conversation !== undefined && /^[A-Za-z0-9_-]+$/.test(conversation)) return { kind: "agent", conversation };
  const url = query.open?.trim();
  if (url !== undefined && /^https?:\/\/[^\s]+$/i.test(url)) return { kind: "open", url };
  return null;
}

/** The message of a failed call (a `CallError`, an `Error`, anything). */
export function messageOf(error: unknown): string {
  if (typeof error === "object" && error !== null && "message" in error && typeof error.message === "string") return error.message;
  return String(error);
}
