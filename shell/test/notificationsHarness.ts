// The bell wired to a fake connection (state/notifications.ts), shared by notifications.test.ts and
// notificationsClick.test.ts: the bell as a store that logs what it is asked, the connection's
// listeners, the window's front and open conversation as signals, the toasts, desktop
// notifications and sounds recorded. Imported first, before notifications.ts is.

import type { NotificationParams } from "@bindings/NotificationParams";
import { afterAll, beforeAll, beforeEach, vi } from "vitest";

const h = vi.hoisted(() => ({
  ready: [] as (() => void)[],
  pushed: [] as ((n: unknown) => void)[],
  settled: [] as ((s: unknown) => void)[],
  read: [] as ((r: unknown) => void)[],
  removed: [] as ((d: unknown) => void)[],
  log: [] as string[],
  /** What the bell removed, so it is not sent twice (the bell's own rule). */
  gone: new Set<string>(),
  /** The entries whose toast was taken away. */
  dismissed: [] as string[],
  navigated: [] as string[],
  shown: [] as { route: string; anchor: string | null }[],
  desktop: [] as { tag: string; onClick: () => void }[],
  withdrawn: [] as string[],
  /** How many times the taskbar button was asked to stay lit. */
  attention: { count: 0 },
  sounds: [] as string[],
  /** What a click on any desktop notification tells first (`onDesktopClick`). */
  clicked: [] as (() => void)[],
  /** The person's own press in the window (`onPersonInput`). */
  input: [] as (() => void)[],
  /**
   * Whether Papote's window is in front now, as the page answers when asked (`checkAppFront`).
   * Set alone, it is a change the window has not heard: `signals.front` still says the old one.
   */
  frontNow: true,
  signals: null as null | {
    isReady: () => boolean; setReady: (v: boolean) => void;
    /** The conversation open in the window (the address's `c`). */
    onScreen: () => string | null; setOnScreen: (v: string | null) => void;
    /** Papote's window is in front, as last heard or asked (`appInFront`). */
    front: () => boolean;
    /** What asking the page does: the signal takes the answer. */
    hear: (v: boolean) => void;
    /** The window comes in front or leaves, and hears it (a `focus`, a `blur`). */
    setFront: (v: boolean) => void;
    setEntries: (e: NotificationParams[]) => void;
  },
}));

vi.mock("../src/state/bell", async () => {
  const { createStore } = await import("solid-js/store");
  const { createSignal } = await import("solid-js");
  const [state, setState] = createStore<{ entries: NotificationParams[] }>({ entries: [] });
  const [isReady, setReady] = createSignal(true);
  const [onScreen, setOnScreen] = createSignal<string | null>(null);
  const [front, hear] = createSignal(true);
  h.signals = {
    isReady, setReady, onScreen, setOnScreen, front, hear,
    setFront: (v) => { h.frontNow = v; hear(v); },
    setEntries: (e) => { setState("entries", e); },
  };
  return {
    createBell: () => ({
      state,
      load: () => { h.log.push("load"); return Promise.resolve(); },
      // As the bell: the entry is in the list before anything else hears of it; one removed is not.
      receive: (n: NotificationParams) => {
        h.log.push(`receive ${n.id}`);
        if (h.gone.has(n.id)) return;
        setState("entries", (list) => [n, ...list.filter((e) => e.id !== n.id)]);
      },
      applyRead: () => { h.log.push("applyRead"); },
      applySettled: (s: { ids: string[] }) => { h.log.push(`settled ${s.ids.join(",")}`); },
      applyDismissed: (d: { ids: string[] }) => { h.log.push(`applyDismissed ${d.ids.join(",")}`); },
      // As the bell: shown read at once, and an entry it holds already read is not sent again.
      markRead: (ids: string[]) => {
        const send = ids.filter((id) => !state.entries.some((e) => e.id === id && e.read));
        if (send.length > 0) h.log.push(`markRead ${send.join(",")}`);
        setState("entries", (e) => send.includes(e.id), "read", true);
        return Promise.resolve();
      },
      // As the bell: taken out at once, and one already removed is not sent again.
      dismiss: (ids: string[]) => {
        const send = ids.filter((id) => !h.gone.has(id));
        if (send.length > 0) h.log.push(`dismiss ${send.join(",")}`);
        for (const id of send) h.gone.add(id);
        setState("entries", (list) => list.filter((e) => !send.includes(e.id)));
        return Promise.resolve();
      },
      dismissConversation: (id: string) => {
        h.log.push(`dismissConversation ${id}`);
        setState("entries", (list) => list.filter((e) => e.conversation !== id));
        return Promise.resolve();
      },
    }),
  };
});
vi.mock("../src/state/client", () => ({
  connection: {
    request: () => Promise.resolve(null),
    isReady: () => h.signals?.isReady() ?? true,
    onReady: (fn: () => void) => { h.ready.push(fn); return () => undefined; },
    onNotification: (fn: (n: unknown) => void) => { h.pushed.push(fn); return () => undefined; },
    onNotificationsRead: (fn: (r: unknown) => void) => { h.read.push(fn); return () => undefined; },
    onNotificationsDismissed: (fn: (d: unknown) => void) => { h.removed.push(fn); return () => undefined; },
    onNotificationsSettled: (fn: (s: unknown) => void) => { h.settled.push(fn); return () => undefined; },
  },
  messageOf: (e: unknown) => String(e),
  workspaces: { list: [] },
}));
vi.mock("../src/state/appFront", () => ({
  appInFront: () => h.signals?.front() ?? true,
  checkAppFront: () => {
    h.signals?.hear(h.frontNow);
    return h.frontNow;
  },
  appVisible: () => true,
  followAppFront: () => undefined,
  onPersonInput: (fn: () => void) => { h.input.push(fn); },
}));
vi.mock("../src/state/router", () => ({
  conversationParam: () => h.signals?.onScreen() ?? null,
  framedWorkspace: () => null,
  navigate: (to: string) => { h.navigated.push(to); },
}));
vi.mock("../src/state/showFollow", () => ({ followShow: (show: { route: string; anchor: string | null }) => { h.shown.push(show); } }));
vi.mock("../src/state/desktopNotify", () => ({
  checkDesktopPermission: () => Promise.resolve(),
  showDesktop: (note: { tag: string; onClick: () => void }) => { h.desktop.push(note); },
  onDesktopClick: (fn: () => void) => { h.clicked.push(fn); },
  withdrawDesktop: (tags: string[]) => { h.withdrawn.push(...tags); },
  requestAttention: () => { h.attention.count += 1; },
}));
vi.mock("../src/state/sounds", () => ({ sounds: { play: (name: string) => { h.sounds.push(name); } }, keepSoundsReady: () => undefined }));
vi.mock("../src/state/toasts", () => ({
  toasts: { pushBell: () => undefined, dismissEntry: (id: string) => { h.dismissed.push(id); }, setAway: () => undefined },
}));

/** What the fakes record, and the signals the tests move. */
export const fakes = h;

export const notifications = await import("../src/state/notifications");

export const entry = (id: string, conversation: string, read = false): NotificationParams => ({ id, conversation, read, kind: "notice", title: "t", at: 0 });
/** A needs-you about conversation `c_5` of workspace `dev`: by default it knocks and shows on the desktop while away. */
export const needs = (id: string): NotificationParams => ({
  id, workspace: "dev", conversation: "c_5", kind: "needs-you", title: "Plan", body: "Which colour?", read: false, at: 0,
});
export const take = () => h.log.splice(0);
export const push = (n: NotificationParams) => { for (const p of h.pushed) p(n); };
export const signals = () => {
  if (h.signals === null) throw new Error("bell not mocked");
  return h.signals;
};
/** Papote stays in front long enough for the open conversation to count as seen. */
export const stay = () => { vi.advanceTimersByTime(notifications.SEEN_AFTER_FRONT_MS); };
/** A desktop notification was clicked: told before anything else (desktopNotify.ts). */
export const notificationClicked = () => { for (const f of h.clicked) f(); };
/** The person presses a key or the pointer in the window. */
export const personPresses = () => { for (const f of h.input) f(); };

/**
 * Every test starts alone from the same place: notifications started (once, its clock and the wait
 * after coming in front on fake timers), Papote in front for a while, no conversation open, an
 * empty bell, nothing recorded.
 */
export function eachFromScratch(): void {
  beforeAll(() => {
    vi.useFakeTimers();
    notifications.startNotifications();
  });
  afterAll(() => { vi.useRealTimers(); });
  beforeEach(() => {
    const s = signals();
    s.setOnScreen(null);
    s.setEntries([]);
    s.setReady(true);
    s.setFront(true);
    personPresses();
    stay();
    for (const list of [h.log, h.dismissed, h.navigated, h.shown, h.desktop, h.sounds, h.withdrawn]) list.length = 0;
    h.gone.clear();
    h.attention.count = 0;
  });
}
