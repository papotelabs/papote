// @vitest-environment jsdom
// The bell with push on this device (state/notifications.ts, state/pushBridge.ts): an entry the push
// shows is not shown by the page too and counts as shown (no toast on the way back), an entry read
// or removed takes the pushed notification back, and a click on one opens its entry as the bell
// does (and removes it), a page still connecting removing it once ready.

import type { NotificationParams } from "@bindings/NotificationParams";
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const h = vi.hoisted(() => ({
  ready: [] as (() => void)[],
  pushed: [] as ((n: unknown) => void)[],
  read: [] as ((r: unknown) => void)[],
  removed: [] as ((d: unknown) => void)[],
  isReady: true,
  front: false,
  log: [] as string[],
  toasts: [] as string[],
  dismissed: [] as string[],
  navigated: [] as string[],
  shown: [] as string[],
  desktop: [] as string[],
}));

vi.mock("../src/state/bell", () => ({
  createBell: () => ({
    state: { entries: [] },
    load: () => Promise.resolve(),
    receive: () => undefined,
    applyRead: () => undefined,
    applySettled: () => undefined,
    applyDismissed: () => undefined,
    markRead: (ids: string[]) => { h.log.push(`markRead ${ids.join(",")}`); return Promise.resolve(); },
    dismiss: (ids: string[]) => { h.log.push(`dismiss ${ids.join(",")}`); return Promise.resolve(); },
    dismissConversation: () => Promise.resolve(),
  }),
}));
vi.mock("../src/state/client", () => ({
  connection: {
    request: () => Promise.resolve(null),
    isReady: () => h.isReady,
    onReady: (fn: () => void) => { h.ready.push(fn); return () => undefined; },
    onNotification: (fn: (n: unknown) => void) => { h.pushed.push(fn); return () => undefined; },
    onNotificationsRead: (fn: (r: unknown) => void) => { h.read.push(fn); return () => undefined; },
    onNotificationsDismissed: (fn: (d: unknown) => void) => { h.removed.push(fn); return () => undefined; },
    onNotificationsSettled: () => () => undefined,
  },
  messageOf: (e: unknown) => String(e),
  workspaces: { list: [] },
}));
vi.mock("../src/state/appFront", () => ({
  appInFront: () => h.front,
  checkAppFront: () => h.front,
  appVisible: () => true,
  followAppFront: () => undefined,
  onPersonInput: () => undefined,
}));
vi.mock("../src/state/router", () => ({
  conversationParam: () => null,
  framedWorkspace: () => null,
  navigate: (to: string) => { h.navigated.push(to); },
}));
vi.mock("../src/state/showFollow", () => ({ followShow: (show: { route: string }) => { h.shown.push(show.route); } }));
vi.mock("../src/state/desktopNotify", () => ({
  checkDesktopPermission: () => Promise.resolve(),
  showDesktop: (note: { tag: string }) => { h.desktop.push(note.tag); return true; },
  onDesktopClick: () => undefined,
  withdrawDesktop: () => undefined,
  requestAttention: () => undefined,
}));
vi.mock("../src/state/sounds", () => ({ sounds: { play: () => undefined }, keepSoundsReady: () => undefined }));
vi.mock("../src/state/toasts", () => ({
  toasts: { pushBell: (n: { id: string }) => { h.toasts.push(n.id); }, dismissEntry: (id: string) => { h.dismissed.push(id); }, setAway: () => undefined },
}));

const { startNotifications } = await import("../src/state/notifications");
const { receivePushClick, setPushHooks } = await import("../src/state/pushBridge");
const { PUSH_CLICK } = await import("../src/push/message");

const needs = (id: string): NotificationParams => ({ id, workspace: "dev", conversation: "c_5", kind: "needs-you", title: "Plan", read: false, at: 0 });
const withdrawn: string[] = [];
let covers = false;

beforeAll(() => {
  vi.useFakeTimers();
  // A click that came while the app was still starting: held, then opened once the bell listens.
  receivePushClick({ type: PUSH_CLICK, id: "n_early", href: "/w/dev?c=c_1" });
  setPushHooks({ covers: () => covers, withdraw: (tags) => { withdrawn.push(...tags); } });
  startNotifications();
  early.push(...h.navigated, ...h.dismissed, ...h.log);
});
const early: string[] = [];
afterAll(() => { vi.useRealTimers(); });
beforeEach(() => {
  for (const list of [h.log, h.toasts, h.dismissed, h.navigated, h.shown, h.desktop, withdrawn]) list.length = 0;
  h.isReady = true;
  h.front = false;
  covers = false;
});

describe("the bell with push on this device", () => {
  it("opened a click heard before it listened", () => {
    expect(early).toEqual(["/w/dev?c=c_1", "n_early", "dismiss n_early"]);
  });

  it("shows no notification of its own and no toast when the push shows it", () => {
    covers = true;
    for (const p of h.pushed) p(needs("n_covered"));
    expect(h.desktop).toEqual([]);
    expect(h.toasts).toEqual([]);
    covers = false;
    for (const p of h.pushed) p(needs("n_page"));
    expect(h.desktop).toEqual(["n_page"]);
  });

  it("takes back the pushed notifications of entries read", () => {
    for (const r of h.read) r({ ids: ["n_1", "n_2"] });
    expect(withdrawn).toEqual(["n_1", "n_2"]);
  });

  it("takes back the pushed notifications of entries removed in any window", () => {
    for (const r of h.removed) r({ ids: ["n_7"], unread: 0, needsYou: 0 });
    expect(withdrawn).toEqual(["n_7"]);
    expect(h.dismissed).toEqual(["n_7"]);
  });

  it("opens a clicked entry as the bell does", () => {
    receivePushClick({ type: PUSH_CLICK, id: "n_3", href: "/w/dev?c=c_5" });
    expect(h.navigated).toEqual(["/w/dev?c=c_5"]);
    expect(h.dismissed).toEqual(["n_3"]);
    expect(h.log).toEqual(["dismiss n_3"]);
    receivePushClick({ type: PUSH_CLICK, id: null, href: "show:/settings/papote/notifications#nt" });
    expect(h.shown).toEqual(["/settings/papote/notifications"]);
  });

  it("removes it once the connection is ready, when it was not", () => {
    h.isReady = false;
    receivePushClick({ type: PUSH_CLICK, id: "n_4", href: "/w/dev?c=c_5" });
    expect(h.log).toEqual([]);
    h.isReady = true;
    for (const f of h.ready) f();
    expect(h.log).toEqual(["dismiss n_4"]);
    for (const f of h.ready) f();
    expect(h.log).toEqual(["dismiss n_4"]);
  });
});
