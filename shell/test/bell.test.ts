// The bell's store: the first page, older pages, entries arriving, read state from any window,
// and marking read shown at once and put back when refused.

import type { NotificationParams } from "@bindings/NotificationParams";
import { describe, expect, it } from "vitest";
import { createBell } from "../src/state/bell";
import { filterEntries } from "../src/state/bellRows";
import { entry, fakeRequests, ids } from "./bellFakes";

const tick = () => new Promise((r) => setTimeout(r, 0));

describe("createBell", () => {
  it("loads the first page newest first, with the server's unread count", async () => {
    const f = fakeRequests();
    const bell = createBell(f.requests, String);
    const loading = bell.load();
    expect(bell.state.status).toBe("loading");
    expect(f.lists[0]?.params).toEqual({ limit: 50 });
    f.lists[0]?.resolve({ notifications: [entry(1), entry(3), entry(2)], unread: 7, needsYou: 0, more: true });
    await loading;
    expect(ids(bell)).toEqual(["n_0003", "n_0002", "n_0001"]);
    expect(bell.state).toMatchObject({ status: "ready", unread: 7, needsYou: 0, more: true });
  });

  it("drops a malformed entry of a page rather than show it broken", async () => {
    const f = fakeRequests();
    const bell = createBell(f.requests, String);
    const loading = bell.load();
    f.lists[0]?.resolve({ notifications: [entry(1), { id: 3 } as unknown as NotificationParams], unread: 1, needsYou: 0, more: false });
    await loading;
    expect(ids(bell)).toEqual(["n_0001"]);
  });

  it("says why when the first page fails, and keeps what it holds on a later failure", async () => {
    const f = fakeRequests();
    const bell = createBell(f.requests, (e) => (e instanceof Error ? e.message : "?"));
    const first = bell.load();
    f.lists[0]?.reject(new Error("down"));
    await first;
    expect(bell.state).toMatchObject({ status: "error", error: "down" });
    const second = bell.load();
    f.lists[1]?.resolve({ notifications: [entry(1)], unread: 1, needsYou: 0, more: false });
    await second;
    const third = bell.load();
    f.lists[2]?.reject(new Error("again"));
    await third;
    expect(bell.state).toMatchObject({ status: "ready", error: "again" });
    expect(ids(bell)).toEqual(["n_0001"]);
  });

  it("ignores an older load's answer that comes after a newer one's", async () => {
    const f = fakeRequests();
    const bell = createBell(f.requests, String);
    const a = bell.load();
    const b = bell.load();
    f.lists[1]?.resolve({ notifications: [entry(5)], unread: 1, needsYou: 0, more: false });
    f.lists[0]?.resolve({ notifications: [entry(1)], unread: 9, needsYou: 0, more: false });
    await Promise.all([a, b]);
    expect(ids(bell)).toEqual(["n_0005"]);
    expect(bell.state.unread).toBe(1);
  });

  it("pages older entries with `before`, and keeps them over a reload of the first page", async () => {
    const f = fakeRequests();
    const bell = createBell(f.requests, String);
    const a = bell.load();
    f.lists[0]?.resolve({ notifications: [entry(4), entry(3)], unread: 4, needsYou: 0, more: true });
    await a;
    const more = bell.loadMore();
    expect(f.lists[1]?.params).toEqual({ before: "n_0003", limit: 50 });
    f.lists[1]?.resolve({ notifications: [entry(2), entry(1)], unread: 4, needsYou: 0, more: false });
    await more;
    expect(ids(bell)).toEqual(["n_0004", "n_0003", "n_0002", "n_0001"]);
    expect(bell.state.more).toBe(false);
    // A reconnect lists the first page again: what was missed comes in, older pages stay.
    const again = bell.load();
    f.lists[2]?.resolve({ notifications: [entry(6), entry(5)], unread: 6, needsYou: 0, more: true });
    await again;
    expect(ids(bell)).toEqual(["n_0006", "n_0005", "n_0004", "n_0003", "n_0002", "n_0001"]);
    expect(bell.state.more).toBe(false);
  });

  it("puts an arriving entry in its place, counts it once, and replaces a known one", () => {
    const f = fakeRequests();
    const bell = createBell(f.requests, String);
    bell.receive(entry(2));
    bell.receive(entry(5));
    bell.receive(entry(3));
    bell.receive(entry(3));
    bell.receive(entry(9, { read: true }));
    expect(ids(bell)).toEqual(["n_0009", "n_0005", "n_0003", "n_0002"]);
    expect(bell.state.unread).toBe(3);
    bell.receive(entry(3, { read: true }));
    expect(bell.state.unread).toBe(2);
  });

  it("follows `notifications.read` from any window", () => {
    const f = fakeRequests();
    const bell = createBell(f.requests, String);
    bell.receive(entry(1));
    bell.receive(entry(2));
    bell.applyRead({ ids: ["n_0001", "n_unknown"], unread: 1, needsYou: 0 });
    expect(bell.state.entries.map((e) => e.read)).toEqual([false, true]);
    expect(bell.state.unread).toBe(1);
  });

  it("marks read at once, sends only unread known ids, and puts them back when refused", async () => {
    const f = fakeRequests();
    const bell = createBell(f.requests, (e) => (e instanceof Error ? e.message : "?"));
    bell.receive(entry(1));
    bell.receive(entry(2));
    bell.receive(entry(3, { read: true }));
    const ok = bell.markRead(["n_0001", "n_0003", "n_nope"]);
    expect(f.marks[0]?.ids).toEqual(["n_0001"]);
    expect(bell.state.unread).toBe(1);
    expect(bell.state.entries.find((e) => e.id === "n_0001")?.read).toBe(true);
    f.marks[0]?.resolve({ ids: ["n_0001"], unread: 1, needsYou: 0 });
    await ok;
    const refused = bell.markRead(["n_0002"]);
    expect(bell.state.unread).toBe(0);
    f.marks[1]?.reject(new Error("no"));
    await refused;
    expect(bell.state.entries.find((e) => e.id === "n_0002")?.read).toBe(false);
    expect(bell.state.unread).toBe(1);
    expect(bell.state.error).toBe("no");
    // Nothing unread among them: no request.
    await bell.markRead(["n_0003"]);
    expect(f.marks).toHaveLength(2);
  });

  it("marks all read, or one workspace's", async () => {
    const f = fakeRequests();
    const bell = createBell(f.requests, String);
    bell.receive(entry(1, { workspace: "dev" }));
    bell.receive(entry(2, { workspace: "mkt" }));
    bell.receive(entry(3, { workspace: "dev" }));
    const one = bell.markAllRead("dev");
    expect(f.marks[0]).toMatchObject({ ids: null, workspace: "dev" });
    expect(bell.state.entries.filter((e) => !e.read).map((e) => e.id)).toEqual(["n_0002"]);
    expect(bell.state.unread).toBe(1);
    f.marks[0]?.resolve({ ids: ["n_0001", "n_0003"], unread: 1, needsYou: 0 });
    await one;
    const all = bell.markAllRead(null);
    expect(bell.state.unread).toBe(0);
    f.marks[1]?.resolve({ ids: ["n_0002"], unread: 0, needsYou: 0 });
    await all;
    expect(bell.state.entries.every((e) => e.read)).toBe(true);
    await tick();
  });

  it("takes the needs-you count from the server's list, read and settled messages", async () => {
    const f = fakeRequests();
    const bell = createBell(f.requests, String);
    const loading = bell.load();
    f.lists[0]?.resolve({ notifications: [entry(1, { kind: "needs-you" })], unread: 5, needsYou: 3, more: true });
    await loading;
    expect(bell.state.needsYou).toBe(3);
    bell.applyRead({ ids: [], unread: 4, needsYou: 2 });
    expect(bell.state.needsYou).toBe(2);
    bell.applySettled({ ids: ["n_0001"], settled: { status: "answered", at: 9, summary: "Yes" }, needsYou: 1 });
    expect(bell.state.needsYou).toBe(1);
    expect(bell.state.entries[0]?.settled).toEqual({ status: "answered", at: 9, summary: "Yes" });
    // Set once: a second settle does not change what it says, and a settle leaves read state alone.
    bell.applySettled({ ids: ["n_0001"], settled: { status: "expired", at: 10 }, needsYou: 1 });
    expect(bell.state.entries[0]?.settled?.status).toBe("answered");
    expect(bell.state.entries[0]?.read).toBe(false);
  });

  it("counts an arriving needs-you while its card waits, and only once", () => {
    const f = fakeRequests();
    const bell = createBell(f.requests, String);
    bell.receive(entry(1, { kind: "needs-you" }));
    bell.receive(entry(1, { kind: "needs-you" }));
    bell.receive(entry(2, { kind: "needs-you", settled: { status: "declined", at: 3 } }));
    bell.receive(entry(3, { kind: "needs-you", read: true }));
    bell.receive(entry(4));
    expect(bell.state.needsYou).toBe(1);
    bell.receive(entry(1, { kind: "needs-you", read: true }));
    expect(bell.state.needsYou).toBe(0);
  });

  it("moves the needs-you count with marking read, and puts it back when refused", async () => {
    const f = fakeRequests();
    const bell = createBell(f.requests, String);
    bell.receive(entry(1, { kind: "needs-you" }));
    bell.receive(entry(2, { kind: "needs-you", settled: { status: "answered", at: 3 } }));
    bell.receive(entry(3));
    expect(bell.state.needsYou).toBe(1);
    const refused = bell.markRead(["n_0001", "n_0002", "n_0003"]);
    expect(bell.state).toMatchObject({ unread: 0, needsYou: 0 });
    f.marks[0]?.reject(new Error("no"));
    await refused;
    expect(bell.state).toMatchObject({ unread: 3, needsYou: 1 });
    const all = bell.markAllRead(null);
    expect(bell.state).toMatchObject({ unread: 0, needsYou: 0 });
    f.marks[1]?.resolve({ ids: ["n_0001", "n_0002", "n_0003"], unread: 0, needsYou: 0 });
    await all;
    bell.receive(entry(4, { kind: "needs-you", workspace: "mkt" }));
    bell.receive(entry(5, { kind: "needs-you", workspace: "dev" }));
    const one = bell.markAllRead("dev");
    expect(bell.state).toMatchObject({ unread: 1, needsYou: 1 });
    f.marks[2]?.resolve({ ids: ["n_0005"], unread: 1, needsYou: 1 });
    await one;
  });

  it("keeps a notification that arrives while the first page is on its way, and counts it", async () => {
    const f = fakeRequests();
    const bell = createBell(f.requests, String);
    const loading = bell.load();
    // Sent after the server built the page, read before its answer.
    bell.receive(entry(9, { kind: "needs-you" }));
    bell.receive(entry(2));
    f.lists[0]?.resolve({ notifications: [entry(3), entry(2), entry(1)], unread: 3, needsYou: 0, more: false });
    await loading;
    expect(ids(bell)).toEqual(["n_0009", "n_0003", "n_0002", "n_0001"]);
    expect([bell.state.unread, bell.state.needsYou]).toEqual([4, 1]);
    // The next load starts afresh: the page now holds it.
    const again = bell.load();
    f.lists[1]?.resolve({ notifications: [entry(9, { kind: "needs-you" }), entry(3)], unread: 4, needsYou: 1, more: true });
    await again;
    expect([bell.state.unread, bell.state.needsYou]).toEqual([4, 1]);
  });

  it("puts loaded entries back unread when the server refuses a mark-all, older pages too", async () => {
    const f = fakeRequests();
    const bell = createBell(f.requests, (e) => (e instanceof Error ? e.message : "?"));
    const first = bell.load();
    f.lists[0]?.resolve({ notifications: [entry(4), entry(3)], unread: 4, needsYou: 0, more: true });
    await first;
    const more = bell.loadMore();
    f.lists[1]?.resolve({ notifications: [entry(2), entry(1)], unread: 4, needsYou: 0, more: false });
    await more;
    const refused = bell.markAllRead(null);
    expect(bell.state.unread).toBe(0);
    f.marks[0]?.reject(new Error("no"));
    await refused;
    expect(bell.state.entries.map((e) => e.read)).toEqual([false, false, false, false]);
    expect(bell.state).toMatchObject({ unread: 4, error: "no" });
    // The reload's first page leaves the older entries as the store holds them: still unread.
    f.lists[2]?.resolve({ notifications: [entry(4), entry(3)], unread: 4, needsYou: 0, more: true });
    await tick();
    expect(filterEntries(bell.state.entries, "unread", "*").map((e) => e.id)).toEqual(["n_0004", "n_0003", "n_0002", "n_0001"]);
  });
});
