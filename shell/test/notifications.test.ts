// The bell wired to the connection (state/notifications.ts): its first page on each ready, the
// pushed entries and settlements, and the seen conversation: one conversation-wide mark per
// arrival and again after a reconnect, the entries the bell brings in later marked by id once.

import type { NotificationParams } from "@bindings/NotificationParams";
import { describe, expect, it, vi } from "vitest";

const h = vi.hoisted(() => ({
  ready: [] as (() => void)[],
  pushed: [] as ((n: unknown) => void)[],
  settled: [] as ((s: unknown) => void)[],
  read: [] as ((r: unknown) => void)[],
  log: [] as string[],
  dismissed: [] as string[],
  navigated: [] as string[],
  shown: [] as { route: string; anchor: string | null }[],
  desktop: [] as { tag: string; onClick: () => void }[],
  sounds: [] as string[],
  signals: null as null | {
    isReady: () => boolean; setReady: (v: boolean) => void;
    /** The conversation open in the window (the address's `c`). */
    onScreen: () => string | null; setOnScreen: (v: string | null) => void;
    /** Papote's window is in front, as appFront answers. */
    front: () => boolean; setFront: (v: boolean) => void;
    entries: NotificationParams[]; setEntries: (e: NotificationParams[]) => void;
  },
}));

vi.mock("../src/state/bell", async () => {
  const { createStore } = await import("solid-js/store");
  const { createSignal } = await import("solid-js");
  const [state, setState] = createStore<{ entries: NotificationParams[] }>({ entries: [] });
  const [isReady, setReady] = createSignal(true);
  const [onScreen, setOnScreen] = createSignal<string | null>(null);
  const [front, setFront] = createSignal(true);
  h.signals = { isReady, setReady, onScreen, setOnScreen, front, setFront, entries: state.entries, setEntries: (e) => { setState("entries", e); } };
  return {
    createBell: () => ({
      state,
      load: () => { h.log.push("load"); return Promise.resolve(); },
      receive: (n: NotificationParams) => { h.log.push(`receive ${n.id}`); },
      applyRead: () => { h.log.push("applyRead"); },
      applySettled: (s: { ids: string[] }) => { h.log.push(`settled ${s.ids.join(",")}`); },
      markRead: (ids: string[]) => { if (ids.length > 0) h.log.push(`markRead ${ids.join(",")}`); return Promise.resolve(); },
      markConversationRead: (id: string) => { h.log.push(`markConversation ${id}`); return Promise.resolve(); },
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
    onNotificationsSettled: (fn: (s: unknown) => void) => { h.settled.push(fn); return () => undefined; },
  },
  messageOf: (e: unknown) => String(e),
  workspaces: { list: [] },
}));
vi.mock("../src/state/appFront", () => {
  const front = () => h.signals?.front() ?? true;
  return { appInFront: front, checkAppFront: front, appVisible: () => true, followAppFront: () => undefined };
});
vi.mock("../src/state/router", () => ({
  conversationParam: () => h.signals?.onScreen() ?? null,
  framedWorkspace: () => null,
  navigate: (to: string) => { h.navigated.push(to); },
}));
vi.mock("../src/state/showFollow", () => ({ followShow: (show: { route: string; anchor: string | null }) => { h.shown.push(show); } }));
vi.mock("../src/state/desktopNotify", () => ({
  checkDesktopPermission: () => Promise.resolve(),
  showDesktop: (note: { tag: string; onClick: () => void }) => { h.desktop.push(note); },
}));
vi.mock("../src/state/sounds", () => ({ sounds: { play: (name: string) => { h.sounds.push(name); } }, keepSoundsReady: () => undefined }));
vi.mock("../src/state/toasts", () => ({
  toasts: { pushBell: () => undefined, dismissEntry: (id: string) => { h.dismissed.push(id); }, setAway: () => undefined },
}));

const { openEntry, startNotifications } = await import("../src/state/notifications");

const entry = (id: string, conversation: string, read = false): NotificationParams => ({ id, conversation, read, kind: "notice", title: "t", at: 0 });
const take = () => h.log.splice(0);

describe("notifications", () => {
  it("wires the bell to the connection and marks the seen conversation once per arrival", () => {
    vi.useFakeTimers();
    startNotifications();
    startNotifications();
    vi.useRealTimers();
    const s = h.signals;
    if (s === null) throw new Error("bell not mocked");
    expect(h.ready).toHaveLength(1);
    for (const r of h.ready) r();
    expect(take()).toEqual(["load"]);

    for (const p of h.pushed) p(entry("n_1", "c_9"));
    expect(take()[0]).toBe("receive n_1");
    for (const f of h.settled) f({ ids: ["n_1"] });
    expect(take()).toEqual(["settled n_1", "markRead n_1"]);
    expect(h.dismissed).toContain("n_1");

    // Arrival: one conversation-wide mark, then the bell's later entries by id, once each.
    s.setOnScreen("c_1");
    expect(take()).toEqual(["markConversation c_1"]);
    s.setEntries([entry("n_2", "c_1"), entry("n_3", "c_2")]);
    expect(take()).toEqual(["markRead n_2"]);
    s.setEntries([entry("n_2", "c_1"), entry("n_3", "c_2")]);
    expect(take()).toEqual([]);

    // A reconnect sends the whole mark again.
    s.setReady(false);
    expect(take()).toEqual([]);
    s.setReady(true);
    expect(take()).toEqual(["markConversation c_1"]);

    // Another conversation: a fresh arrival, its own entries asked again.
    s.setOnScreen("c_2");
    expect(take()).toEqual(["markConversation c_2"]);
    s.setOnScreen(null);
    expect(take()).toEqual([]);
  });
});

describe("a plugin's notification (no conversation, a link button)", () => {
  const plugin = (link: string): NotificationParams => ({
    id: "n_p", workspace: "dev", kind: "notify", title: "Runner: Build finished", action: { label: "Open runs", link }, read: false, at: 0,
  });

  // With no address given, as a desktop notification's click calls it (`openEntry(n)`).
  it("opens its route, marks it read and takes its toast away", () => {
    vi.stubGlobal("window", { location: { pathname: "/w/dev/files", search: "?c=c_1" } });
    openEntry(plugin("/w/dev/runner/runs"));
    expect(h.navigated.at(-1)).toBe("/w/dev/runner/runs");
    expect(take()).toContain("markRead n_p");
    expect(h.dismissed).toContain("n_p");
    vi.unstubAllGlobals();
  });

  it("rings a show: link's anchor rather than going to its address as written", () => {
    const before = h.navigated.length;
    openEntry(plugin("show:/w/dev/runner#runs-list"));
    expect(h.shown.at(-1)).toEqual({ route: "/w/dev/runner", anchor: "runs-list" });
    expect(h.navigated).toHaveLength(before);
  });
});

describe("an entry arriving while Papote is not in front", () => {
  const needs = (id: string): NotificationParams => ({
    id, workspace: "dev", conversation: "c_5", kind: "needs-you", title: "Plan", body: "Which colour?", read: false, at: 0,
  });

  it("plays its sound and shows a desktop notification whose click opens the conversation on the tab shown", () => {
    vi.useFakeTimers();
    startNotifications();
    vi.useRealTimers();
    const s = h.signals;
    if (s === null) throw new Error("bell not mocked");
    vi.stubGlobal("window", { location: { pathname: "/w/dev/files", search: "" } });
    // In front: no sound (the default plays them only while away), no desktop notification.
    s.setFront(true);
    for (const p of h.pushed) p(needs("n_front"));
    expect(h.sounds).toEqual([]);
    expect(h.desktop).toEqual([]);

    s.setFront(false);
    for (const p of h.pushed) p(needs("n_away"));
    s.setFront(true);
    expect(h.sounds).toEqual(["knock"]);
    expect(h.desktop.map((d) => d.tag)).toEqual(["n_away"]);
    take();
    h.desktop[0]?.onClick();
    expect(h.navigated.at(-1)).toBe("/w/dev/files?c=c_5");
    expect(take()).toContain("markRead n_away");
    expect(h.dismissed).toContain("n_away");
    vi.unstubAllGlobals();
  });

  it("about the open conversation: raised and left unread, then read once Papote is in front again", () => {
    const s = h.signals;
    if (s === null) throw new Error("bell not mocked");
    h.sounds.length = 0;
    h.desktop.length = 0;
    take();
    // Open behind another program: not on screen, so nothing is marked.
    s.setFront(false);
    s.setOnScreen("c_5");
    expect(take()).toEqual([]);
    s.setEntries([needs("n_open")]);
    for (const p of h.pushed) p(needs("n_open"));
    expect(h.sounds).toEqual(["knock"]);
    expect(h.desktop.map((d) => d.tag)).toEqual(["n_open"]);
    expect(take()).toEqual(["receive n_open"]);
    expect(h.dismissed).not.toContain("n_open");

    // Papote in front again: the conversation is seen, its toast goes and its entries are read.
    s.setFront(true);
    expect(take()).toEqual(["markConversation c_5"]);
    expect(h.dismissed).toContain("n_open");

    // In front with it open: silent, and read at once.
    for (const p of h.pushed) p(needs("n_seen"));
    expect(take()).toEqual(["receive n_seen", "markRead n_seen"]);
    expect(h.sounds).toEqual(["knock"]);
    expect(h.desktop.map((d) => d.tag)).toEqual(["n_open"]);
    s.setOnScreen(null);
  });
});
