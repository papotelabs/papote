// The bell wired to the connection (row 190): its first page when the connection is ready (and
// after each reconnect), each `notification` into the bell and then, per the person's settings
// (state/notificationPrefs.ts, rules in notificationRules.ts), a toast, a sound and a desktop
// notification; `notifications.read` and `notifications.dismissed` from any window;
// `notifications.settled` when a needs-you's card settles anywhere: its toast leaves and the entry
// is marked read (the person dealt with it). An entry opened (the bell, a toast, a desktop or pushed
// notification) leaves the bell, and so does every entry of a conversation once it is on screen.
// Views read `bell.state` and call the actions here; none of them sees the socket.

import type { NotificationParams } from "@bindings/NotificationParams";
import type { NotificationsDismissedParams } from "@bindings/NotificationsDismissedParams";
import type { NotificationsSettledParams } from "@bindings/NotificationsSettledParams";
import { createEffect, createRoot, createSignal, on, untrack } from "solid-js";
import { appInFront, checkAppFront, followAppFront, onPersonInput } from "./appFront";
import { createBell } from "./bell";
import { desktopText, entryHref } from "./bellLinks";
import { clearable, inClearScope, type ClearScope } from "./bellScope";
import { connection, messageOf, workspaces } from "./client";
import { checkDesktopPermission, onDesktopClick, requestAttention, showDesktop, withdrawDesktop } from "./desktopNotify";
import { dndEnd, followPrefsAcrossWindows, notificationPrefs } from "./notificationPrefs";
import { reactionTo, seenToDismiss, toastAfterDesktop } from "./notificationRules";
import { onPushClick, pushCovers, withdrawPushed } from "./pushBridge";
import type { PushClick } from "../push/message";
import { conversationParam, framedWorkspace, navigate } from "./router";
import { keepTab } from "./routes";
import { followShow } from "./showFollow";
import { parseShow } from "./showLink";
import { keepSoundsReady, sounds } from "./sounds";
import { toasts } from "./toasts";

export const bell = createBell(
  {
    list: (params) => connection.request("notifications.list", params),
    markRead: (ids) => connection.request("notifications.markRead", { ids }),
    markAllRead: (scope) => connection.request("notifications.markAllRead", scope),
    dismiss: (params) => connection.request("notifications.dismiss", params),
  },
  messageOf,
);

/** The bell's dropdown is open: the toasts step aside (their entries are all in it). */
export const [bellOpen, setBellOpen] = createSignal(false);

/** The time, every 30 s: what Do not disturb's end and the entries' "5 min ago" follow. */
const [clock, setClock] = createSignal(Date.now());
export const notificationClock = clock;

/** Until when Do not disturb holds now; null when off. Follows the clock and the settings. */
export const dndUntilNow = (): number | null => dndEnd(notificationPrefs, clock());

/**
 * How long Papote stays in front before the open conversation counts as seen. A desktop
 * notification's click is told before the window comes to the front (`activation` below): the app
 * waits for the page's ack (desktopNotify.ts). The wait still covers a focus heard first, from an app
 * built before the ack (which focuses by itself) or one whose ack came too late, and a window only
 * passed through on the way to another.
 */
export const SEEN_AFTER_FRONT_MS = 300;

/** Papote has stayed in front that long, or was in front when the notifications started. */
const [stayedFront, setStayedFront] = createSignal(false);

/**
 * A desktop notification was clicked and is bringing Papote to the front: `held` is the
 * conversation open then. Until the click is resolved, `held` is not on screen: the person came for
 * the notification, not for it, and a conversation-wide read would take its entries the bell has
 * not loaded too. Resolved when the open conversation changes (the click opened its own), when the
 * click opened the one held, on the person's own press in the window, or when Papote leaves the
 * front. A click whose tag is no longer known opens nothing: `held` waits for the person's press.
 */
const [activation, setActivation] = createSignal<{ held: string | null } | null>(null);

/**
 * A desktop notification's click, told before the window comes to the front (desktopNotify.ts).
 * The page is asked first (appFront.ts): left from a plugin's frame, Papote may still read as in
 * front, and the late news it left would end the hold just made.
 */
function notificationClicked(): void {
  checkAppFront();
  setActivation({ held: untrack(conversationParam) });
}

/**
 * The conversation on screen: the one open, while Papote is in front and has stayed there
 * `SEEN_AFTER_FRONT_MS`, unless a notification's click is bringing the person past it. Behind
 * another program it is not on screen, though its window may still show: the person is not looking
 * at it.
 */
function onScreen(): string | null {
  if (!appInFront() || !stayedFront()) return null;
  const id = conversationParam();
  return activation()?.held === id ? null : id;
}

function workspaceName(slug: string | undefined): string | null {
  if (slug === undefined) return null;
  return workspaces.list.find((w) => w.slug === slug)?.name ?? slug;
}

/**
 * Opens what the entry is about, removes it from the bell, and takes its toast away. In the
 * workspace whose panel the page holds (a tab, or a Settings page framed on it), in place: its bare
 * address would show the first tab. A plugin's notification follows its link as its button does:
 * its route (`navigate` keeps the open conversation within the workspace), or its `show:` link,
 * whose anchor is rung.
 */
export function openEntry(n: NotificationParams, href: string | null = entryHref(n)): void {
  openPlace(href);
  void bell.dismiss([n.id]);
  toasts.dismissEntry(n.id);
}

/** The x on a bell entry: removes it alone, its toast too, and opens nothing. */
export function dismissEntry(n: Pick<NotificationParams, "id">): void {
  void bell.dismiss([n.id]);
  toasts.dismissEntry(n.id);
}

/**
 * Delete all, as the bell's workspace picker says: its entries leave the bell at once, their toasts
 * too; the server's `notifications.dismissed` takes the rest out of the system's centre.
 */
export function deleteAll(scope: ClearScope): void {
  if (!clearable(bell.state, scope)) return;
  for (const e of bell.state.entries) if (inClearScope(scope, e)) toasts.dismissEntry(e.id);
  void bell.dismissAll(scope);
}

/** Goes where an entry leads: its `show:` link, whose anchor is rung, or its route, kept in the workspace's panel. */
function openPlace(href: string | null): void {
  const show = href === null ? null : parseShow(href);
  if (show !== null) followShow(show);
  else if (href !== null) navigate(keepTab(href, window.location, framedWorkspace()));
}

/** Entries opened from a pushed notification before the connection was ready: removed once it is. */
let dismissWhenReady: string[] = [];

/**
 * A click on a pushed notification, told by the service worker (pushBridge.ts): as a desktop
 * notification's click, the conversation open is held while the window comes in front, then the
 * entry opens as from the bell (its place, removed from the bell, its toast gone). A page still
 * connecting removes it once ready. A test's click (no entry) only goes to its place.
 */
function openPushed(click: PushClick): void {
  notificationClicked();
  openPlace(click.href);
  // It opened the conversation held (open when clicked): the person came for it, so it is seen.
  const held = untrack(activation)?.held ?? null;
  if (held !== null && new URLSearchParams(click.href.split("?")[1] ?? "").get("c") === held) setActivation(null);
  if (click.id === null) return;
  toasts.dismissEntry(click.id);
  if (connection.isReady()) void bell.dismiss([click.id]);
  else dismissWhenReady.push(click.id);
}

/** What one new entry does beyond the bell; `front`: Papote is in front, as asked when it came. */
function raise(n: NotificationParams, front: boolean): void {
  const prefs = notificationPrefs;
  // Not on screen (Papote behind, or only just in front), an entry about the open conversation
  // reacts as any other and stays. On screen, it leaves the bell at once (the bell skips one the
  // effect below already removed).
  const r = untrack(() => reactionTo(n, prefs, { now: Date.now(), front, onScreen: onScreen() }));
  if (r.dismiss) void bell.dismiss([n.id]);
  // Behind another program and the entry reacts: the taskbar button stays lit until the window opens.
  if (!front && (r.toast || r.sound !== null || r.desktop)) requestAttention();
  if (r.sound) sounds.play(r.sound, prefs.volume);
  // The desktop notification first: one the system took stands for the toast (toastAfterDesktop).
  // With push on for this device, the push shows it (the server applies the same rules): the page
  // shows none of its own, and the entry counts as shown.
  const desktopShown = r.desktop && (pushCovers() || showEntryOnDesktop(n));
  if (toastAfterDesktop(r, desktopShown)) toasts.pushBell(n, r.toastMs);
}

/** Hands the entry to the system's notifications; answers whether it took it. */
function showEntryOnDesktop(n: NotificationParams): boolean {
  const text = desktopText(n, notificationPrefs.showText, workspaceName(n.workspace));
  return showDesktop({
    ...text,
    tag: n.id,
    onClick: () => {
      openEntry(n);
      // About the conversation held (open when clicked): the person came for it, so it is seen.
      if (n.conversation !== undefined && n.conversation === untrack(activation)?.held) setActivation(null);
    },
  });
}

/**
 * Needs-you entries whose card settled, here or in another window, or stopped: the bell shows how,
 * their toasts leave, and they are marked read, for the person dealt with them. Every window sends
 * the mark; the server answers the later ones with nothing changed.
 */
function settle(settled: NotificationsSettledParams): void {
  bell.applySettled(settled);
  for (const id of settled.ids) toasts.dismissEntry(id);
  void bell.markRead(settled.ids);
}

let started = false;

/** Starts the bell, the toasts' clock and what they follow; once, from main.tsx. */
export function startNotifications(): void {
  if (started) return;
  started = true;
  followAppFront();
  onDesktopClick(notificationClicked);
  onPushClick(openPushed);
  onPersonInput(() => { setActivation(null); });
  followPrefsAcrossWindows();
  keepSoundsReady();
  void checkDesktopPermission();
  connection.onReady(() => {
    void bell.load();
    const ids = dismissWhenReady;
    dismissWhenReady = [];
    if (ids.length > 0) void bell.dismiss(ids);
  });
  connection.onNotification((n) => {
    // Asked now, not as last heard: with the focus in a frame the window hears no blur
    // (appFront.ts). Before the bell takes the entry, so one that comes while the person is away
    // is not read as seen.
    const front = checkAppFront();
    bell.receive(n);
    raise(n, front);
  });
  // Every window hears the server's read, whoever marked: by id, or by scope (the ids are those it
  // resolved), so the desktop notifications of what was read leave the system's centre too.
  connection.onNotificationsRead((read) => {
    bell.applyRead(read);
    withdrawDesktop(read.ids);
    withdrawPushed(read.ids);
  });
  // And its removals, whoever removed: their toasts, desktop and pushed notifications go with them.
  connection.onNotificationsDismissed(applyDismissed);
  connection.onNotificationsSettled(settle);
  setInterval(() => setClock(Date.now()), 30_000);
  createRoot(() => {
    // A finished turn's 6 s count only while Papote is in front.
    createEffect(() => { toasts.setAway(!appInFront()); });
    // In front at the start, Papote is looked at; coming in front later counts once it has stayed
    // `SEEN_AFTER_FRONT_MS`, and leaving ends it at once.
    setStayedFront(checkAppFront());
    let stay: ReturnType<typeof setTimeout> | undefined;
    createEffect(() => {
      const front = appInFront();
      clearTimeout(stay);
      if (!front) {
        setStayedFront(false);
        setActivation(null);
      } else if (!untrack(stayedFront)) stay = setTimeout(() => setStayedFront(true), SEEN_AFTER_FRONT_MS);
    });
    // Another conversation open: the click that was bringing the person in front is resolved.
    createEffect(on(conversationParam, () => { setActivation(null); }, { defer: true }));
    // The conversation seen, by whatever route it came on screen (the bell, the list, a toast, a
    // link, Papote coming in front again): its toasts go and its entries leave the bell, read or
    // not. On arrival (and again after a reconnect) one conversation-wide removal takes them all on
    // the server, the entries the bell has not loaded (past its newest page) too; the entries the
    // bell brings in later (a page on its way, one arriving) are removed by id.
    let seen: string | null = null;
    let wholeSent = false;
    let asked = new Set<string>();
    createEffect(() => {
      // Asked now, not as last heard (appFront.ts), each time this decides: what comes while the
      // person is away (a pushed entry, a page of the list, a reconnect) stays. Asked before
      // `onScreen` is read, so the answer is the one this run follows.
      untrack(checkAppFront);
      const id = onScreen();
      const ready = connection.isReady();
      if (id !== seen) {
        seen = id;
        wholeSent = false;
        asked = new Set();
      }
      if (!ready) wholeSent = false;
      const ids = seenToDismiss(bell.state.entries, id, asked);
      const whole = id !== null && ready && !wholeSent;
      if (ids.length === 0 && !whole) return;
      untrack(() => {
        for (const e of ids) {
          asked.add(e);
          toasts.dismissEntry(e);
        }
        if (whole) {
          wholeSent = true;
          void bell.dismissConversation(id);
        } else void bell.dismiss(ids);
      });
    });
  });
}

/** `notifications.dismissed`, from this window or another: out of the bell, the toasts and the system's centre. */
function applyDismissed(dismissed: NotificationsDismissedParams): void {
  bell.applyDismissed(dismissed);
  for (const id of dismissed.ids) toasts.dismissEntry(id);
  withdrawDesktop(dismissed.ids);
  withdrawPushed(dismissed.ids);
}
