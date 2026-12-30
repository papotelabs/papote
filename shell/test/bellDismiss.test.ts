// The bell's store removing entries (state/bell.ts): by id or a whole conversation, shown at once,
// put back when refused, followed from any window, and never brought back by a page or an entry
// that was on its way; the older pages still come once everything loaded is removed.

import { describe, expect, it, vi } from "vitest";
import { createBell } from "../src/state/bell";
import { bellGroups } from "../src/state/bellRows";
import { seenToDismiss } from "../src/state/notificationRules";
import { entry, fakeRequests, ids } from "./bellFakes";

const message = (e: unknown) => (e instanceof Error ? e.message : "?");

/** A bell whose first page holds `entries`, with the counts given. */
async function loaded(entries: ReturnType<typeof entry>[], counts: { unread: number; needsYou: number; more: boolean }) {
  const f = fakeRequests();
  const bell = createBell(f.requests, message);
  const loading = bell.load();
  f.lists[0]?.resolve({ notifications: entries, ...counts });
  await loading;
  return { f, bell };
}

describe("removing entries by id", () => {
  it("takes them out at once with their counts, sends them, and takes the server's counts", async () => {
    const { f, bell } = await loaded([entry(3, { kind: "needs-you" }), entry(2), entry(1, { read: true })], { unread: 9, needsYou: 4, more: false });
    const removing = bell.dismiss(["n_0003", "n_0001", "n_0003"]);
    expect(f.dismisses[0]?.params).toEqual({ ids: ["n_0003", "n_0001"] });
    expect(ids(bell)).toEqual(["n_0002"]);
    expect([bell.state.unread, bell.state.needsYou]).toEqual([8, 3]);
    f.dismisses[0]?.resolve({ ids: ["n_0001", "n_0003"], unread: 7, needsYou: 2 });
    await removing;
    expect([bell.state.unread, bell.state.needsYou]).toEqual([7, 2]);
    // Gone: not sent again, and an arriving copy does not bring it back.
    await bell.dismiss(["n_0003"]);
    expect(f.dismisses).toHaveLength(1);
    bell.receive(entry(3));
    expect(ids(bell)).toEqual(["n_0002"]);
  });

  it("sends one the bell has not loaded (a pushed notification clicked before the list came)", () => {
    const f = fakeRequests();
    const bell = createBell(f.requests, message);
    void bell.dismiss(["n_0042"]);
    expect(f.dismisses[0]?.params).toEqual({ ids: ["n_0042"] });
  });

  it("puts them back with their counts and says why when the server refuses", async () => {
    const { f, bell } = await loaded([entry(3, { kind: "needs-you" }), entry(2), entry(1)], { unread: 3, needsYou: 1, more: false });
    const refused = bell.dismiss(["n_0003", "n_0001"]);
    expect([bell.state.unread, bell.state.needsYou]).toEqual([1, 0]);
    f.dismisses[0]?.reject(new Error("no"));
    await refused;
    expect(ids(bell)).toEqual(["n_0003", "n_0002", "n_0001"]);
    expect(bell.state).toMatchObject({ unread: 3, needsYou: 1, error: "no" });
    // Back for good: it can be removed again.
    void bell.dismiss(["n_0001"]);
    expect(f.dismisses).toHaveLength(2);
  });

  it("does not put back what another window removed while the refusal was on its way, nor count twice", async () => {
    const { f, bell } = await loaded([entry(2), entry(1)], { unread: 2, needsYou: 0, more: false });
    const refused = bell.dismiss(["n_0002", "n_0001"]);
    // The server's counts after: they still count n_0001, which it will refuse to remove.
    bell.applyDismissed({ ids: ["n_0002"], unread: 1, needsYou: 0 });
    f.dismisses[0]?.reject(new Error("no"));
    await refused;
    expect(ids(bell)).toEqual(["n_0001"]);
    expect(bell.state).toMatchObject({ unread: 1, error: "no" });
    // The counts are the server's to give: the first page is listed again.
    expect(f.lists).toHaveLength(2);
  });
});

describe("removals from any window", () => {
  it("takes the ids out and the server's counts", async () => {
    const { bell } = await loaded([entry(3), entry(2), entry(1)], { unread: 3, needsYou: 0, more: false });
    bell.applyDismissed({ ids: ["n_0002", "n_unknown"], unread: 1, needsYou: 0 });
    expect(ids(bell)).toEqual(["n_0003", "n_0001"]);
    expect(bell.state.unread).toBe(1);
    // Already gone: an arriving copy is not shown again.
    bell.receive(entry(2));
    expect(ids(bell)).toEqual(["n_0003", "n_0001"]);
  });
});

describe("removing a whole conversation", () => {
  it("takes its loaded entries, read or not, and the server those it has not loaded", async () => {
    const about = { conversation: "c_1", kind: "needs-you" } as const;
    const { f, bell } = await loaded([entry(4, about), entry(3, { conversation: "c_1", read: true }), entry(2), entry(1, { conversation: "c_2" })], { unread: 9, needsYou: 4, more: true });
    const removing = bell.dismissConversation("c_1");
    expect(f.dismisses[0]?.params).toEqual({ conversation: "c_1" });
    expect(ids(bell)).toEqual(["n_0002", "n_0001"]);
    expect([bell.state.unread, bell.state.needsYou]).toEqual([8, 3]);
    // One at a time: a second ask while it is on its way sends nothing.
    await bell.dismissConversation("c_1");
    expect(f.dismisses).toHaveLength(1);
    f.dismisses[0]?.resolve({ ids: ["n_0000", "n_0003", "n_0004"], unread: 6, needsYou: 2 });
    await removing;
    expect([bell.state.unread, bell.state.needsYou]).toEqual([6, 2]);
  });

  it("puts them back and lists again when refused", async () => {
    const { f, bell } = await loaded([entry(2, { conversation: "c_1" }), entry(1)], { unread: 5, needsYou: 0, more: true });
    const refused = bell.dismissConversation("c_1");
    f.dismisses[0]?.reject(new Error("socket closed"));
    await refused;
    expect(ids(bell)).toEqual(["n_0002", "n_0001"]);
    expect(bell.state.error).toBe("socket closed");
    // The counts are the server's: those of the page listed again.
    expect(f.lists).toHaveLength(2);
    f.lists[1]?.resolve({ notifications: [entry(2, { conversation: "c_1" }), entry(1)], unread: 5, needsYou: 0, more: true });
    await vi.waitFor(() => { expect(bell.state.unread).toBe(5); });
    expect(ids(bell)).toEqual(["n_0002", "n_0001"]);
  });

  it("removes the folded earlier ones too, a page on its way bringing none of it back but what arrived since", async () => {
    const about = { conversation: "c_1", kind: "turn-finished" } as const;
    const { f, bell } = await loaded([entry(3, about), entry(2, about), entry(4)], { unread: 3, needsYou: 0, more: false });
    // One row for c_1, one folded under it.
    expect(bellGroups(bell.state.entries, 5000)[0]?.rows.find((r) => r.entry.id === "n_0003")?.earlier).toHaveLength(1);
    expect(seenToDismiss(bell.state.entries, "c_1", new Set())).toEqual(["n_0003", "n_0002"]);
    const reload = bell.load();
    const removing = bell.dismissConversation("c_1");
    // Newer than the removal: it stays.
    bell.receive(entry(9, about));
    // The page was built before the removal: c_1's entries in it go, and its counts less them.
    f.lists[1]?.resolve({ notifications: [entry(9, about), entry(4), entry(3, about), entry(1, about)], unread: 4, needsYou: 0, more: false });
    await reload;
    expect(ids(bell)).toEqual(["n_0009", "n_0004"]);
    expect(bell.state.unread).toBe(2);
    f.dismisses[0]?.resolve({ ids: ["n_0001", "n_0002", "n_0003"], unread: 2, needsYou: 0 });
    await removing;
    expect(ids(bell)).toEqual(["n_0009", "n_0004"]);
  });
});

describe("pages on their way", () => {
  it("a first page built before a removal does not bring the entry back, nor count it", async () => {
    const { f, bell } = await loaded([entry(3), entry(2), entry(1)], { unread: 3, needsYou: 0, more: false });
    const reload = bell.load();
    const removing = bell.dismiss(["n_0002"]);
    f.lists[1]?.resolve({ notifications: [entry(3), entry(2), entry(1)], unread: 3, needsYou: 0, more: false });
    await reload;
    expect(ids(bell)).toEqual(["n_0003", "n_0001"]);
    expect(bell.state.unread).toBe(2);
    f.dismisses[0]?.resolve({ ids: ["n_0002"], unread: 2, needsYou: 0 });
    await removing;
  });

  it("an older page does not either", async () => {
    const { f, bell } = await loaded([entry(4), entry(3)], { unread: 4, needsYou: 0, more: true });
    const more = bell.loadMore();
    bell.applyDismissed({ ids: ["n_0002"], unread: 3, needsYou: 0 });
    f.lists[1]?.resolve({ notifications: [entry(2), entry(1)], unread: 4, needsYou: 0, more: false });
    await more;
    expect(ids(bell)).toEqual(["n_0004", "n_0003", "n_0001"]);
    expect(bell.state.unread).toBe(3);
  });

  it("everything loaded removed while older pages wait: the next one comes, paged from the oldest held", async () => {
    const { f, bell } = await loaded([entry(4), entry(3)], { unread: 6, needsYou: 0, more: true });
    void bell.dismiss(["n_0004", "n_0003"]);
    expect(bell.state.entries).toEqual([]);
    expect(f.lists[1]?.params).toEqual({ before: "n_0003", limit: 50 });
    f.dismisses[0]?.resolve({ ids: ["n_0003", "n_0004"], unread: 4, needsYou: 0 });
    f.lists[1]?.resolve({ notifications: [entry(2), entry(1)], unread: 4, needsYou: 0, more: true });
    await vi.waitFor(() => { expect(ids(bell)).toEqual(["n_0002", "n_0001"]); });
    expect(bell.state.more).toBe(true);
    // The cursor stays the oldest the pages brought, though it was removed.
    bell.applyDismissed({ ids: ["n_0002", "n_0001"], unread: 2, needsYou: 0 });
    expect(f.lists[2]?.params).toEqual({ before: "n_0001", limit: 50 });
    // A page of entries all removed meanwhile asks on; an empty one with `more` does not loop.
    bell.applyDismissed({ ids: ["n_0000"], unread: 2, needsYou: 0 });
    f.lists[2]?.resolve({ notifications: [entry(0)], unread: 2, needsYou: 0, more: true });
    await vi.waitFor(() => { expect(f.lists).toHaveLength(4); });
    expect(f.lists[3]?.params).toEqual({ before: "n_0000", limit: 50 });
    f.lists[3]?.resolve({ notifications: [], unread: 2, needsYou: 0, more: true });
    await vi.waitFor(() => { expect(bell.state.loadingMore).toBe(false); });
    expect(f.lists).toHaveLength(4);
  });

  it("a first page entirely removed meanwhile pages on from it", async () => {
    const f = fakeRequests();
    const bell = createBell(f.requests, message);
    const loading = bell.load();
    bell.applyDismissed({ ids: ["n_0005"], unread: 3, needsYou: 0 });
    f.lists[0]?.resolve({ notifications: [entry(5)], unread: 4, needsYou: 0, more: true });
    await loading;
    expect(bell.state.unread).toBe(3);
    expect(f.lists[1]?.params).toEqual({ before: "n_0005", limit: 50 });
  });
});
