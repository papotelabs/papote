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
  call, environment, keptState, onContext, onDispose, onEnvironmentChange, onInit, poller, send, setProp,
  type ElementNode, type MutationRecord,
} from "@papote/plugin/view";
import { bodyOf } from "./body.ts";
import { navButtons, stripTabs } from "./chromeModel.ts";
import { agentAsk, arrive } from "./arrive.ts";
import { followTabs, holding, keepBar, keptBarState, noOwnTab, pending, restoreOrNew, takePending, titled } from "./keptTabs.ts";
import { drivable, errorPageOf, loadProblem, openFailed, refusalStale } from "./loadError.ts";
import { clickedLinks } from "./clicks.ts";
import { listCalls } from "./listCalls.ts";
import { freshRead, listOrder } from "./listOrder.ts";
import { barOf, failed, finished, initial, messageOf, moved, offered, refusedTyped, started, stopped, typed, type History, type TabState } from "./model.ts";
import { OpenStore, openedHistory } from "./openRecord.ts";
import { closedPages, openIfClosed } from "./pageClosed.ts";
import type { slot } from "./slot.ts";
import { noteFor, noteOf, stripOf } from "./tabDraws.ts";
import { buildWindow, type Window } from "./tabParts.ts";
import { tabShares } from "./tabShares.ts";
import { words, type Words } from "./strings.ts";
import { addressRefusal } from "./typedAddress.ts";
import { chooseAction, tabMenu } from "./tabMenu.ts";
import { RecentStore } from "./recentStore.ts";
import { isNewTab, readTabs, recentSites, sameTabs, type Tab, type Tabs } from "./tabsModel.ts";
import { followLoad, listedAtRest, loadEnded, loadingAddress, mayFollow, restored, startLoads, tabStates, unloaded } from "./tabStates.ts";
import { whoParts } from "./who.ts";

/** How often the tab list and the active page's history are read, while the tab is shown. */
const FOLLOW_MS = 1000;

let w: Words = words("en");
let s: TabState = initial();
let tabs: Tabs | null = null;
/** The loads under way when the view started, the only ones the bar may follow on a tab with a page (tabStates.ts `startLoads`); `null` before the first list. */
let starts: Map<string, string> | null = null;
/** An agent's tab the person looks at (`null`: their own active tab); in the address as `?agent=…&kept=1` (arrive.ts). */
let viewing: string | null = null;
/** Whether the first tab list was read: only then may an engine with no page tab get the kept ones back (keptTabs.ts). */
let firstList = true;
/** The addresses the tabs went to and the hosts the person removed: the new-tab page's recent sites, kept per workspace. */
const recent = new RecentStore(() => { draw(); });
/** The person's last open, kept a few seconds across a reload of Papote's page (openRecord.ts). */
const opens = new OpenStore();
/** The tab list's failure the note shows, which the next good read clears and Retry reads again; `null`: none. */
let listError: string | null = null;
/** Counts the polls of `follow` (and navigations): an answer applies only while it is the latest. */
let pollSeq = 0;
/** The tabs not shown keep their state here, and each tab counts its calls: an answer touches only its own tab, and only while it is that tab's latest call. */
const others = tabStates();
/** The tabs whose page is not open in the engine (its idle stop, a crash): the one shown opens its address again, once (pageClosed.ts). */
const pages = closedPages({ runs: (id) => others.lastRun(id), ready: (id) => shown()?.id === id && !s.busy && !s.editing, open: (t) => { void load(t.url, t.id, { tab: t.id }); }, draw: () => { draw(); } });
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
let mount!: Window["mount"];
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
/** Which answers about the list apply, the backend answering out of order (listOrder.ts), and the actions on it (listCalls.ts). */
const order = listOrder(() => { void refresh(); });
const freshList = () => freshRead(order, refresh);
const { act, activate } = listCalls({
  order,
  tabs: () => tabs,
  show: (next) => { tabs = next; draw(); },
  apply: (answer, what) => { applyTabs(answer, what); },
  refresh,
  failed: (message) => { s = failed(s, message); draw(); },
});
/** The tab that took over what was done while no tab was shown (an open and its call), and the count of such takeovers. */
let adopted: { id: string; era: number } | null = null;
let era = 0;
/** The agent's page shown, in the address; one a link asked for is shown (or said to be missing) at the next good read of the list (arrive.ts). */
const agentPage = agentAsk({
  tabs: () => tabs,
  show: (conversation) => { viewing = conversation; draw(); },
  missing: () => { s = failed(s, w.t("noAgentPage")); draw(); },
});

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
const { nameOf, want, openShare, allowControl } = tabShares({ words: () => w, tabs: () => tabs, shownId: () => shownId, freshList, dialogSlot: () => dialogSlot, applyTabs, act, changed: () => { draw(); } });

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
      typed: (value) => { const had = s.asked; s = typed(s, value); keepBar(shownId, s); if (s.asked !== had) draw(); }, // a link's warning goes with its text
      open: (address) => { void open(address); },
    },
    () => (s.busy || shown()?.loading || opens.waiting(shown()) !== null ? "stop" : "reload"),
  );
  ({ strip, backBtn, forwardBtn, reloadBtn, moreBtn, field, focusField, mount, root, menuSlot, dialogSlot } = made);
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
    live: (live) => {
      const t = shown();
      pages.live(t?.id, live);
      s = { ...s, live }; draw();
      pages.restore(t, s); // once the core confirms it, and no newer call began (pageClosed.ts)
      if (live) void follow();
    },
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

/** The note's error goes (its Dismiss, or Retry before it reads the list again). */
const clearNote = () => { s = failed(s, null); listError = null; draw(); };

/** The window, from the state. */
function draw(): void {
  const t = shown();
  const out: MutationRecord[] = [];
  const switched = (t?.id ?? null) !== shownId;
  if (switched) {
    // What was done while no tab was shown (an open and its call, a link's ask) goes to the first tab of the person's shown
    // (made for it, or read); not a failure, which was about having no tab.
    const carried = shownId === null && own(t) ? { ...s, unread: null } : undefined;
    if (shownId !== null) others.keep(shownId, s); // the tab left keeps its call, its load and what was typed in it
    shownId = t?.id ?? null;
    pollSeq += 1; // a poll in flight answers for the tab that was shown
    if (carried !== undefined && shownId !== null) {
      others.adopt(shownId);
      era += 1;
      adopted = { id: shownId, era };
    }
    // What was carried over, else what it had this session, else its bar kept from before (typed text).
    s = restored(holding(carried) ?? (shownId === null ? undefined : (others.take(shownId) ?? keptBarState(shownId))), t, mayFollow(starts, t));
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
  s = followLoad(loadEnded(s, t), t, mayFollow(starts, t)); // the load under way at start, or on a blank tab, shows where it goes (tabStates.ts)
  const awaited = opens.waiting(t); // the person's open the engine has not begun, from before a reload (openRecord.ts)
  const waiting = s.editing ? null : awaited;
  const person = t !== undefined && t.agent === null;
  const theirs = t !== undefined && t.agent !== null;
  // The plugin's error page has no stream to say `live`: the tab is still driven (Back, Reload, a new address).
  const live = drivable(t, s);
  // The new-tab page has nothing to reload (its `live` may be the page's drawn before it).
  const blank = isNewTab(t) && s.opening === null && loadProblem(t, s) === null;
  const nav = navButtons(w, { canBack: person && live && s.history?.canGoBack === true, canForward: person && live && s.history?.canGoForward === true, canReload: person && (s.busy || t.loading || awaited !== null || (live && !blank) || pages.shut(t)), busy: s.busy || t?.loading === true || awaited !== null });
  // A tab put back after a restart is titled by the host it will open (keptTabs.ts `titled`).
  stripDraw.draw(out, stripTabs(titled(tabs?.tabs ?? []), t?.id, w, nameOf, (x) => loadingAddress(x, stateOf(x.id), mayFollow(starts, x), opens.waiting(x))));
  out.push(
    setProp(backBtn, "disabled", nav.back.disabled),
    setProp(forwardBtn, "disabled", nav.forward.disabled),
    setProp(reloadBtn, "disabled", nav.reload.disabled),
    setProp(reloadBtn, "icon", nav.reload.icon),
    setProp(reloadBtn, "label", nav.reload.label),
    setProp(moreBtn, "disabled", t === undefined),
    setProp(field, "disabled", theirs),
  );
  noteDraw.draw(out, noteFor(s, listError, w, { clear: clearNote, retry: () => { void refresh(); } }));
  if (theirs) out.push(setProp(field, "value", barOf(t.url)));
  else if (switched || !s.editing || s.asked !== null) out.push(setProp(field, "value", waiting !== null && !s.editing ? waiting : s.address));
  const problem = loadProblem(t, s);
  who.draw(out, { w, tab: t, problem, unloaded: unloaded(s, t) || waiting !== null || pages.shut(t), compact: environment()?.size === "compact", nameOf });
  out.push(...body.draw({ w, tab: t, problem, opening: s.opening !== null, sites: recentSites(tabs?.tabs ?? [], recent.seen, recent.removed), sitesUnread: recent.unread }));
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
    agentPage.address(null);
  }
  const changed = !sameTabs(tabs, next);
  starts = startLoads(starts, next.tabs);
  const resumed = opens.list(next.tabs, Date.now());
  if (resumed.follow !== null) starts.set(resumed.follow.id, resumed.follow.url); // the load the person asked for before a reload: followed as one under way at start
  tabs = next;
  // The window always shows one tab: a person with none gets a new one (once, so a refusal does not loop),
  // or, at the view's first list (the engine started anew), the page tabs kept from before.
  if (noOwnTab(next)) {
    if (!emptyHandled) {
      emptyHandled = true;
      // A click meanwhile waits for it (clicks.ts `firstTab`): the restore, or the new tab, goes first.
      firstTab = (firstList ? restoreOrNew({ call, order, freshList, newTab: () => act("page.tab_new", {}) }) : act("page.tab_new", {})).then(() => { firstTab = null; });
    }
  } else emptyHandled = false;
  firstList = false;
  followTabs(next); // after the restore read the kept session: this list may have none
  const ids = new Set(next.tabs.map((t) => t.id));
  others.only(ids); pages.only(ids); others.follow(next.tabs, (x) => mayFollow(starts, x)); // a closed tab's state, calls and closed page go with it; a hidden tab's state follows its load
  recent.tabs(next.tabs);
  want(next.tabs); // a conversation not named yet: its title is read
  const now = shown();
  const was = s;
  if (now !== undefined && now.id === shownId) s = listedAtRest(s, now); // a load back where it began ends (tabStates.ts)
  if (changed || resumed.moved || was !== s || shownId !== (now?.id ?? null)) draw();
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

/**
 * Reads the tab list; a failure is shown, and the next good read clears it. A read that overlapped an
 * action on the list (a click on a tab, a close) may have been served before it: it is dropped, and
 * the list read again once the actions end (listOrder.ts). Answers whether the list was applied.
 */
async function refresh(): Promise<"applied" | "failed" | "dropped"> {
  const read = order.read();
  try {
    const next = readTabs(await call("page.tabs"));
    if (!order.fresh(read)) return "dropped";
    if (next === null) throw new Error("not a tab list");
    setTabs(next);
    if (listError !== null) {
      if (s.error === listError) s = failed(s, null);
      listError = null;
      draw();
    }
    agentPage.settle();
    return "applied";
  } catch (error) {
    if (!order.fresh(read)) return "dropped";
    const message = w.t("tabsFailed", { reason: messageOf(error) });
    if (s.error !== message) {
      listError = message;
      s = failed(s, message);
      draw();
    }
    return "failed";
  }
}

/** Shows an agent's tab, or activates one of the person's (listCalls.ts). */
async function select(key: string): Promise<void> {
  const t = tabs?.tabs.find((x) => x.id === key);
  if (t === undefined) return;
  agentPage.drop(); // the person's choice wins over an agent's page a link asked for before
  if (t.agent !== null) {
    viewing = key;
    agentPage.address(key);
    draw();
    return;
  }
  if (viewing !== null) agentPage.address(null);
  viewing = null;
  const before = tabs?.active ?? null;
  if (before === key || tabs === null) return draw();
  await activate(key, before);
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
  // A call made while no tab was shown answers for the first tab shown since (`draw` adopts it).
  const at = era;
  const to = (): string | null => id ?? (adopted !== null && adopted.era === at + 1 ? adopted.id : null);
  const late = () => mine !== others.lastRun(to() ?? ""); // a closed tab's count is gone: late too
  try {
    const h = await what();
    if (late()) return;
    const done = finished(stateOf(to()));
    setState(to(), h === null ? done : moved(done, h));
  } catch (error) {
    if (late()) return;
    if (opening !== undefined) opens.stopped(to());
    setState(to(), opening === undefined ? finished(stateOf(to()), messageOf(error)) : openFailed(stateOf(to()), opening, messageOf(error), over));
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
  opens.opened(on, url, Date.now(), errorPageOf(tabs?.tabs.find((t) => t.id === on))); // a view that starts before the engine begins the load shows it (openRecord.ts)
  return run(async () => {
    await call("page.open", { url, ...args });
    await refresh();
    return on !== null && tabs?.tabs.some((t) => t.id === on) ? openedHistory(on) : null;
  }, blank ? undefined : url, on);
}

function go(action: "back" | "forward" | "reload" | "stop", args: Record<string, string> = tabArg()): Promise<void> {
  const t = shown();
  if (!own(t)) return Promise.resolve();
  if (action === "stop") {
    // The running call may queue behind another (a shared tab's open waits for its load): Stop ends the loading state now, and asks the engine in the background (its failure is ignored).
    // Its answer is not the bar's: a load stopped before its page came is still at the old page, or about:blank (stopped holds what was asked for).
    others.nextRun(t.id); pollSeq += 1;
    starts?.delete(t.id); // a load stopped is not followed again, its redirects neither
    opens.stopped(t.id);
    s = stopped(s, t.url, t.loadingUrl);
    draw();
    void call("page.navigate", { action, ...args }).then(() => refresh(), () => undefined);
    return Promise.resolve();
  }
  if (action === "reload" && pages.shut(t)) return load(t.url, t.id, { tab: t.id }); // its page is not open: Reload opens its address again (pageClosed.ts)
  return run(() => call<History>("page.navigate", { action, ...args }).catch((e: unknown) => openIfClosed(e, t, action === "reload")));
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

/** Opens the menu of tab `key`, at the pointer or under the toolbar's ⋮ (tabMenu.ts does what it chose). */
function openMenu(key: string, place: { x: number; y: number } | { anchor: string }): void {
  const t = tabs?.tabs.find((x) => x.id === key);
  if (t === undefined) return;
  const rest = tabs?.tabs.filter((x) => x.agent === null && x.id !== key).length ?? 0;
  const close = () => { if (menuSlot.filled()) send(...menuSlot.set(null)); };
  const reload = (id: string) => run(async () => { await call("page.navigate", { action: "reload", tab: id }); return null; }, undefined, id);
  // Share opens the dialog, a grant of reach: nothing of it is kept (tabShares.ts).
  send(...menuSlot.set(tabMenu({ w, tab: t, others: rest, place, close, choose: (action) => { close(); void chooseAction(t, action, { tabs: () => tabs, reload, act, share: openShare }); } })));
}

/**
 * Reads the tab list and follows the page every FOLLOW_MS: the poller waits while the tab is hidden and
 * reads at once when it is shown again (so no visibility handler reads it too: the list was read twice).
 */
const watcher = poller<void>({
  read: async () => { await refresh(); await follow(); },
  onAnswer: () => undefined,
  everyMs: FOLLOW_MS,
  readOnStart: false,
});

onDispose(() => { watcher.stop(); recent.stop(); });

/** Web links the person clicked in Papote (clicks.ts): each loads at once, in the new-tab page shown or a new tab. */
const openClicked = clickedLinks({
  tabs: () => tabs, refresh: freshList, firstTab: () => firstTab, newTab: () => call("page.tab_new", {}),
  // A tab put back after a restart, waiting to open its own address, is never a clicked link's.
  busy: (id) => { const st = stateOf(id); return st.busy || st.opening !== null || pending.get(id) !== undefined; },
  show: async (id) => { if (viewing === null && tabs?.active === id) draw(); else await select(id); },
  load: (url, id) => load(url, id, { tab: id }),
  failed: (url, message) => { s = { ...offered(s, url), error: message ?? s.error ?? w.t("tabsFailed", { reason: "page.tab_new: no new tab" }) }; draw(); },
});

/** A `browser:` link's arrival, or the address kept from before: at the start and at each new context (arrive.ts). */
const arrival = (context: Record<string, unknown>): Promise<void> => arrive(context, {
  refresh, agent: agentPage,
  offer: (url) => { viewing = null; draw(); s = offered(s, url); draw(); },
  clicked: (url) => { viewing = null; return openClicked(url); },
});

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
  send(...mount());
  draw();
  void recent.load();
  await opens.start(Date.now());
  watcher.start();
  await refresh(); // the tab list's conversations have their titles read (`want`)
  await arrival(context);
});
