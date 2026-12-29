// The bell wired to the connection (state/notifications.ts): its first page on each ready, the
// pushed entries and settlements, and the seen conversation: one conversation-wide mark per
// arrival and again after a reconnect, the entries the bell brings in later marked by id once;
// nothing seen while Papote is away (heard or not) or only just in front.

import type { NotificationParams } from "@bindings/NotificationParams";
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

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
      // As the bell: the entry is in the list before anything else hears of it.
      receive: (n: NotificationParams) => {
        h.log.push(`receive ${n.id}`);
        setState("entries", (list) => [n, ...list.filter((e) => e.id !== n.id)]);
      },
      applyRead: () => { h.log.push("applyRead"); },
      applySettled: (s: { ids: string[] }) => { h.log.push(`settled ${s.ids.join(",")}`); },
      // As the bell: shown read at once, and an entry it holds already read is not sent again.
      markRead: (ids: string[]) => {
        const send = ids.filter((id) => !state.entries.some((e) => e.id === id && e.read));
        if (send.length > 0) h.log.push(`markRead ${send.join(",")}`);
        setState("entries", (e) => send.includes(e.id), "read", true);
        return Promise.resolve();
      },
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

const { openEntry, startNotifications, SEEN_AFTER_FRONT_MS } = await import("../src/state/notifications");

const entry = (id: string, conversation: string, read = false): NotificationParams => ({ id, conversation, read, kind: "notice", title: "t", at: 0 });
/** A needs-you about conversation `c_5` of workspace `dev`: by default it knocks and shows on the desktop while away. */
const needs = (id: string): NotificationParams => ({
  id, workspace: "dev", conversation: "c_5", kind: "needs-you", title: "Plan", body: "Which colour?", read: false, at: 0,
});
const take = () => h.log.splice(0);
const push = (n: NotificationParams) => { for (const p of h.pushed) p(n); };
const signals = () => {
  if (h.signals === null) throw new Error("bell not mocked");
  return h.signals;
};
/** Papote stays in front long enough for the open conversation to count as seen. */
const stay = () => { vi.advanceTimersByTime(SEEN_AFTER_FRONT_MS); };
/** A desktop notification was clicked: told before anything else (desktopNotify.ts). */
const notificationClicked = () => { for (const f of h.clicked) f(); };
/** The person presses a key or the pointer in the window. */
const personPresses = () => { for (const f of h.input) f(); };

// Every test starts alone from the same place: notifications started (once, its clock and the wait
// after coming in front on fake timers), Papote in front for a while, no conversation open, an
// empty bell, nothing recorded.
beforeAll(() => {
  vi.useFakeTimers();
  startNotifications();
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
  h.attention.count = 0;
});

describe("the taskbar button", () => {
  it("is asked to stay lit when an entry reacts while Papote is behind", () => {
    const s = signals();
    s.setFront(false);
    push(needs("n_away"));
    expect(h.attention.count).toBe(1);
  });

  it("is not asked when Papote is in front", () => {
    push(needs("n_front"));
    expect(h.attention.count).toBe(0);
  });

  it("is not asked when the entry was only marked read", () => {
    signals().setOnScreen("c_5");
    take();
    push(needs("n_seen"));
    expect(take()).toContain("markRead n_seen");
    expect(h.attention.count).toBe(0);
  });

  it("is not asked when the entry does not react at all", () => {
    signals().setFront(false);
    push({ ...needs("n_read"), read: true });
    expect(h.attention.count).toBe(0);
  });
});

describe("notifications", () => {
  it("wires the bell to the connection and marks the seen conversation once per arrival", () => {
    const s = signals();
    // A second start adds nothing.
    startNotifications();
    expect(h.ready).toHaveLength(1);
    for (const r of h.ready) r();
    expect(take()).toEqual(["load"]);

    push(entry("n_1", "c_9"));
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

describe("a read entry leaves the system's notification centre", () => {
  it("withdraws the tags of the ids the server says are read (by id, or resolved from a conversation-wide mark)", () => {
    for (const f of h.read) f({ ids: ["n_1", "n_2"], unread: 0, needsYou: 0 });
    expect(h.withdrawn).toEqual(["n_1", "n_2"]);
    // A mark by conversation arrives as the ids it resolved, the unloaded ones included.
    for (const f of h.read) f({ ids: ["n_8", "n_old"], unread: 0, needsYou: 0 });
    expect(h.withdrawn).toEqual(["n_1", "n_2", "n_8", "n_old"]);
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
    openEntry(plugin("show:/w/dev/runner#runs-list"));
    expect(h.shown.at(-1)).toEqual({ route: "/w/dev/runner", anchor: "runs-list" });
    expect(h.navigated).toEqual([]);
  });
});

describe("an entry arriving while Papote is not in front", () => {
  it("plays its sound and shows a desktop notification whose click opens the conversation on the tab shown", () => {
    const s = signals();
    vi.stubGlobal("window", { location: { pathname: "/w/dev/files", search: "" } });
    // In front: no sound (the default plays them only while away), no desktop notification.
    push(needs("n_front"));
    expect(h.sounds).toEqual([]);
    expect(h.desktop).toEqual([]);

    s.setFront(false);
    push(needs("n_away"));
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
    const s = signals();
    // Open behind another program: not on screen, so nothing is marked.
    s.setFront(false);
    s.setOnScreen("c_5");
    expect(take()).toEqual([]);
    push(needs("n_open"));
    expect(h.sounds).toEqual(["knock"]);
    expect(h.desktop.map((d) => d.tag)).toEqual(["n_open"]);
    expect(take()).toEqual(["receive n_open"]);
    expect(h.dismissed).not.toContain("n_open");

    // Papote in front again, and staying: the conversation is seen, its toast goes and its entries are read.
    s.setFront(true);
    expect(take()).toEqual([]);
    stay();
    expect(take()).toEqual(["markConversation c_5"]);
    expect(h.dismissed).toContain("n_open");

    // In front with it open: silent, and read at once.
    push(needs("n_seen"));
    expect(take()).toEqual(["receive n_seen", "markRead n_seen"]);
    expect(h.sounds).toEqual(["knock"]);
    expect(h.desktop.map((d) => d.tag)).toEqual(["n_open"]);
  });
});

// The focus left from inside a plugin's frame: the window heard no blur, so `appInFront` still says
// in front until the page is asked (appFront.ts). Each decision asks first.
describe("what comes while Papote is away and the window has not heard it", () => {
  it("an entry about the open conversation stays unread and is raised as away", () => {
    const s = signals();
    s.setOnScreen("c_5");
    expect(take()).toEqual(["markConversation c_5"]);
    h.frontNow = false;
    expect(s.front()).toBe(true);
    push(needs("n_unheard"));
    expect(take()).toEqual(["receive n_unheard"]);
    expect(h.dismissed).toEqual([]);
    expect(h.sounds).toEqual(["knock"]);
    expect(h.desktop.map((d) => d.tag)).toEqual(["n_unheard"]);

    // Back in front, and staying: seen.
    s.setFront(true);
    stay();
    expect(take()).toEqual(["markConversation c_5"]);
    expect(h.dismissed).toEqual(["n_unheard"]);
  });

  it("a page of the bell's list stays unread, and a reconnect reads nothing", () => {
    const s = signals();
    s.setOnScreen("c_5");
    expect(take()).toEqual(["markConversation c_5"]);
    // The first page merged (`bell.load`) while away.
    h.frontNow = false;
    s.setEntries([needs("n_page")]);
    expect(take()).toEqual([]);
    expect(h.dismissed).toEqual([]);

    s.setFront(true);
    stay();
    expect(take()).toEqual(["markConversation c_5"]);
    // A reconnect while away, unheard again.
    h.frontNow = false;
    s.setReady(false);
    s.setReady(true);
    expect(take()).toEqual([]);
  });
});

// The app says which notification was clicked, then brings the window in front (notify_click.rs);
// in a browser the click is told before the focus too (desktopNotify.ts). Conversation `c_a` is
// open; the notification is about `c_5`.
describe("a desktop notification's click while another conversation is open", () => {
  /** Papote behind, `c_a` open with an unread entry, a needs-you about `c_5` shown on the desktop. */
  const awayWithA = () => {
    const s = signals();
    s.setFront(false);
    s.setOnScreen("c_a");
    s.setEntries([entry("n_a", "c_a")]);
    push(needs("n_b"));
    expect(take()).toEqual(["receive n_b"]);
    return s;
  };

  it("the click before the focus, its tag known: reads its conversation, never the one open", () => {
    vi.stubGlobal("window", { location: { pathname: "/w/dev/files", search: "?c=c_a" } });
    const s = awayWithA();
    notificationClicked();
    h.desktop[0]?.onClick();
    expect(h.navigated).toEqual(["/w/dev/files?c=c_5"]);
    // The router's part, played here.
    s.setOnScreen("c_5");
    expect(take()).toEqual(["markRead n_b"]);
    s.setFront(true);
    vi.advanceTimersByTime(SEEN_AFTER_FRONT_MS * 3);
    expect(take()).toEqual(["markConversation c_5"]);
    expect(h.dismissed).not.toContain("n_a");
    vi.unstubAllGlobals();
  });

  it("the focus heard before the click, within the wait: the same", () => {
    vi.stubGlobal("window", { location: { pathname: "/w/dev/files", search: "?c=c_a" } });
    const s = awayWithA();
    s.setFront(true);
    vi.advanceTimersByTime(SEEN_AFTER_FRONT_MS - 1);
    expect(take()).toEqual([]);
    notificationClicked();
    h.desktop[0]?.onClick();
    s.setOnScreen("c_5");
    expect(take()).toEqual(["markRead n_b"]);
    stay();
    expect(take()).toEqual(["markConversation c_5"]);
    expect(h.dismissed).not.toContain("n_a");
    vi.unstubAllGlobals();
  });

  it("a tag no longer known opens nothing and reads nothing, until the person presses in the window", () => {
    const s = awayWithA();
    notificationClicked();
    s.setFront(true);
    vi.advanceTimersByTime(SEEN_AFTER_FRONT_MS * 10);
    expect(take()).toEqual([]);
    expect(h.dismissed).toEqual([]);
    personPresses();
    expect(take()).toEqual(["markConversation c_a"]);
    expect(h.dismissed).toEqual(["n_a"]);
  });

  it("the click is resolved when Papote leaves the front: a later return reads what is open", () => {
    const s = awayWithA();
    notificationClicked();
    s.setFront(true);
    stay();
    s.setFront(false);
    s.setFront(true);
    expect(take()).toEqual([]);
    stay();
    expect(take()).toEqual(["markConversation c_a"]);
  });

  it("a click just after leaving from a plugin's frame, unheard yet, keeps its hold", () => {
    const s = signals();
    s.setFront(false);
    s.setOnScreen("c_a");
    s.setEntries([entry("n_a", "c_a")]);
    push(needs("n_b"));
    // The person comes back into a plugin's frame (heard by asking) and stays...
    h.frontNow = true;
    s.hear(true);
    stay();
    take();
    h.dismissed.length = 0;
    // ...then leaves for another program: the window hears no blur from inside the frame.
    h.frontNow = false;
    notificationClicked();
    // The next ask hears it, then the app brings the window to the front.
    s.hear(false);
    s.setFront(true);
    vi.advanceTimersByTime(SEEN_AFTER_FRONT_MS * 10);
    expect(take()).toEqual([]);
    expect(h.dismissed).not.toContain("n_a");
  });

  it("a click about the conversation open reads it", () => {
    vi.stubGlobal("window", { location: { pathname: "/w/dev/files", search: "?c=c_5" } });
    const s = signals();
    s.setFront(false);
    s.setOnScreen("c_5");
    push(needs("n_5"));
    take();
    notificationClicked();
    h.desktop[0]?.onClick();
    expect(take()).toEqual(["markRead n_5"]);
    s.setFront(true);
    stay();
    expect(take()).toEqual(["markConversation c_5"]);
    vi.unstubAllGlobals();
  });

  it("with no click, a window that leaves again within the wait reads nothing; one that stays reads what is open", () => {
    const s = signals();
    s.setFront(false);
    s.setOnScreen("c_a");
    s.setEntries([entry("n_a", "c_a")]);
    s.setFront(true);
    vi.advanceTimersByTime(SEEN_AFTER_FRONT_MS - 1);
    s.setFront(false);
    vi.advanceTimersByTime(SEEN_AFTER_FRONT_MS * 3);
    expect(take()).toEqual([]);

    s.setFront(true);
    vi.advanceTimersByTime(SEEN_AFTER_FRONT_MS - 1);
    expect(take()).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(take()).toEqual(["markConversation c_a"]);
    expect(h.dismissed).toEqual(["n_a"]);
  });
});
