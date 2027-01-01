// The Terminal tab (`shell.tab` `terminal`, wiki: Terminal plugin, The Terminal tab; build step
// 17): the strip of sessions, a + menu of the shells (`plusmenu.ts`: the detected ones, the person's
// custom ones, and Custom profiles…, whose dialog is `profiles.ts`), and one `ui-terminal` for the
// session shown, which is in the address (`/w/<ws>/terminal?session=<id>`). Closing a session
// where a program runs asks first. `?new=<token>` (the command New terminal) starts a session of the
// default profile and puts its id in the address instead, so a reload does not start another.
// A strip tab's menu (`terminal.tab`, step 18) holds Rename, Reset name (a session with a name of
// its own), Duplicate, Move left, Move right and Close; the rename is a field in the tab itself, by
// double-click, F2 or the menu. The strip's order is the backend's layout (`layout`, `order`):
// a drag, Ctrl+Shift+← → or a Move item changes it, a Duplicate goes right after its original,
// any other new session of the person's after the placed tabs. A tab the layout keeps whose session
// the core lost (a server restart) starts again by itself, once, in its place; refused, it is shown
// ended, with Restart and Close (`restore.ts`, `ended.ts`). A session whose program exited keeps its
// last screen, with Restart and Close above it (`closeOnExit`: or closes). The empty state is
// `empty.ts`. An agent's session (step 20b) has a `bot` icon and a header above the
// screen (`agentbar.ts`); it stays at the end until the person moves it (decision 23, `order.ts`).
// The inline rename is `renaming.ts`.
//
// The tab acts for the person (`actsForPerson` in the manifest): its calls go to the backend,
// which asks the core's `terminal.*`. The bytes never pass through here: the widget reads them
// from the core. Bundled into dist/views/tab.js.

import {
  ROOT_ID, announce, call, command, el, insert, navigate, onContext, onDispose, onInit, onViewEvent, poller, remove, send, setProp, setText, text,
  type ElementNode, type MutationRecord,
} from "@papote/plugin/view";
import {
  closeQuestion, createdOf, defaultProfile, iconOf, lookOf, nameOf, pick, profilesOf, reasonOf, sessionAsked, sessionsOf, tabLabel,
  type Profile, type Session,
} from "./model.ts";
import { AgentBar, agentMark } from "./agentbar.ts";
import { closeOnExitOf, closingOnExit, type CloseOnExit } from "./closeonexit.ts";
import { CloseDialog } from "./dialog.ts";
import { emptyState } from "./empty.ts";
import { ExitLine, restoredPanel, type EndedActions } from "./ended.ts";
import { PlusMenu } from "./plusmenu.ts";
import { ProfilesDialog } from "./profiles.ts";
import { afterMove, moveTo, placeAfter, sameOrder, settle, step } from "./order.ts";
import { Renaming } from "./renaming.ts";
import { newAsked, oneAtATime } from "./serial.ts";
import { afterRemoving, closeEach, layoutTabs, restartable, restoredOf, reviveEach, type LayoutTab } from "./restore.ts";
import { strings, type Strings } from "./strings.ts";
import { Strip } from "./strip.ts";

/**
 * How often the sessions are listed again while the tab is shown, as a safety net: the core's
 * `terminal.sessions_changed`, relayed as the view event `sessions`, lists them at once when one
 * starts, ends or closes. A title or a folder that moved on its own is picked up here.
 */
const POLL_MS = 30000;

let words: Strings = strings("en");
let profiles: Profile[] = [];
/** The sessions listed, in the strip's order. */
let sessions: Session[] = [];
/**
 * The placed tabs' order, session ids left to right: the layout's at first, then this view's. An
 * agent's session it does not name is unplaced, at the end of the strip (decision 23).
 */
let order: string[] = [];
/** The session shown; `null` with none. */
let shown: string | null = null;
/** The session the address asks for. */
let asked: string | null = null;
let look: Record<string, number | string | boolean> = {};
let closeRule: CloseOnExit = "never";
let listed = false;
/** The last listing failed: whether a program runs is not known, so closing asks. */
let stale = false;
/** The screen drawn was drawn after the first listing (not the "Reading…" state). */
let screenListed = false;
/** The tree is drawn (after `init`): before it, a context or a visibility change waits for `init`. */
let ready = false, creating = false;
/** The layout's tabs as read at the start, until the first listing tells which are restored. */
let remembered: LayoutTab[] | null = null;
/** Tabs whose session ended with a server restart and whose restart was refused: shown ended until restarted or closed. */
let restored: Session[] = [];
/** The session started again in the place of each tab a server restart ended, by the old session's id. */
let revived = new Map<string, string>();
/** Lists the sessions every POLL_MS while the tab is shown (and again as soon as it is shown), once ready. */
const poll = poller<void>({ read: () => refresh(), onAnswer: () => undefined, everyMs: POLL_MS, readOnStart: false });
/** The terminal drawn last, until it first attached: it then takes the focus. */
let focusOnReady: ElementNode<"ui-terminal"> | null = null;

let strip: Strip;
let page: ElementNode<"ui-stack">;
const renaming = new Renaming({
  sessions: () => sessions, profiles: () => profiles, words: () => words, strip: () => strip, showError, refresh,
});
let plus: PlusMenu, profilesDialog: ProfilesDialog;
let errorText: ReturnType<typeof text>;
let bar: ElementNode<"ui-row">;
let body: ElementNode<"ui-stack">;
let screen: ElementNode<"ui-terminal" | "ui-empty">;
/** Above the screen: the line of a session whose program exited, else nothing. */
let exitLine: ExitLine;
/** Above the screen: the header of an agent's session, else nothing. */
let agentBar: AgentBar;
let dialog: CloseDialog;

/** The strip's ids as it stands, unplaced agents' tabs included. */
const stripIds = (): string[] => sessions.map((s) => s.id);

/** The tab's tree, in the view's words: the bar (strip, +, its menu), a line for errors, the agent header, the exit line, the screen, the close dialog. */
function build(): ElementNode<"ui-stack"> {
  strip = new Strip(words.t("strip"), {
    select: (key) => { choose(key); },
    close: (key) => { void askClose(key); },
    edit: (key) => { renaming.start(key); },
    rename: (key, value) => { void renaming.finish(key, value); },
    cancel: (key) => { renaming.cancel(key); },
    reorder: (key, to) => { reorder(moveTo(stripIds(), key, to), key); },
  });
  plus = new PlusMenu(words, { start: (id) => { void create(id); }, manage: () => { void profilesDialog.show(); } });
  profilesDialog = new ProfilesDialog(words, () => { void loadProfiles(); });
  errorText = text("");
  bar = el("ui-row", { gap: 1, align: "center" }, [strip.node, plus.button, plus.menu]);
  screen = emptyState(false, profiles, words, () => undefined);
  body = el("ui-stack", {}, [screen]);
  exitLine = new ExitLine();
  agentBar = new AgentBar();
  dialog = new CloseDialog(words, (id) => { void close(id); });
  const errors = el("ui-stack", { padInline: 2, padBlock: 1 }, [el("ui-text", { tone: "danger", size: "small" }, [errorText])]);
  page = el("ui-stack", { gap: 0 }, [bar, errors, agentBar.node, exitLine.node, body, dialog.node, profilesDialog.node]);
  return page;
}

function showError(message: string): void {
  send(setText(errorText, message));
}

/**
 * Draws the strip and the screen from the state. `listedNow`: the sessions were just listed, so an
 * address naming none of them is corrected; otherwise only an address naming no session is.
 */
function draw(listedNow = false): void {
  const next = pick(sessions, asked, shown);
  const out: MutationRecord[] = strip.records(sessions.map((s) => ({
    key: s.id, label: tabLabel(s, profiles, words), icon: iconOf(s, profiles), mark: agentMark(s, words), current: s.id === next, named: s.name !== null,
    ended: s.state === "ended", restartable: restartable(s), restored: s.restored,
  })));
  if (next !== shown || !screenListed) out.push(...screenRecords(next));
  shown = next;
  screenListed = listed;
  const current = sessions.find((s) => s.id === next);
  out.push(...agentBar.records(current, words), ...exitLine.records(current, profiles, words, endedActions));
  send(...out);
  // The address names the session shown; replaced, so Back does not walk through automatic choices.
  if (ready && next !== null && next !== asked && (asked === null || listedNow)) {
    asked = next;
    navigate({ query: { session: next }, replace: true });
  }
}

/** Replaces the screen: the terminal of `id`, or the empty state. */
function screenRecords(id: string | null): MutationRecord[] {
  const out: MutationRecord[] = [remove(body, 0)];
  const session = sessions.find((s) => s.id === id);
  if (session?.restored) {
    screen = restoredPanel(session, profiles, words, endedActions(session.id));
  } else if (session) {
    const name = nameOf(session, profiles);
    const term = el("ui-terminal", { ...look, session: session.id, label: words.t("screen", { name }), autoFocus: true }, [], {
      // `autoFocus` alone does not take when the node comes into a live view (seen 2026-12-05):
      // the focus is asked again once, when the widget first attached.
      ready: () => {
        if (focusOnReady !== term) return;
        focusOnReady = null;
        command(term, "focus");
      },
      exit: () => { void refresh(); },
      state: (e) => { if (e.phase === "ended") void refresh(); },
    });
    focusOnReady = term;
    screen = term;
  } else {
    screen = emptyState(listed, profiles, words, (profile) => { void create(profile); });
  }
  out.push(insert(body, 0, screen));
  return out;
}

/** The Restart and Close of an ended tab's panel or line. */
function endedActions(id: string): EndedActions {
  return { restart: () => { void restart(id); }, close: () => { void askClose(id); } };
}

/** Sessions whose close is under way: a listing meanwhile does not close them again (`closeOnExit`). */
const closing = new Set<string>();

/** Lists the sessions again, one listing at a time (`oneAtATime`): a call meanwhile waits for one more. */
function refresh(): Promise<void> {
  return listInTurn();
}
const listInTurn = oneAtATime(listOnce);

/** One listing; a failure keeps the strip as it was and says why. */
async function listOnce(again: () => void): Promise<void> {
  let list: Session[] | null;
  stale = true;
  try {
    list = sessionsOf(await call("list_sessions", {}));
  } catch (e) {
    showError(words.t("failed.list", { reason: reasonOf(e) }));
    return;
  }
  if (list === null) return showError(words.t("failed.list", { reason: words.t("otherAnswer") }));
  showError("");
  stale = false;
  // The first listing tells which tabs of the layout lost their session (a server restart): each
  // starts again in its place, once, and the sessions are listed anew. A refused one stays, ended.
  const lost = remembered === null ? [] : restoredOf(remembered, list);
  remembered = null;
  if (lost.length > 0) {
    const { refused, ...next } = await reviveEach(lost, order, call);
    ({ made: revived, left: restored, order } = next);
    if (asked !== null) asked = revived.get(asked) ?? asked;
    await listOnce(again);
    if (refused && listed) showError(words.t("failed.restart", { name: nameOf(refused.session, profiles), reason: refused.error === null ? words.t("otherAnswer") : reasonOf(refused.error) }));
    return;
  }
  setSessions(list);
  listed = true;
  draw(true);
  // `closeOnExit`: an ended session of the person's closes as Close does, whenever it is found.
  // Listed again by the loop of `refresh`, not from inside this listing.
  const exited = closingOnExit(sessions, closeRule);
  if (exited.length && (await closeTabs(exited, words.t("announce.closedEnded"), false))) again();
}

/**
 * Takes the core's `list`, with the restored tabs, in the strip's order: a new session of the
 * person's goes after the placed tabs, an unplaced agent's at the end, a gone one drops out.
 */
function setSessions(list: readonly Session[]): void {
  const live = new Set(list.map((s) => s.id));
  ({ sessions, order } = settle([...list, ...restored.filter((r) => !live.has(r.id))], order));
}

/** Reads the layout once, at the start: the strip's order and the tabs to restore. A failure leaves the core's order. */
async function loadOrder(): Promise<void> {
  try {
    remembered = layoutTabs(await call("layout", {})) ?? [];
    order = remembered.map((t) => t.session);
  } catch (e) {
    console.warn(`terminal: the order of the tabs could not be read: ${reasonOf(e)}`);
  }
}

/**
 * The strip takes `next` (its ids after a drag, a key or a Move item), says where `moved` went, and
 * the layout keeps it: `moved` is placed from now on, an agent's too (decision 23).
 */
function reorder(next: string[], moved: string): void {
  if (sameOrder(next, stripIds())) return;
  order = afterMove(next, order, moved);
  setSessions(sessions);
  draw();
  const session = sessions.find((s) => s.id === moved);
  if (session) announce(words.t("announce.moved", { name: nameOf(session, profiles), at: stripIds().indexOf(moved) + 1, count: sessions.length }));
  void keepOrder();
}

/** Sends the strip's order to the layout; a failure says so and the strip keeps it until a reload. */
async function keepOrder(): Promise<void> {
  try {
    await call("order", { sessions: order });
  } catch (e) {
    showError(words.t("failed.order", { reason: reasonOf(e) }));
  }
}

async function loadProfiles(): Promise<void> {
  try {
    const list = profilesOf(await call("list_profiles", {}));
    if (list === null) return showError(words.t("failed.profiles", { reason: words.t("otherAnswer") }));
    profiles = list;
  } catch (e) {
    return showError(words.t("failed.profiles", { reason: reasonOf(e) }));
  }
  plus.set(profiles);
  // A custom profile's new name or icon shows on its tabs at once.
  if (listed) draw();
}

async function loadLook(): Promise<void> {
  try {
    setLook(await call("look", {}));
  } catch (e) {
    // The widget's own defaults stand in; nothing the person must act on.
    console.warn(`terminal: the look could not be read: ${reasonOf(e)}`);
  }
}

/** Takes new widget props: the terminal shown gets them, a prop no longer set goes back to its default. */
function setLook(value: unknown): void {
  const next = lookOf(value);
  closeRule = closeOnExitOf(value);
  const keys = new Set([...Object.keys(look), ...Object.keys(next)]);
  look = next;
  if (screen.tag !== "ui-terminal") return;
  const term = screen as ElementNode<"ui-terminal">;
  send(...[...keys].map((k) => setProp(term, k as "fontSize", (next[k] ?? null) as number | null)));
}

/** Where a new session starts and goes: `cwd` its folder, `after` the tab it is placed just after. */
interface Start {
  replace?: boolean;
  cwd?: string | null;
  after?: string;
}

/**
 * Starts a session of `profile` as the person, shows it and puts it in the address. It goes at the
 * end of the strip, or right after `after` (Duplicate), and the layout keeps that place.
 */
async function create(profile: string, start: Start = {}): Promise<string | null> {
  if (creating) return null;
  creating = true;
  plus.close();
  try {
    const id = createdOf(await call("create", start.cwd ? { profile, cwd: start.cwd } : { profile }));
    if (id === null) {
      showError(words.t("failed.create", { reason: words.t("otherAnswer") }));
      return null;
    }
    // Placed before the listing, so the strip never shows it at the end first.
    const placed = start.after === undefined ? null : placeAfter(order, id, start.after);
    if (placed) order = placed;
    asked = id;
    navigate({ query: { session: id }, replace: start.replace === true });
    await refresh();
    if (placed) void keepOrder();
    const made = sessions.find((s) => s.id === id);
    if (made) announce(words.t("announce.created", { name: nameOf(made, profiles) }));
    return id;
  } catch (e) {
    showError(words.t("failed.create", { reason: reasonOf(e) }));
    return null;
  } finally {
    creating = false;
  }
}

/** The person picked a tab. */
function choose(id: string): void {
  if (id === shown) return;
  asked = id;
  navigate({ query: { session: id } });
  draw();
}

/** The ✕ of a tab: closes at once at an idle prompt, asks first while a program runs or when that is not known. */
async function askClose(id: string): Promise<void> {
  // Busy is asked now: the list may be seconds old. When that listing fails, busy is not known: it asks.
  await refresh();
  const session = sessions.find((s) => s.id === id);
  if (!session) return;
  const question = closeQuestion(stale ? { ...session, busy: null } : session, profiles, words);
  if (!question) return close(id);
  dialog.ask(id, question, words.t("close.agent"));
}

async function close(id: string): Promise<void> {
  const session = sessions.find((s) => s.id === id);
  await closeTabs([id], words.t("announce.closed", { name: session ? nameOf(session, profiles) : id }));
}

/**
 * Closes the tabs of `ids`: a restored one is dropped from the layout (`forget`, no core session),
 * any other closed in the core. Those that failed stay, and the error line says why. A tab whose
 * close is already under way is skipped. Lists again after (`relist`); answers whether any went.
 */
async function closeTabs(ids: readonly string[], said: string, relist = true): Promise<boolean> {
  const before = sessions;
  const mine = ids.filter((id) => !closing.has(id));
  for (const id of mine) closing.add(id);
  let closed: Awaited<ReturnType<typeof closeEach>>;
  try {
    closed = await closeEach(mine, new Set(restored.map((r) => r.id)), call);
  } finally {
    for (const id of mine) closing.delete(id);
  }
  const { gone, failed } = closed;
  for (const { id, error } of failed) {
    const session = before.find((s) => s.id === id);
    showError(words.t("failed.close", { name: session ? nameOf(session, profiles) : id, reason: reasonOf(error) }));
  }
  restored = restored.filter((r) => !gone.has(r.id));
  if (gone.size === 0) return false;
  // Gone from the list at once: the address moves before the list is read again, and the moved
  // address must not find a closed session still listed (it would be put back in the address).
  sessions = sessions.filter((s) => !gone.has(s.id));
  if (shown !== null && gone.has(shown)) {
    // The neighbour takes its place in the address, replaced: Back does not lead to a closed session.
    asked = afterRemoving(before, gone, shown);
    navigate({ query: asked === null ? {} : { session: asked }, replace: true });
  }
  announce(said);
  if (relist) await refresh();
  return true;
}

/**
 * Restart: a new session with the profile, folder and name of the ended tab `id`, in its place,
 * shown. A session the core still holds (its program exited) is closed after; a restored tab is
 * already replaced in the layout by the backend.
 */
async function restart(id: string): Promise<void> {
  const session = sessions.find((s) => s.id === id);
  if (!session || creating) return;
  creating = true;
  const name = nameOf(session, profiles);
  try {
    const made = createdOf(await call("restart", { session: id }));
    if (made === null) return showError(words.t("failed.restart", { name, reason: words.t("otherAnswer") }));
    order = order.map((k) => (k === id ? made : k));
    restored = restored.filter((r) => r.id !== id);
    // The old session still counts toward `maxSessions` until it is closed: a failure is said.
    let unclosed: unknown = null;
    if (!session.restored) await call("close", { session: id }).catch((e: unknown) => { unclosed = e ?? "unknown"; });
    sessions = sessions.filter((s) => s.id !== id);
    asked = made;
    navigate({ query: { session: made }, replace: true });
    showError("");
    await refresh();
    if (unclosed !== null) showError(words.t("failed.close", { name, reason: reasonOf(unclosed) }));
    announce(words.t("announce.restarted", { name }));
  } catch (e) {
    showError(words.t("failed.restart", { name, reason: reasonOf(e) }));
  } finally {
    creating = false;
  }
}

/** Reads the address: the session it asks for, and `new=<token>`. */
async function follow(context: Record<string, unknown>): Promise<void> {
  if (!ready) return;
  const query = (typeof context.query === "object" && context.query !== null ? context.query : {}) as Record<string, unknown>;
  if (typeof query.new === "string") {
    const first = await newAsked(query.new, call) ? defaultProfile(profiles) : null;
    // `new=` leaves the address whatever comes of it, so a reload starts nothing: replaced by
    // the new session, or dropped (the strip then shows the first, or the empty state).
    const made = first ? await create(first.id, { replace: true }) : null;
    if (made === null) {
      asked = null;
      navigate({ query: {}, replace: true });
      draw();
    }
    return;
  }
  const named = sessionAsked(context);
  // An address naming a session a server restart ended leads to the one started again in its place.
  asked = named === null ? null : revived.get(named) ?? named;
  if (asked !== named && asked !== null) navigate({ query: { session: asked }, replace: true });
  // A session not listed yet (just created, or an agent's) is listed before it is shown.
  if (asked !== null && !sessions.some((s) => s.id === asked)) await refresh();
  else if (listed) draw();
}

onViewEvent("look", (data) => { setLook(data); });
// The core says a session started, ended or closed (the backend relays its push): list again now.
onViewEvent("sessions", () => { if (ready) poll.refresh(); });
// An item of the strip tab's menu (`terminal.tab`), relayed by the backend's `menu.run`.
onViewEvent("action", (data) => {
  const { action, session } = (typeof data === "object" && data !== null ? data : {}) as Record<string, unknown>;
  if (!ready || typeof session !== "string") return;
  if (action === "rename") renaming.start(session);
  else if (action === "reset") void renaming.finish(session, null);
  else if (action === "close") void askClose(session);
  else if (action === "move-left" || action === "move-right") reorder(step(stripIds(), session, action === "move-left" ? -1 : 1), session);
  else if (action === "duplicate") duplicate(session);
  else if (action === "restart") void restart(session);
  // Close all ended: every ended tab, restored or exited, an agent's too (its ✕ would not ask either).
  else if (action === "close-ended") void closeTabs(sessions.filter((s) => s.state === "ended").map((s) => s.id), words.t("announce.closedEnded"));
});

/** Duplicate: a new session of the same profile in the same folder, right after the original, shown. */
function duplicate(id: string): void {
  const session = sessions.find((s) => s.id === id);
  // A session of the person's. Of an unplaced agent's tab, it goes after the placed tabs: placing it
  // right after would place the agent's tab, which only the person's move does (decision 23).
  if (session) void create(session.profile, order.includes(id) ? { cwd: session.cwd, after: id } : { cwd: session.cwd });
}
onContext((context) => follow(context));
onDispose(() => { poll.stop(); });

onInit(async (context, init) => {
  words = strings(init.locale);
  send(insert(ROOT_ID, 0, build()));
  await Promise.all([loadProfiles(), loadLook(), loadOrder(), profilesDialog.restore()]); // the dialog as it was left (profiles.ts)
  // The address is read before the first drawing, so it is the session shown first.
  asked = sessionAsked(context);
  await refresh();
  ready = true;
  await follow(context);
  poll.start();
});
