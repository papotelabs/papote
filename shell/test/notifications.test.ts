// The bell wired to the connection (state/notifications.ts): its first page on each ready, the
// pushed entries and settlements, removals from any window, and the seen conversation: one
// conversation-wide removal per arrival and again after a reconnect, the entries the bell brings in
// later removed by id once; nothing seen while Papote is away (heard or not) or only just in front.

import type { NotificationParams } from "@bindings/NotificationParams";
import { describe, expect, it, vi } from "vitest";
import { eachFromScratch, entry, fakes as h, needs, notifications, push, signals, stay, take } from "./notificationsHarness";

const { dismissEntry, openEntry, startNotifications } = notifications;

eachFromScratch();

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

  it("is not asked when the entry was only removed, its conversation on screen", () => {
    signals().setOnScreen("c_5");
    take();
    push(needs("n_seen"));
    expect(take()).toContain("dismiss n_seen");
    expect(h.attention.count).toBe(0);
  });

  it("is not asked when the entry does not react at all", () => {
    signals().setFront(false);
    push({ ...needs("n_read"), read: true });
    expect(h.attention.count).toBe(0);
  });
});

describe("notifications", () => {
  it("wires the bell to the connection and removes the seen conversation's entries once per arrival", () => {
    const s = signals();
    // A second start adds nothing.
    startNotifications();
    expect(h.ready).toHaveLength(1);
    for (const r of h.ready) r();
    expect(take()).toEqual(["load"]);

    push(entry("n_1", "c_9"));
    expect(take()[0]).toBe("receive n_1");
    for (const f of h.settled) f({ ids: ["n_1"] });
    // A card settled only marks read: the entry stays in the bell.
    expect(take()).toEqual(["settled n_1", "markRead n_1"]);
    expect(h.dismissed).toContain("n_1");

    // Arrival: one conversation-wide removal, then the bell's later entries by id, read or not, once each.
    s.setOnScreen("c_1");
    expect(take()).toEqual(["dismissConversation c_1"]);
    s.setEntries([entry("n_2", "c_1"), entry("n_4", "c_1", true), entry("n_3", "c_2")]);
    expect(take()).toEqual(["dismiss n_2,n_4"]);
    s.setEntries([entry("n_2", "c_1"), entry("n_3", "c_2")]);
    expect(take()).toEqual([]);

    // A reconnect sends the whole removal again.
    s.setReady(false);
    expect(take()).toEqual([]);
    s.setReady(true);
    expect(take()).toEqual(["dismissConversation c_1"]);

    // Another conversation: a fresh arrival, its own entries asked again.
    s.setOnScreen("c_2");
    expect(take()).toEqual(["dismissConversation c_2"]);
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

describe("entries removed", () => {
  it("from any window: out of the bell, the toasts and the system's centre", () => {
    for (const f of h.removed) f({ ids: ["n_1", "n_old"], unread: 0, needsYou: 0 });
    expect(take()).toEqual(["applyDismissed n_1,n_old"]);
    expect(h.dismissed).toEqual(["n_1", "n_old"]);
    expect(h.withdrawn).toEqual(["n_1", "n_old"]);
  });

  it("by an entry's x: that one alone, its toast too, nothing opened", () => {
    dismissEntry({ id: "n_x" });
    expect(take()).toEqual(["dismiss n_x"]);
    expect(h.dismissed).toEqual(["n_x"]);
    expect(h.navigated).toEqual([]);
  });
});

describe("a plugin's notification (no conversation, a link button)", () => {
  const plugin = (link: string): NotificationParams => ({
    id: "n_p", workspace: "dev", kind: "notify", title: "Runner: Build finished", action: { label: "Open runs", link }, read: false, at: 0,
  });

  // With no address given, as a desktop notification's click calls it (`openEntry(n)`).
  it("opens its route, removes it from the bell and takes its toast away", () => {
    vi.stubGlobal("window", { location: { pathname: "/w/dev/files", search: "?c=c_1" } });
    openEntry(plugin("/w/dev/runner/runs"));
    expect(h.navigated.at(-1)).toBe("/w/dev/runner/runs");
    expect(take()).toContain("dismiss n_p");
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
    expect(take()).toContain("dismiss n_away");
    expect(h.dismissed).toContain("n_away");
    vi.unstubAllGlobals();
  });

  it("about the open conversation: raised and left in the bell, then removed once Papote is in front again", () => {
    const s = signals();
    // Open behind another program: not on screen, so nothing is removed.
    s.setFront(false);
    s.setOnScreen("c_5");
    expect(take()).toEqual([]);
    push(needs("n_open"));
    expect(h.sounds).toEqual(["knock"]);
    expect(h.desktop.map((d) => d.tag)).toEqual(["n_open"]);
    expect(take()).toEqual(["receive n_open"]);
    expect(h.dismissed).not.toContain("n_open");

    // Papote in front again, and staying: the conversation is seen, its toast goes and its entries leave the bell.
    s.setFront(true);
    expect(take()).toEqual([]);
    stay();
    expect(take()).toEqual(["dismissConversation c_5"]);
    expect(h.dismissed).toContain("n_open");

    // In front with it open: silent, and removed at once (once: the rule's removal finds it gone).
    push(needs("n_seen"));
    expect(take()).toEqual(["receive n_seen", "dismiss n_seen"]);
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
    expect(take()).toEqual(["dismissConversation c_5"]);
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
    expect(take()).toEqual(["dismissConversation c_5"]);
    expect(h.dismissed).toEqual(["n_unheard"]);
  });

  it("a page of the bell's list stays unread, and a reconnect reads nothing", () => {
    const s = signals();
    s.setOnScreen("c_5");
    expect(take()).toEqual(["dismissConversation c_5"]);
    // The first page merged (`bell.load`) while away.
    h.frontNow = false;
    s.setEntries([needs("n_page")]);
    expect(take()).toEqual([]);
    expect(h.dismissed).toEqual([]);

    s.setFront(true);
    stay();
    expect(take()).toEqual(["dismissConversation c_5"]);
    // A reconnect while away, unheard again.
    h.frontNow = false;
    s.setReady(false);
    s.setReady(true);
    expect(take()).toEqual([]);
  });
});
