// The bell's Delete all (state/bell.ts, bellScope.ts): every entry, one workspace's or those
// outside any, through the newest loaded; shown at once with the counts, one at a time, a page on
// its way bringing none back, an entry arriving after the press staying, put back when refused, and
// no older page asked while every entry is being deleted.

import type { NotificationParams } from "@bindings/NotificationParams";
import { describe, expect, it, vi } from "vitest";
import { createBell } from "../src/state/bell";
import { clearParams, clearScopeOf, clearable, inClearScope } from "../src/state/bellScope";
import { ALL_WORKSPACES, NO_WORKSPACE } from "../src/state/bellRows";
import { entry, fakeRequests, ids } from "./bellFakes";

const message = (e: unknown) => (e instanceof Error ? e.message : "?");

/** An entry outside any workspace. */
function outside(n: number, more: Partial<NotificationParams> = {}): NotificationParams {
  const e = entry(n, more);
  delete e.workspace;
  return e;
}

async function loaded(entries: NotificationParams[], counts: { unread: number; needsYou: number; more: boolean }) {
  const f = fakeRequests();
  const bell = createBell(f.requests, message);
  const loading = bell.load();
  f.lists[0]?.resolve({ notifications: entries, ...counts });
  await loading;
  return { f, bell };
}

describe("the scope", () => {
  it("follows the workspace picker and says what to send", () => {
    expect(clearScopeOf(ALL_WORKSPACES)).toEqual({ kind: "all" });
    expect(clearScopeOf(NO_WORKSPACE)).toEqual({ kind: "outside" });
    expect(clearScopeOf("dev")).toEqual({ kind: "workspace", workspace: "dev" });
    expect(clearParams({ kind: "all" }, "n_1")).toEqual({ through: "n_1" });
    expect(clearParams({ kind: "outside" }, "n_1")).toEqual({ through: "n_1", outsideWorkspaces: true });
    expect(clearParams({ kind: "workspace", workspace: "dev" }, "n_1")).toEqual({ through: "n_1", workspace: "dev" });
    expect(inClearScope({ kind: "outside" }, entry(1))).toBe(false);
    expect(inClearScope({ kind: "outside" }, outside(1))).toBe(true);
  });

  it("has something to clear with an entry loaded there or older ones on the server, never while one runs", () => {
    const dev = { kind: "workspace", workspace: "dev" } as const;
    const mkt = { kind: "workspace", workspace: "mkt" } as const;
    expect(clearable({ entries: [entry(1)], more: false }, dev)).toBe(true);
    expect(clearable({ entries: [entry(1)], more: false }, mkt)).toBe(false);
    expect(clearable({ entries: [entry(1)], more: false }, { kind: "outside" })).toBe(false);
    expect(clearable({ entries: [], more: true }, mkt)).toBe(true);
    expect(clearable({ entries: [], more: false }, { kind: "all" })).toBe(false);
    expect(clearable({ entries: [entry(1)], more: true, clearing: true }, dev)).toBe(false);
  });
});

describe("Delete all of every workspace", () => {
  it("takes everything at once through the newest loaded, asks no older page, and keeps what arrives after", async () => {
    const { f, bell } = await loaded([entry(4, { kind: "needs-you" }), entry(3, { workspace: "mkt", read: true }), outside(2)], { unread: 9, needsYou: 4, more: true });
    const removing = bell.dismissAll({ kind: "all" });
    expect(f.dismisses[0]?.params).toEqual({ through: "n_0004" });
    expect(ids(bell)).toEqual([]);
    expect(bell.state).toMatchObject({ unread: 0, needsYou: 0, clearing: true });
    // Every older page is being deleted: none is asked.
    expect(f.lists).toHaveLength(1);
    await bell.loadMore();
    expect(f.lists).toHaveLength(1);
    // One at a time.
    await bell.dismissAll({ kind: "all" });
    expect(f.dismisses).toHaveLength(1);
    // Newer than the press: it stays. An older copy of one deleted does not come back.
    bell.receive(entry(5));
    bell.receive(entry(1));
    expect(ids(bell)).toEqual(["n_0005"]);
    expect(bell.state.unread).toBe(1);
    f.dismisses[0]?.resolve({ ids: ["n_0001", "n_0002", "n_0003", "n_0004"], unread: 1, needsYou: 0 });
    await removing;
    expect(ids(bell)).toEqual(["n_0005"]);
    expect(bell.state).toMatchObject({ unread: 1, needsYou: 0, more: false, clearing: false });
    // None is left older: no page, and none comes back with a copy.
    await bell.loadMore();
    expect(f.lists).toHaveLength(1);
    bell.receive(entry(0));
    expect(ids(bell)).toEqual(["n_0005"]);
  });

  it("an older page on its way brings none back and says no more are left", async () => {
    const { f, bell } = await loaded([entry(4), entry(3)], { unread: 6, needsYou: 0, more: true });
    const more = bell.loadMore();
    const removing = bell.dismissAll({ kind: "all" });
    f.dismisses[0]?.resolve({ ids: ["n_0001", "n_0002", "n_0003", "n_0004"], unread: 0, needsYou: 0 });
    await removing;
    f.lists[1]?.resolve({ notifications: [entry(2), entry(1)], unread: 6, needsYou: 0, more: true });
    await more;
    expect(ids(bell)).toEqual([]);
    expect(bell.state.more).toBe(false);
    // A first page built before the removal neither.
    const reload = bell.load();
    f.lists[2]?.resolve({ notifications: [entry(4), entry(3)], unread: 2, needsYou: 0, more: true });
    await reload;
    expect(ids(bell)).toEqual([]);
    expect(bell.state.more).toBe(false);
    expect(f.lists).toHaveLength(3);
  });

  it("sends nothing with nothing loaded", async () => {
    const f = fakeRequests();
    const bell = createBell(f.requests, message);
    await bell.dismissAll({ kind: "all" });
    expect(f.dismisses).toHaveLength(0);
  });
});

describe("Delete all of one workspace", () => {
  it("takes its entries, read or not, and leaves the others'", async () => {
    const { f, bell } = await loaded([entry(4, { workspace: "mkt" }), entry(3), entry(2, { read: true }), outside(1)], { unread: 7, needsYou: 0, more: false });
    const removing = bell.dismissAll({ kind: "workspace", workspace: "dev" });
    // Through the newest of the whole bell, of another workspace though it is.
    expect(f.dismisses[0]?.params).toEqual({ through: "n_0004", workspace: "dev" });
    expect(ids(bell)).toEqual(["n_0004", "n_0001"]);
    expect(bell.state.unread).toBe(6);
    // One of dev's arriving after the press stays.
    bell.receive(entry(5));
    f.dismisses[0]?.resolve({ ids: ["n_0000", "n_0002", "n_0003"], unread: 3, needsYou: 0 });
    await removing;
    expect(ids(bell)).toEqual(["n_0005", "n_0004", "n_0001"]);
    expect(bell.state).toMatchObject({ unread: 3, clearing: false });
  });

  it("an older page on its way brings back the other workspaces' entries only", async () => {
    const { f, bell } = await loaded([entry(4), entry(3, { workspace: "mkt" })], { unread: 6, needsYou: 0, more: true });
    const more = bell.loadMore();
    const removing = bell.dismissAll({ kind: "workspace", workspace: "dev" });
    f.lists[1]?.resolve({ notifications: [entry(2), entry(1, { workspace: "mkt" })], unread: 6, needsYou: 0, more: false });
    await more;
    expect(ids(bell)).toEqual(["n_0003", "n_0001"]);
    f.dismisses[0]?.resolve({ ids: ["n_0002", "n_0004"], unread: 2, needsYou: 0 });
    await removing;
    expect(ids(bell)).toEqual(["n_0003", "n_0001"]);
    expect(bell.state.unread).toBe(2);
  });

  it("everything loaded was its: the older pages still come for the other workspaces", async () => {
    const { f, bell } = await loaded([entry(4), entry(3)], { unread: 6, needsYou: 0, more: true });
    void bell.dismissAll({ kind: "workspace", workspace: "dev" });
    expect(f.lists[1]?.params).toEqual({ before: "n_0003", limit: 50 });
    f.lists[1]?.resolve({ notifications: [entry(2), entry(1, { workspace: "mkt" })], unread: 6, needsYou: 0, more: false });
    await vi.waitFor(() => { expect(ids(bell)).toEqual(["n_0001"]); });
  });
});

describe("Delete all outside any workspace", () => {
  it("takes only the entries with no workspace", async () => {
    const { f, bell } = await loaded([outside(3, { kind: "needs-you" }), entry(2), outside(1, { read: true })], { unread: 2, needsYou: 1, more: false });
    const removing = bell.dismissAll({ kind: "outside" });
    expect(f.dismisses[0]?.params).toEqual({ through: "n_0003", outsideWorkspaces: true });
    expect(ids(bell)).toEqual(["n_0002"]);
    expect([bell.state.unread, bell.state.needsYou]).toEqual([1, 0]);
    // A page on its way: the outside ones in it go, dev's stays.
    const reload = bell.load();
    f.lists[1]?.resolve({ notifications: [outside(3), entry(2), outside(1)], unread: 3, needsYou: 1, more: false });
    await reload;
    expect(ids(bell)).toEqual(["n_0002"]);
    f.dismisses[0]?.resolve({ ids: ["n_0001", "n_0003"], unread: 1, needsYou: 0 });
    await removing;
    expect(ids(bell)).toEqual(["n_0002"]);
  });
});

describe("a refused Delete all", () => {
  it("puts the entries back, says why, lists again, and can be pressed again", async () => {
    const { f, bell } = await loaded([entry(3), entry(2, { workspace: "mkt" }), entry(1)], { unread: 5, needsYou: 0, more: true });
    const refused = bell.dismissAll({ kind: "all" });
    expect(ids(bell)).toEqual([]);
    f.dismisses[0]?.reject(new Error("socket closed"));
    await refused;
    expect(ids(bell)).toEqual(["n_0003", "n_0002", "n_0001"]);
    expect(bell.state).toMatchObject({ error: "socket closed", clearing: false });
    expect(f.lists).toHaveLength(2);
    f.lists[1]?.resolve({ notifications: [entry(3), entry(2, { workspace: "mkt" }), entry(1)], unread: 5, needsYou: 0, more: true });
    await vi.waitFor(() => { expect(bell.state.unread).toBe(5); });
    expect(bell.state.more).toBe(true);
    void bell.dismissAll({ kind: "workspace", workspace: "mkt" });
    expect(f.dismisses[1]?.params).toEqual({ through: "n_0003", workspace: "mkt" });
  });
});
