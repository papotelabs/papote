// The Browser tab (`shell.tab` `browser`; wiki: Browser plugin redesign): a Chrome-like window of
// the headless browser. A strip of the person's tabs and the agents' pages (each with a robot
// badge), the active tab merged into a toolbar (Back, Forward, Reload or Stop, an address bar with
// its site mark, a menu), the banner of who shares the tab, and the page itself, drawn by the
// shell's `ui-browser` from the core's stream. A tab with no address shows the new-tab page.
// Control is shared: an agent that controls the tab never locks the person out of it.
//
// The backend (`page.*`, which asks the core) is polled, as it pushes nothing: while the tab is
// shown the tab list is read every second, and so is the active page's history (so the bar
// follows links clicked in the page). Words come from strings.ts, in the view's locale.
// Bundled into dist/views/tab.js.

import {
  ROOT_ID, call, el, insert, navigate, onContext, onDispose, onEnvironmentChange, onInit, onVisibilityChange, poller, remove, send, setProp, text,
  type ElementNode, type MutationRecord,
} from "@papote/plugin/view";
import { bannerNode, bannerOf, chipOf } from "./banner.ts";
import { bodyOf } from "./body.ts";
import { navButtons, siteMark, stripTabs } from "./chromeModel.ts";
import { drivable, errorPageOf, loadProblem, openFailed, refusalStale } from "./loadError.ts";
import { failed, finished, initial, linkAsk, messageOf, moved, offered, refusedTyped, started, stopped, typed, type History, type TabState } from "./model.ts";
import type { slot } from "./slot.ts";
import { buildWindow, openShareDialog, type Window } from "./tabParts.ts";
import { words, type Words } from "./strings.ts";
import { addressRefusal } from "./typedAddress.ts";
import { tabMenu, type TabAction } from "./tabMenu.ts";
import {
  agentName, isNewTab, listFailure, readCandidates, readTabs, recentSites, remember, sameTabs, securityOf,
  type Candidate, type Tab, type Tabs,
} from "./tabsModel.ts";

/** How often the tab list and the active page's history are read, while the tab is shown. */
const FOLLOW_MS = 1000;

let w: Words = words("en");
let s: TabState = initial();
let tabs: Tabs | null = null;
/** An agent's tab the person looks at (`null`: their own active tab). */
let viewing: string | null = null;
/** The conversations' titles, by id, as `page.conversations` last listed them. */
let known: Candidate[] = [];
/** The addresses the tabs went to, newest last: the new-tab page's recent sites. */
let seen: string[] = [];
/** The hosts the person removed from the recent sites, for this view's life. */
const removed = new Set<string>();
/** Whether the note shows the tab list's failure, which the next good read clears. */
let listFailing = false;
/** Counts the polls of `follow` (and navigations): an answer applies only while it is the latest. */
let pollSeq = 0;
/** Counts the tab's calls (`run`): the answer of one that is no longer the latest, or that Stop ended, is dropped. */
let runSeq = 0;
/** Which tab the bar and the page are drawn for now, and what each part of the window last drew. */
let shownId: string | null = null;
let stripKey = "";
let stripCount = 0;
let bannerKey: string | null = null;
let chipKey: string | null = null;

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
let siteSlot!: ReturnType<typeof slot>;
let noteSlot!: ReturnType<typeof slot>;
let bannerSlot!: ReturnType<typeof slot>;
let chipSlot!: ReturnType<typeof slot>;
let menuSlot!: ReturnType<typeof slot>;
let dialogSlot!: ReturnType<typeof slot>;
/** What the note and the site mark last drew. */
let noteKey = "";
let siteKey = "";
/** Whether a first tab was already asked for while the person had none. */
let emptyHandled = false;

const shown = (): Tab | undefined => tabs?.tabs.find((t) => t.id === (viewing ?? tabs?.active));
const own = (t: Tab | undefined): t is Tab => t !== undefined && t.agent === null;
const tabArg = (): Record<string, string> => {
  const t = shown();
  return own(t) ? { tab: t.id } : {};
};
const nameOf = (conversation: string): string =>
  agentName(conversation, new Map(known.map((c) => [c.id, c.title])), (id) => w.t("conversationFallback", { id }));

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
      typed: (value) => { s = typed(s, value); },
      open: (address) => { void open(address); },
    },
    () => (s.busy || shown()?.loading ? "stop" : "reload"),
  );
  ({ strip, backBtn, forwardBtn, reloadBtn, moreBtn, field, focusField, root, siteSlot, noteSlot, bannerSlot, chipSlot, menuSlot, dialogSlot } = made);
  body = bodyOf(made.bodySlot, {
    open: (address) => { void open(address); },
    // The engine's error page reloads; an address refused before the page moved is opened again.
    retry: (problem) => { void (problem.retry === "open" ? open(problem.url) : go("reload")); },
    forget: (host) => { removed.add(host); draw(); },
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
  stripKey = "";
  bannerKey = null;
  chipKey = null;
  body.again();
  noteKey = "";
  siteKey = "";
  draw();
}

/** The slim line under the toolbar: an error with Retry, or a link's ask (warning), else none. */
function drawNote(out: MutationRecord[]): void {
  const message = s.error ? s.error : s.asked !== null ? w.t("linkAsks") : "";
  const tone = s.error ? "danger" : "warning";
  const key = message === "" ? "" : `${tone}:${message}`;
  if (key === noteKey) return;
  noteKey = key;
  if (message === "") {
    out.push(...noteSlot.set(null));
    return;
  }
  const retry = s.error
    ? [el("ui-button", { size: "small" }, [text(w.t("retry"))], { press: () => { s = failed(s, null); listFailing = false; draw(); void refresh(); } })]
    : [];
  out.push(...noteSlot.set(el("ui-callout", { tone, anchor: "note" }, [text(message), ...retry])));
}

/** The strip: a tab for each page, rebuilt when anything one shows changed. */
function drawStrip(out: MutationRecord[]): void {
  const props = stripTabs(tabs?.tabs ?? [], shown()?.id, w, nameOf);
  const key = JSON.stringify(props);
  if (key === stripKey) return;
  stripKey = key;
  for (let i = stripCount - 1; i >= 0; i -= 1) out.push(remove(strip, i));
  props.forEach((p, i) => { out.push(insert(strip, i, el("ui-tab", p))); });
  stripCount = props.length;
}

/** The address bar's site mark, the share chip and the banner. */
function drawWho(out: MutationRecord[]): void {
  const t = shown();
  const kind = securityOf(t?.url ?? "");
  if (kind !== siteKey) {
    siteKey = kind;
    const mark = siteMark(kind);
    out.push(...siteSlot.set(kind === "none" ? null : el("ui-badge", { icon: mark.icon, tone: mark.tone }, [text(w.t(mark.word))])));
  }
  const chip = chipOf(t, w, nameOf);
  const nextChip = chip === null ? null : JSON.stringify(chip);
  if (nextChip !== chipKey) {
    chipKey = nextChip;
    out.push(...chipSlot.set(chip === null ? null : el("ui-chip", { icon: chip.icon, tone: chip.tone, label: chip.text })));
  }
  const banner = bannerOf(t, w, nameOf);
  if ((banner?.key ?? null) === bannerKey) return;
  bannerKey = banner?.key ?? null;
  const id = t?.id ?? "";
  out.push(...bannerSlot.set(banner === null ? null : bannerNode(banner, w, { allow: () => { void share(id, "control"); }, stop: () => { void act("page.unshare", { tab: id }); } })));
}

/** The window, from the state. */
function draw(): void {
  const t = shown();
  const out: MutationRecord[] = [];
  if ((t?.id ?? null) !== shownId) {
    shownId = t?.id ?? null;
    pollSeq += 1; // a poll in flight answers for the tab that was shown
    s = { ...initial(), address: own(t) && !isNewTab(t) ? t.url : "" };
    // A new tab is shown: its address bar takes the focus. Never on a poll of the same tab.
    if (own(t) && isNewTab(t)) {
      const fresh = focusField(w);
      field = fresh.field;
      out.push(...fresh.records);
    }
  }
  // The engine's error page took over (or a page replaced the one the refusal stood over): the refusal is stale.
  // The bar keeps the address asked for, which names the error page when it has no address of its own.
  if (refusalStale(t, s)) s = { ...s, refused: null, address: s.editing || t?.loadError == null ? s.address : (s.refused?.url ?? s.address) };
  const person = t !== undefined && t.agent === null;
  const theirs = t !== undefined && t.agent !== null;
  // The plugin's error page has no stream to say `live`: the tab is still driven (Back, Reload, a new address).
  const live = drivable(t, s);
  const nav = navButtons(w, { canBack: person && live && s.history?.canGoBack === true, canForward: person && live && s.history?.canGoForward === true, canReload: person && (live || s.busy || t.loading), busy: s.busy || t?.loading === true });
  drawStrip(out);
  out.push(
    setProp(backBtn, "disabled", nav.back.disabled),
    setProp(forwardBtn, "disabled", nav.forward.disabled),
    setProp(reloadBtn, "disabled", nav.reload.disabled),
    setProp(reloadBtn, "icon", nav.reload.icon),
    setProp(reloadBtn, "label", nav.reload.label),
    setProp(moreBtn, "disabled", t === undefined),
    setProp(field, "disabled", theirs),
  );
  drawNote(out);
  if (theirs) out.push(setProp(field, "value", t.url));
  else if (!s.editing || s.asked !== null) out.push(setProp(field, "value", s.address));
  drawWho(out);
  out.push(...body.draw({ w, tab: t, problem: loadProblem(t, s), sites: recentSites(tabs?.tabs ?? [], seen, removed) }));
  send(...out);
}

/** Takes a fresh tab list: remembers where the tabs went, and draws. */
function setTabs(next: Tabs): void {
  if (viewing !== null && !next.tabs.some((t) => t.id === viewing)) viewing = null;
  const changed = !sameTabs(tabs, next);
  tabs = next;
  // The window always shows one tab: a person with none gets a new one (once, so a refusal does not loop).
  if (!next.tabs.some((t) => t.agent === null)) {
    if (!emptyHandled) {
      emptyHandled = true;
      void act("page.tab_new", {});
    }
  } else emptyHandled = false;
  seen = remember(seen, next.tabs);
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
    if (listFailing) {
      listFailing = false;
      s = failed(s, null);
      draw();
    }
  } catch (error) {
    const message = w.t("tabsFailed", { reason: messageOf(error) });
    if (s.error === message) return;
    listFailing = true;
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

/** Shows an agent's tab, or activates one of the person's. */
async function select(key: string): Promise<void> {
  const t = tabs?.tabs.find((x) => x.id === key);
  if (t === undefined) return;
  if (t.agent !== null) {
    viewing = key;
    draw();
    return;
  }
  viewing = null;
  if (tabs?.active === key) {
    draw();
    return;
  }
  await act("page.tab_activate", { tab: key });
}

/** Runs a call of the tab's; `opening`: the address it opens, whose refusal by the engine is a page that did not load. */
async function run(what: () => Promise<History | null>, opening?: string): Promise<void> {
  pollSeq += 1; // a poll in flight now would answer for the page as it was
  const mine = ++runSeq; // a newer call, or Stop, makes this one's answer late: it is dropped
  const over = errorPageOf(shown()); // the error page a refusal of `opening` stands over
  s = started(s, opening !== undefined);
  draw();
  try {
    const h = await what();
    if (mine !== runSeq) return;
    s = h === null ? finished(s) : moved(finished(s), h);
  } catch (error) {
    if (mine !== runSeq) return;
    s = opening === undefined ? finished(s, messageOf(error)) : openFailed(s, opening, messageOf(error), over);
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
  return run(async () => {
    await call("page.open", { url, ...tabArg() });
    await refresh();
    return own(shown()) ? openedHistory() : null;
  }, url);
}

/** Where the page went after an open that succeeded; a failed read (the engine swapping to its error page) is no notice: the poll catches up. */
async function openedHistory(): Promise<History | null> {
  try {
    return await call<History>("page.history", tabArg());
  } catch {
    return null;
  }
}

function go(action: "back" | "forward" | "reload" | "stop", args: Record<string, string> = tabArg()): Promise<void> {
  const t = shown();
  if (!own(t)) return Promise.resolve();
  if (action === "stop" && s.busy) {
    // The running call may queue for a long time behind the open: Stop ends the loading state now, and asks the engine in the background (its failure is ignored).
    runSeq += 1; pollSeq += 1;
    s = stopped(s, t.url);
    draw();
    void call("page.navigate", { action, ...args }).catch(() => undefined);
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
    if (same) return;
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
  const others = tabs?.tabs.filter((x) => x.agent === null && x.id !== key).length ?? 0;
  const close = () => { if (menuSlot.filled()) send(...menuSlot.set(null)); };
  send(...menuSlot.set(tabMenu({ w, tab: t, others, place, close, choose: (action) => { close(); void choose(t, action); } })));
}

async function choose(t: Tab, action: TabAction): Promise<void> {
  if (action === "reload") {
    await run(async () => {
      await call("page.navigate", { action: "reload", tab: t.id });
      return null;
    });
  } else if (action === "duplicate") await act("page.tab_duplicate", { tab: t.id });
  else if (action === "share") await openShare(t);
  else if (action === "unshare") await act("page.unshare", { tab: t.id });
  else if (action === "close") await act("page.tab_close", { tab: t.id });
  else {
    for (const other of tabs?.tabs ?? []) if (other.agent === null && other.id !== t.id) await act("page.tab_close", { tab: other.id });
    if (own(t) && tabs?.active !== t.id) await act("page.tab_activate", { tab: t.id });
  }
}

/** Reads the conversations the backend lists for the share dialog; a backend that lists none leaves the tabs' own. */
async function readNames(): Promise<string | null> {
  try {
    known = readCandidates(await call("page.conversations"));
    return null;
  } catch (error) {
    // Not listed: the dialog offers the conversations the tabs know, and says why it has no titles.
    const message = messageOf(error);
    return listFailure(message) === "denied" ? w.t("shNamesDenied") : w.t("shNamesFailed", { reason: message });
  }
}

function openShare(t: Tab): Promise<void> {
  return openShareDialog(t, {
    w,
    dialogSlot,
    readKnown: async () => { const problem = await readNames(); return { conversations: known, problem }; },
    tabs: () => tabs,
    nameOf,
    applyTabs,
    share: (params) => call("page.share", params),
  });
}

/** Shares the tab again at `level` (the upgrade to control), keeping each share's duration. */
async function share(id: string, level: "read" | "control"): Promise<void> {
  const t = tabs?.tabs.find((x) => x.id === id);
  if (t === undefined) return;
  for (const sh of t.shares) await act("page.share", { tab: id, conversation: sh.conversation, level, duration: sh.duration });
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

/**
 * A `browser:` link's arrival: the route's query asks for an address (it goes in the bar and opens
 * on the person's Enter) or an agent's page (its tab is shown). The query is cleared at once, so a
 * reload does not ask again.
 */
async function arrive(context: Record<string, unknown>): Promise<void> {
  const raw = typeof context.query === "object" && context.query !== null ? (context.query as Record<string, unknown>) : {};
  const query = Object.fromEntries(Object.entries(raw).filter((e): e is [string, string] => typeof e[1] === "string"));
  const ask = linkAsk(query);
  if (ask === null) return;
  navigate({ query: {}, replace: true });
  if (ask.kind === "open") {
    viewing = null;
    draw();
    s = offered(s, ask.url);
    draw();
    return;
  }
  await refresh();
  if (tabs?.tabs.some((t) => t.id === ask.conversation && t.agent !== null)) {
    viewing = ask.conversation;
    draw();
  } else {
    s = failed(s, w.t("noAgentPage"));
    draw();
  }
}

onContext((context) => arrive(context));

onEnvironmentChange(({ locale }, changed) => {
  if (!changed.includes("locale") || !root) return;
  w = words(locale);
  relabel();
});

onInit(async (context, init) => {
  w = words(init.locale);
  build();
  send(insert(ROOT_ID, 0, root));
  draw();
  watcher.start();
  await refresh();
  void readNames().then(() => { stripKey = ""; bannerKey = null; chipKey = null; draw(); });
  await arrive(context);
});
