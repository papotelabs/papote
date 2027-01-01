// The Browser tab (`shell.tab` `browser`; wiki: Browser plugin redesign): a Chrome-like window of
// the headless browser. A strip of the person's tabs and the agents' pages (each with a robot
// badge), the active tab merged into a toolbar (Back, Forward, Reload or Stop, an address bar with
// its site mark, a menu), the banner of who shares the tab, and the page itself, drawn by the
// shell's `ui-browser` from the core's stream. A tab with no address shows the new-tab page.
// Control is shared: an agent that controls the tab never locks the person out of it.
//
// A web link the person clicked in Papote arrives as `?open=` with the shell's `clickedLink` and
// loads at once in a tab of theirs (clicks.ts); any other `?open=` waits in the bar for Enter (arrive.ts).
// The backend (`page.*`, which asks the core) is polled, as it pushes nothing: while the tab is
// shown the tab list is read every second, and so is the active page's history (so the bar
// follows links clicked in the page). Words come from strings.ts, in the view's locale. What it
// keeps of itself across a tab switch, a reload and a restart: keptTabs.ts.
// Bundled into dist/views/tab.js.

import {
  ROOT_ID, call, environment, insert, keptState, navigate, onContext, onDispose, onEnvironmentChange, onInit, onVisibilityChange, poller, send, setProp,
  type ElementNode, type MutationRecord,
} from "@papote/plugin/view";
import { bodyOf } from "./body.ts";
import { navButtons, stripTabs } from "./chromeModel.ts";
import { arrive } from "./arrive.ts";
import { followTabs, keepBar, keptBarState, noOwnTab, pending, restoreSession, session, takePending, titled } from "./keptTabs.ts";
import { drivable, errorPageOf, loadProblem, openFailed, refusalStale } from "./loadError.ts";
import { clickedLinks } from "./clicks.ts";
import { barOf, failed, finished, initial, messageOf, moved, offered, refusedTyped, started, stopped, typed, type History, type TabState } from "./model.ts";
import type { slot } from "./slot.ts";
import { noteOf, stripOf, type Note } from "./tabDraws.ts";
import { buildWindow, type Window } from "./tabParts.ts";
import { tabShares } from "./tabShares.ts";
import { words, type Words } from "./strings.ts";
import { addressRefusal } from "./typedAddress.ts";
import { runTabAction, tabMenu, type TabAction } from "./tabMenu.ts";
import { RecentStore } from "./recentStore.ts";
import { isNewTab, readTabs, recentSites, sameTabs, type Tab, type Tabs } from "./tabsModel.ts";
import { loadEnded, restored, tabStates } from "./tabStates.ts";
import { whoParts } from "./who.ts";

/** How often the tab list and the active page's history are read, while the tab is shown. */
const FOLLOW_MS = 1000;

let w: Words = words("en");
let s: TabState = initial();
let tabs: Tabs | null = null;
/** An agent's tab the person looks at (`null`: their own active tab); in the address as `?agent=`. */
let viewing: string | null = null;
/** Whether the first tab list was read: only then may an engine with no page tab get the kept ones back (keptTabs.ts). */
let firstList = true;
/** The addresses the tabs went to and the hosts the person removed: the new-tab page's recent sites, kept per workspace. */
const recent = new RecentStore(() => { draw(); });
/** The tab list's failure the note shows, which the next good read clears and Retry reads again; `null`: none. */
let listError: string | null = null;
/** Counts the polls of `follow` (and navigations): an answer applies only while it is the latest. */
let pollSeq = 0;
/** The tabs not shown keep their state here, and each tab counts its calls: an answer touches only its own tab, and only while it is that tab's latest call. */
const others = tabStates();
/** Which tab the bar and the page are drawn for now. */
let shownId: string | null = null;

// The window's elements, made in `build` once the locale is known.
let strip!: ElementNode<"ui-tabs">;
let backBtn!: ElementNode<"ui-icon-button">;
let forwardBtn!: ElementNode<"ui-icon-button">;
let reloadBtn!: ElementNode<"ui-icon-button">;
let moreBtn!: ElementNode<"ui-icon-button">;
let field!: ElementNode<"ui-text-field">;
let focusField!: Window["focusField"];
let body!: ReturnType<typeof bodyOf>;
let root!: ElementNode<"ui-stack">;
let menuSlot!: ReturnType<typeof slot>;
let dialogSlot!: ReturnType<typeof slot>;
/** The site mark, the share chip and the banner (who.ts); the strip and the note (tabDraws.ts). */
let who!: ReturnType<typeof whoParts>;
let stripDraw!: ReturnType<typeof stripOf>;
let noteDraw!: ReturnType<typeof noteOf>;
/** Whether a first tab was already asked for while the person had none; `firstTab` its call while it runs. */
let emptyHandled = false;
let firstTab: Promise<void> | null = null;

const shown = (): Tab | undefined => tabs?.tabs.find((t) => t.id === (viewing ?? tabs?.active));
const own = (t: Tab | undefined): t is Tab => t !== undefined && t.agent === null;
const tabArg = (): Record<string, string> => {
  const t = shown();
  return own(t) ? { tab: t.id } : {};
};
/** Tab `id`'s state: the window's own while it is shown, else the one it keeps. */
const stateOf = (id: string | null): TabState => (id === shownId ? s : (others.peek(id ?? "") ?? restored(undefined, tabs?.tabs.find((t) => t.id === id))));
const setState = (id: string | null, next: TabState): void => {
  if (id === shownId) s = next;
  else if (id !== null) others.keep(id, { ...next, unread: next.error }); // a hidden tab's error is a call's: it waits for the tab's return
};
/** The conversations the tabs are shared with: their titles, the share dialog, the upgrade to control (tabShares.ts). */
const { nameOf, readNames, openShare, allowControl } = tabShares({ words: () => w, tabs: () => tabs, dialogSlot: () => dialogSlot, applyTabs, act });
/** Puts the agent's page shown in the address (`null`: the person's own tab), so a return shows it again. */
const showAgent = (id: string | null): void => { navigate({ query: id === null ? {} : { agent: id }, replace: true }); };

function build(): void {
  const made = buildWindow(
    w,
    {
      select: (key) => { void select(key); },
      close: (key) => { void act("page.tab_close", { tab: key }); },
      add: () => { void act("page.tab_new", {}); },
      menuAt: openMenu,
      menuUnder: (anchor) => { const t = shown(); if (t) openMenu(t.id, { anchor }); },
      go: (action) => { void go(action); },
      typed: (value) => { s = typed(s, value); keepBar(shownId, s); },
      open: (address) => { void open(address); },
    },
    () => (s.busy || shown()?.loading ? "stop" : "reload"),
  );
  ({ strip, backBtn, forwardBtn, reloadBtn, moreBtn, field, focusField, root, menuSlot, dialogSlot } = made);
  stripDraw = stripOf(strip);
  noteDraw = noteOf(made.noteSlot);
  who = whoParts({ site: made.siteSlot, chip: made.chipSlot, banner: made.bannerSlot }, {
    allow: (tab, conversation) => { void allowControl(tab, conversation); },
    stop: (tab) => { void act("page.unshare", { tab }); },
  });
  body = bodyOf(made.bodySlot, {
    open: (address) => { void open(address); },
    // The engine's error page reloads; an address refused before the page moved is opened again.
    retry: (problem) => { void (problem.retry === "open" ? open(problem.url) : go("reload")); },
    forget: (host) => { recent.remove(host); draw(); },
    live: (live) => { s = { ...s, live }; draw(); if (live) void follow(); },
    failed: (message) => { s = failed(s, message); draw(); },
  });
}

/** The words that do not depend on the state, again in a new locale. */
function relabel(): void {
  send(
    setProp(strip, "label", w.t("tabs")),
    setProp(strip, "addLabel", w.t("newTabButton")),
    setProp(backBtn, "label", w.t("back")),
    setProp(forwardBtn, "label", w.t("forward")),
    setProp(moreBtn, "label", w.t("more")),
    setProp(field, "label", w.t("address")),
    setProp(field, "placeholder", w.t("placeholder")),
  );
  stripDraw.again();
  who.again();
  body.again();
  noteDraw.again();
  draw();
}

/**
 * The slim line under the toolbar: an error, or a link's ask (warning), else none. The tab list's
 * failure has Retry, which reads it again; any other error has Dismiss, as nothing it could retry.
 */
function noteNow(): Note | null {
  const clear = () => { s = failed(s, null); listError = null; draw(); };
  if (s.error && s.error === listError) return { message: s.error, tone: "danger", retry: { label: w.t("retry"), press: () => { clear(); void refresh(); } } };
  if (s.error) return { message: s.error, tone: "danger", retry: { label: w.t("dismiss"), press: clear } };
  return s.asked !== null ? { message: w.t("linkAsks"), tone: "warning", retry: null } : null;
}

/** The window, from the state. */
function draw(): void {
  const t = shown();
  const out: MutationRecord[] = [];
  const switched = (t?.id ?? null) !== shownId;
  if (switched) {
    // A link's address asked while no tab was shown waits in the bar of the first one shown (made for it, or read).
    const asked = shownId === null && own(t) ? s.asked : null;
    if (shownId !== null) others.keep(shownId, s); // the tab left keeps its call, its load and what was typed in it
    shownId = t?.id ?? null;
    pollSeq += 1; // a poll in flight answers for the tab that was shown
    // What it had this session, else its bar kept from before (typed text, a link's offer).
    s = restored(shownId === null ? undefined : (others.take(shownId) ?? keptBarState(shownId)), t);
    if (asked !== null) s = offered(s, asked);
    // A new tab is shown: its address bar takes the focus. Never on a poll of the same tab, nor on a tab loading what was typed.
    if (own(t) && isNewTab(t) && s.opening === null) {
      const fresh = focusField(w);
      field = fresh.field;
      out.push(...fresh.records);
    }
  }
  // The engine's error page took over (or a page replaced the one the refusal stood over): the refusal is stale.
  // The bar keeps the address asked for, which names the error page when it has no address of its own.
  if (refusalStale(t, s)) s = { ...s, refused: null, address: s.editing || t?.loadError == null ? s.address : (s.refused?.url ?? s.address) };
  s = loadEnded(s, t);
  const person = t !== undefined && t.agent === null;
  const theirs = t !== undefined && t.agent !== null;
  // The plugin's error page has no stream to say `live`: the tab is still driven (Back, Reload, a new address).
  const live = drivable(t, s);
  // The new-tab page has nothing to reload (its `live` may be the page's drawn before it).
  const blank = isNewTab(t) && s.opening === null && loadProblem(t, s) === null;
  const nav = navButtons(w, { canBack: person && live && s.history?.canGoBack === true, canForward: person && live && s.history?.canGoForward === true, canReload: person && (s.busy || t.loading || (live && !blank)), busy: s.busy || t?.loading === true });
  stripDraw.draw(out, stripTabs(titled(tabs?.tabs ?? []), t?.id, w, nameOf));
  out.push(
    setProp(backBtn, "disabled", nav.back.disabled),
    setProp(forwardBtn, "disabled", nav.forward.disabled),
    setProp(reloadBtn, "disabled", nav.reload.disabled),
    setProp(reloadBtn, "icon", nav.reload.icon),
    setProp(reloadBtn, "label", nav.reload.label),
    setProp(moreBtn, "disabled", t === undefined),
    setProp(field, "disabled", theirs),
  );
  noteDraw.draw(out, noteNow());
  if (theirs) out.push(setProp(field, "value", barOf(t.url)));
  else if (switched || !s.editing || s.asked !== null) out.push(setProp(field, "value", s.address));
  const problem = loadProblem(t, s);
  who.draw(out, { w, tab: t, problem, compact: environment()?.size === "compact", nameOf });
  out.push(...body.draw({ w, tab: t, problem, opening: s.opening !== null, sites: recentSites(tabs?.tabs ?? [], recent.seen, recent.removed) }));
  send(...out);
  keepBar(shownId, s);
  // A tab put back after a restart opens its address once it is shown.
  const due = switched ? takePending(t) : null;
  if (due !== null) void open(due);
}

/** Takes a fresh tab list: remembers where the tabs went, and draws. */
function setTabs(next: Tabs): void {
  if (viewing !== null && !next.tabs.some((t) => t.id === viewing)) {
    viewing = null;
    showAgent(null);
  }
  const changed = !sameTabs(tabs, next);
  tabs = next;
  // The window always shows one tab: a person with none gets a new one (once, so a refusal does not loop),
  // or, at the view's first list (the engine started anew), the page tabs kept from before.
  if (noOwnTab(next)) {
    if (!emptyHandled) {
      emptyHandled = true;
      // A click meanwhile waits for it (clicks.ts `firstTab`): the restore, or the new tab, goes first.
      firstTab = (firstList && session.get() !== null ? restore() : act("page.tab_new", {})).then(() => { firstTab = null; });
    }
  } else emptyHandled = false;
  firstList = false;
  followTabs(next); // after the restore read the kept session: this list may have none
  others.only(new Set(next.tabs.map((t) => t.id))); // a closed tab's state and calls go with it
  recent.tabs(next.tabs);
  if (changed || shownId !== (shown()?.id ?? null)) draw();
}

/** Applies a tab list a call answered, or says the answer was not one. */
function applyTabs(answer: unknown, what: string): void {
  const next = readTabs(answer);
  if (next === null) {
    s = failed(s, w.t("tabsFailed", { reason: `${what}: not a tab list` }));
    draw();
    return;
  }
  setTabs(next);
}

/** Reads the tab list; a failure is shown, and the next good read clears it. */
async function refresh(): Promise<void> {
  try {
    const next = readTabs(await call("page.tabs"));
    if (next === null) throw new Error("not a tab list");
    setTabs(next);
    if (listError !== null) {
      if (s.error === listError) s = failed(s, null);
      listError = null;
      draw();
    }
  } catch (error) {
    const message = w.t("tabsFailed", { reason: messageOf(error) });
    if (s.error === message) return;
    listError = message;
    s = failed(s, message);
    draw();
  }
}

/** A call that answers the tab list (close, activate, unshare…), or a new tab (then the list is read again). */
async function act(handler: string, args: Record<string, unknown>): Promise<void> {
  try {
    const answer = await call(handler, args);
    if (handler === "page.tab_new" || handler === "page.tab_duplicate") await refresh();
    else applyTabs(answer, handler);
  } catch (error) {
    s = failed(s, messageOf(error));
    draw();
  }
}

/** Puts the kept page tabs back in an engine that has none, else makes one new tab. */
async function restore(): Promise<void> {
  if (await restoreSession((handler, args) => call(handler, args))) await refresh();
  else await act("page.tab_new", {});
}

/** Shows an agent's tab, or activates one of the person's. */
async function select(key: string): Promise<void> {
  const t = tabs?.tabs.find((x) => x.id === key);
  if (t === undefined) return;
  if (t.agent !== null) {
    viewing = key;
    showAgent(key);
    draw();
    return;
  }
  if (viewing !== null) showAgent(null);
  viewing = null;
  const active = tabs?.active === key;
  // Shown at once, before the backend (which may still answer another tab's call) says so.
  if (tabs && !active) tabs = { ...tabs, active: key };
  draw();
  if (!active) await act("page.tab_activate", { tab: key });
}

/**
 * Runs a call of tab `id` (the shown one by default); `opening`: the address it opens, whose refusal
 * by the engine is a page that did not load. The answer goes to that tab's own state, shown or not,
 * and only while it is that tab's latest call (a newer one, or Stop, makes it late).
 */
async function run(what: () => Promise<History | null>, opening?: string, id: string | null = shown()?.id ?? null): Promise<void> {
  pollSeq += 1; // a poll in flight now would answer for the page as it was
  const mine = others.nextRun(id ?? "");
  const over = errorPageOf(tabs?.tabs.find((t) => t.id === id)); // the error page a refusal of `opening` stands over
  setState(id, started(stateOf(id), opening ?? null, tabs?.tabs.find((t) => t.id === id)?.url ?? null));
  draw();
  const late = () => mine !== others.lastRun(id ?? ""); // a closed tab's count is gone: late too
  try {
    const h = await what();
    if (late()) return;
    const done = finished(stateOf(id));
    setState(id, h === null ? done : moved(done, h));
  } catch (error) {
    if (late()) return;
    setState(id, opening === undefined ? finished(stateOf(id), messageOf(error)) : openFailed(stateOf(id), opening, messageOf(error), over));
  }
  draw();
}

function open(address: string): Promise<void> {
  const url = address.trim();
  if (url === "" || (shown() !== undefined && !own(shown()))) return Promise.resolve();
  const refusal = addressRefusal(url);
  if (refusal !== null) {
    s = refusedTyped(s, w.t(refusal, { text: url })); draw();
    return Promise.resolve();
  }
  const blank = barOf(url) === ""; // about:blank is the new-tab page: the bar empties, and holds nothing while it loads
  if (blank) s = { ...s, editing: false, address: "" };
  return load(url, shown()?.id ?? null, tabArg(), blank);
}

/**
 * Opens `url` in tab `on` (`args` names it to the backend), typed in the bar or a link clicked in Papote.
 * The open answers while the page may still load: its end, or its failure, comes with the tab list.
 */
function load(url: string, on: string | null, args: Record<string, string>, blank = false): Promise<void> {
  if (barOf(url) !== "") recent.opened(url); // a site the person removed and opens again is a recent site again (never about:blank)
  return run(async () => {
    await call("page.open", { url, ...args });
    await refresh();
    return on !== null && tabs?.tabs.some((t) => t.id === on) ? openedHistory(on) : null;
  }, blank ? undefined : url, on);
}

/** Where tab `id` went after an open that succeeded; a failed read (the engine swapping to its error page) is no notice: the poll catches up. */
async function openedHistory(id: string): Promise<History | null> {
  try {
    return await call<History>("page.history", { tab: id });
  } catch {
    return null;
  }
}

function go(action: "back" | "forward" | "reload" | "stop", args: Record<string, string> = tabArg()): Promise<void> {
  const t = shown();
  if (!own(t)) return Promise.resolve();
  if (action === "stop") {
    // The running call may queue behind another (a shared tab's open waits for its load): Stop ends the loading state now, and asks the engine in the background (its failure is ignored).
    // Its answer is not the bar's: a load stopped before its page came is still at the old page, or about:blank (stopped holds what was asked for).
    others.nextRun(t.id); pollSeq += 1;
    s = stopped(s, t.url);
    draw();
    void call("page.navigate", { action, ...args }).then(() => refresh(), () => undefined);
    return Promise.resolve();
  }
  return run(() => call<History>("page.navigate", { action, ...args }));
}

/** Reads where the active page is, so the bar follows a link clicked in the page. */
async function follow(): Promise<void> {
  const t = shown();
  if (!own(t) || !drivable(t, s) || s.busy) return;
  pollSeq += 1;
  const seq = pollSeq;
  try {
    const h = await call<History>("page.history", { tab: t.id });
    // A newer poll (or a navigation) began meanwhile, or another tab is shown: this answer is older than the page's state.
    if (seq !== pollSeq || shown()?.id !== t.id || s.busy) return;
    const same = s.history && h.url === s.history.url && h.canGoBack === s.history.canGoBack && h.canGoForward === s.history.canGoForward;
    // The bar that should follow the page, and does not (it took an older tab list's address), is put right; over an error page it keeps the address asked for.
    const follows = !s.editing && s.opening === null && s.refused === null && t.loadError === null;
    if (same && (!follows || s.address === barOf(h.url))) return;
    // A first read of a page that did not move keeps a refusal made meanwhile: only a page that moved makes it stale.
    const stays = s.refused !== null && h.url === (s.history?.url ?? t.url) ? s.refused : null;
    s = { ...moved(s, h), refused: stays };
    draw();
  } catch {
    // The page closed meanwhile: `live` false comes from the stream.
  }
}

/** Opens the menu of tab `key`, at the pointer or under the toolbar's ⋮. */
function openMenu(key: string, place: { x: number; y: number } | { anchor: string }): void {
  const t = tabs?.tabs.find((x) => x.id === key);
  if (t === undefined) return;
  const rest = tabs?.tabs.filter((x) => x.agent === null && x.id !== key).length ?? 0;
  const close = () => { if (menuSlot.filled()) send(...menuSlot.set(null)); };
  const reload = (id: string) => run(async () => { await call("page.navigate", { action: "reload", tab: id }); return null; }, undefined, id);
  // Share opens the dialog, a grant of reach: nothing of it is kept (tabShares.ts).
  const choose = (action: TabAction) => { close(); void runTabAction(t, action, { reload, act, share: openShare, tabs: () => tabs }); };
  send(...menuSlot.set(tabMenu({ w, tab: t, others: rest, place, close, choose })));
}

/** Reads the tab list and follows the page every FOLLOW_MS: the poller waits while the tab is hidden and reads at once when it is shown again. */
const watcher = poller<void>({
  read: async () => {
    await refresh();
    await follow();
  },
  onAnswer: () => undefined,
  everyMs: FOLLOW_MS,
  readOnStart: false,
});

onVisibilityChange((visible) => {
  if (visible) void refresh();
});
onDispose(() => { watcher.stop(); });

/** Web links the person clicked in Papote (clicks.ts): each loads at once, in the new-tab page shown or a new tab. */
const openClicked = clickedLinks({
  tabs: () => tabs, refresh, firstTab: () => firstTab, newTab: () => call("page.tab_new", {}),
  // A tab put back after a restart, waiting to open its own address, is never a clicked link's.
  busy: (id) => { const st = stateOf(id); return st.busy || st.opening !== null || pending.get(id) !== undefined; },
  show: async (id) => { if (viewing === null && tabs?.active === id) draw(); else await select(id); },
  load: (url, id) => load(url, id, { tab: id }),
  failed: (url, message) => { s = { ...offered(s, url), error: message ?? s.error ?? w.t("tabsFailed", { reason: "page.tab_new: no new tab" }) }; draw(); },
});

/** The address's query, at the start and at each new context (arrive.ts). */
const arrival = (context: Record<string, unknown>, atStart = false): Promise<void> => arrive(context, {
  tabs: () => tabs, refresh,
  showAgent: (conversation) => { viewing = conversation; draw(); },
  offer: (url) => { viewing = null; draw(); s = offered(s, url); draw(); },
  clicked: (url) => { viewing = null; return openClicked(url); },
  noAgentPage: () => { s = failed(s, w.t("noAgentPage")); draw(); },
}, atStart);

onContext((context) => arrival(context));

onEnvironmentChange(({ locale }, changed) => {
  if (!root) return;
  if (changed.includes("locale")) {
    w = words(locale);
    relabel();
  } else if (changed.includes("size")) draw(); // the chip gives way in a narrow window (who.ts)
});

onInit(async (context, init) => {
  w = words(init.locale);
  await keptState().load(); // each tab's bar and the kept page tabs, before the first draw
  build();
  send(insert(ROOT_ID, 0, root));
  draw();
  void recent.load();
  watcher.start();
  await refresh();
  void readNames().then(() => { stripDraw.again(); who.again(); draw(); });
  await arrival(context, true);
});
