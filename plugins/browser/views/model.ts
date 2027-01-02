// The Browser tab's state, without the view runtime (tested in test/model.test.ts): the address
// bar's text, where the page is in its history, and what the bar shows while a call runs.

/** `page.history`'s answer (the core's `BrowserHistory`). */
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
  /** An address a `browser:` link asked for, not clicked by the person, in the bar, waiting for their Enter. */
  asked: string | null;
  /**
   * An address `page.open` refused with an engine's code before the page moved (loadError.ts):
   * drawn as a page that did not load. `over`: the engine's error page the tab showed when the
   * open began (`errorPageOf`), so that older page never hides this newer refusal.
   */
  refused: { url: string; code: string; over: string | null } | null;
  /**
   * The address the person opened, held in the bar while the tab loads it (the page's own address
   * is still the old one, or about:blank): the open answers before the page has loaded, and the
   * end of the load, or its failure, comes through the tab list (tabStates.ts `loadEnded`).
   */
  opening: string | null;
  /**
   * Where an open began (the tab's address then, `from`) and whether the tab was seen loading since: a
   * tab list that still shows that page, not loading, may be the core's last saved state, not the
   * load's end (tabStates.ts `loadEnded`). `quiet` counts the lists read after the open answered that
   * showed it so: a load that redirects to the page already shown ends there (tabStates.ts
   * `listedAtRest`). `null`: no open, or its start unknown.
   */
  opened: { from: string; loading: boolean; quiet: number } | null;
  /** A call's failure that happened while the tab was hidden, not yet shown: it comes back with the tab (tabStates.ts `restored`). */
  unread: string | null;
  /**
   * The tab's own load under way (its `loadingUrl`) the bar took up as `opening`, though the view
   * did not start it, or let go by Stop: it is not taken up again (tabStates.ts `followLoad`).
   * `null` once the tab is listed at rest, and for the view's own open.
   */
  taken: string | null;
}

export const initial = (): TabState => ({ address: "", editing: false, history: null, live: false, busy: false, error: null, asked: null, refused: null, opening: null, opened: null, unread: null, taken: null });

/** Whether the bar still holds the address a link asked for, unconfirmed: its warning stays while it does. */
const stillAsked = (s: TabState): string | null => (s.asked !== null && s.editing && s.address === s.asked ? s.asked : null);

/** The bar's text changed by the person: a link's warning goes once the text is no longer the link's. */
export function typed(s: TabState, address: string): TabState {
  return { ...s, address, editing: true, asked: stillAsked({ ...s, address, editing: true }) };
}

/** What the bar shows for a page at `url`: never about:blank, which is the new-tab page (an empty bar with its placeholder). */
export function barOf(url: string): string {
  return url.trim().toLowerCase() === "about:blank" ? "" : url;
}

/** The page moved: the bar follows unless the person is typing in it, or an address they opened still loads. */
export function moved(s: TabState, history: History): TabState {
  return { ...s, history, address: s.editing ? s.address : (s.opening ?? barOf(history.url)), error: null, refused: null, unread: null };
}

/**
 * A call started; `opening` the address it opens, when it was the bar's own (Enter): the bar stops
 * being edited and holds that address while it loads. Any other call (Back, Reload…) drops it. A
 * link's warning goes with the person's Enter; another call keeps it while the bar holds the link.
 */
export function started(s: TabState, opening: string | null = null, from: string | null = null): TabState {
  return { ...s, busy: true, error: null, unread: null, refused: null, asked: opening !== null ? null : stillAsked(s), editing: opening !== null ? false : s.editing, opening, opened: opening !== null && from !== null ? { from, loading: false, quiet: 0 } : null, address: opening ?? s.address, taken: null };
}

/** The tab's own call ended, with its failure if any: Reload shows again. */
export function finished(s: TabState, error: string | null = null): TabState {
  return { ...s, busy: false, error };
}

/**
 * Stop pressed while a call runs or the tab loads: the loading state ends now, and the bar shows the
 * page on screen, as Reload does (QA f_01MB9QXARKWNVRD91C5SH7AVZ9). Two exceptions: what the person
 * is typing stays, and when no page was loaded in the tab yet (about:blank), the address stopped
 * stays, held as if typed, to edit or open again rather than an empty bar. `loading`: the tab's
 * load under way (`loadingUrl`), which a list read before the engine stopped still shows: not taken up again.
 */
export function stopped(s: TabState, pageUrl: string, loading: string | null = null): TabState {
  const page = barOf(s.history?.url ?? pageUrl);
  const keep = s.editing || (page === "" && s.opening !== null);
  const address = s.editing ? s.address : keep ? (s.opening ?? "") : page;
  return { ...s, busy: false, opening: null, editing: keep, address, taken: loading ?? s.taken };
}

/** An address refused in the view, with no call: the note says why, the bar keeps the typed text. */
export function refusedTyped(s: TabState, message: string): TabState {
  return { ...s, error: message, asked: null, editing: true };
}

/**
 * A failure that is not the running call's (the agents' list, the page's stream, a link naming no
 * page), or `null` to clear one: shown, while a call that runs still shows Stop.
 */
export function failed(s: TabState, error: string | null): TabState {
  return { ...s, error };
}

/**
 * A `browser:` link asked for `url` with no click of the person's behind it (`clickedOpen` false),
 * or a clicked one that found no tab to load in: it goes in the bar, held there as if typed, and
 * opens only on the person's Enter. The link's text may come from an agent or a cloned page, and
 * the person's page is signed in as them: they see the whole address before anything is asked of it.
 */
export function offered(s: TabState, url: string): TabState {
  return { ...s, address: url, editing: true, asked: url, error: null };
}

/** The tab's title for the page: its title, else its address, else none. */
export function pageTitle(h: History | null): string {
  if (!h) return "";
  return h.title.trim() !== "" ? h.title.trim() : h.url;
}

/** The host of `url`, or the address itself when it is not a URL. */
export function hostOf(url: string): string {
  try {
    return new URL(url).host || url;
  } catch {
    return url;
  }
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

/**
 * Whether the person's own click in Papote led to this `?open=`: the shell then gives the same
 * address as the context's `clickedLink` (it alone sets it, once for that navigation), and the
 * address loads at once. Any other arrival (typed, pasted, an agent's link) only fills the bar.
 */
export function clickedOpen(context: Record<string, unknown>, query: Record<string, string>): boolean {
  return typeof context.clickedLink === "string" && query.open !== undefined && context.clickedLink === query.open;
}

/** The message of a failed call (a `CallError`, an `Error`, anything). */
export function messageOf(error: unknown): string {
  if (typeof error === "object" && error !== null && "message" in error && typeof error.message === "string") return error.message;
  return String(error);
}
