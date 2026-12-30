// "Load older" in the Activity pane: pages from `activity.list` below the oldest entry known, the
// filters sent to the server, the live window patched alongside without duplicates or gaps.

import type { ActivityEntry } from "@bindings/ActivityEntry";
import type { ActivityListParams } from "@bindings/ActivityListParams";
import type { ActivityListResult } from "@bindings/ActivityListResult";
import type { ActivitySnapshot } from "@bindings/ActivitySnapshot";
import { createRoot, createSignal } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { describe, expect, it } from "vitest";
import { Topics } from "../src/api/topics";
import type { ActivityFilter } from "../src/state/activity";
import { createOlderActivity, mergeNewestFirst, oldestNumber, olderParams } from "../src/state/activityPaging";
import { FakeTransport, settle } from "./fakes";

function entry(number: number, over: Partial<ActivityEntry> = {}): ActivityEntry {
  return {
    number,
    at: 1_763_300_000_000 + number * 1000,
    workspace: "dev",
    plugin: "demo",
    interface: "http",
    target: `https://example.com:443/${number}`,
    outcome: "allowed",
    bytes: 0,
    count: 1,
    ...over,
  };
}

const range = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, i) => entry(from + i));

/** An `activity.list` whose answers the test gives, one by one. */
function pager() {
  const calls: { params: ActivityListParams; resolve: (r: ActivityListResult) => void; reject: (e: unknown) => void }[] = [];
  const request = (params: ActivityListParams) =>
    new Promise<ActivityListResult>((resolve, reject) => { calls.push({ params, resolve, reject }); });
  return { calls, request };
}

function setup(liveInit: ActivityEntry[], limit = 3) {
  const p = pager();
  const [live, setLive] = createSignal<readonly ActivityEntry[]>(liveInit);
  const [filter, setFilter] = createSignal<ActivityFilter>({ plugin: null, outcome: "all", type: "all" });
  const [slug, setSlug] = createSignal("dev");
  let dispose = () => {};
  const older = createRoot((d) => {
    dispose = d;
    return createOlderActivity({ slug, filter, live, request: p.request, messageOf: (e) => String(e), limit });
  });
  const all = () => mergeNewestFirst(live(), older.extra()).map((e) => e.number);
  return { ...p, older, live, setLive, setFilter, setSlug, all, dispose };
}

describe("activity paging helpers", () => {
  it("sends only the filters that are set", () => {
    expect(olderParams("dev", { plugin: null, outcome: "all", type: "all" }, 50, 200)).toEqual({ workspace: "dev", before: 50, limit: 200 });
    expect(olderParams("dev", { plugin: "demo", outcome: "refused", type: "all" }, 9, 10)).toEqual({
      workspace: "dev", before: 9, limit: 10, plugin: "demo", outcome: "refused",
    });
    // A type with its own interface is the server's `interface`; "plugin use" has none (the pane filters it).
    expect(olderParams("dev", { plugin: null, outcome: "all", type: "tool" }, 9, 10)).toEqual({ workspace: "dev", before: 9, limit: 10, interface: "tool" });
    expect(olderParams("dev", { plugin: null, outcome: "all", type: "plugin" }, 9, 10)).toEqual({ workspace: "dev", before: 9, limit: 10 });
  });

  it("merges by number, the first list's object winning, newest first", () => {
    const live = [entry(5), entry(4)];
    const merged = mergeNewestFirst(live, [entry(4), entry(3), entry(1)]);
    expect(merged.map((e) => e.number)).toEqual([5, 4, 3, 1]);
    expect(merged[1]).toBe(live[1]);
    expect(oldestNumber([entry(7)], [], [entry(2), entry(9)])).toBe(2);
    expect(oldestNumber([], [])).toBeNull();
  });
});

describe("createOlderActivity", () => {
  it("pages below the oldest known entry until a page comes back short", async () => {
    const t = setup(range(11, 15));
    t.older.load();
    expect(t.calls[0]?.params).toEqual({ workspace: "dev", before: 11, limit: 3 });
    expect(t.older.status()).toBe("loading");
    t.older.load(); // ignored while one is on its way
    expect(t.calls).toHaveLength(1);
    t.calls[0]?.resolve({ entries: [entry(10), entry(9), entry(8)] });
    await settle();
    expect(t.all()).toEqual([15, 14, 13, 12, 11, 10, 9, 8]);
    expect(t.older.done()).toBe(false);

    t.older.load();
    expect(t.calls[1]?.params.before).toBe(8);
    t.calls[1]?.resolve({ entries: [entry(7)] });
    await settle();
    expect(t.older.done()).toBe(true);
    t.older.load();
    expect(t.calls).toHaveLength(2);
    t.dispose();
  });

  it("keeps the entries that leave the live window while older ones are shown: no gap, no duplicate", async () => {
    const t = setup(range(11, 15));
    t.older.load();
    t.calls[0]?.resolve({ entries: [entry(10), entry(9), entry(8)] });
    await settle();
    // Two new entries push 11 and 12 out of the window of 5.
    t.setLive(range(13, 17));
    expect(t.all()).toEqual([17, 16, 15, 14, 13, 12, 11, 10, 9, 8]);
    t.older.load();
    expect(t.calls[1]?.params.before).toBe(8);
    t.dispose();
  });

  it("keeps what left the window as it was, though a resubscribe reuses the window's objects in place", async () => {
    const [store, setStore] = createStore<{ entries: ActivityEntry[] }>({ entries: range(11, 15) });
    const p = pager();
    let dispose = () => {};
    const older = createRoot((d) => {
      dispose = d;
      return createOlderActivity({ slug: () => "dev", filter: () => ({ plugin: null, outcome: "all", type: "all" }), live: () => store.entries, request: p.request, messageOf: String, limit: 3 });
    });
    older.load();
    p.calls[0]?.resolve({ entries: [entry(10)] });
    await settle();
    // A snapshot of 13..17 reconciled by position (ActivityEntry has no `id`): the first object
    // now reads 13, and 11, 12 have left the window.
    setStore("entries", reconcile(range(13, 17), { key: "id" }));
    expect(older.extra().map((e) => e.number)).toEqual([12, 11, 10]);
    expect(older.extra()[0]?.target).toBe("https://example.com:443/12");
    dispose();
  });

  it("holds, besides the pages, only what left the window, not what is still in it", async () => {
    const t = setup(range(11, 15));
    t.older.load();
    t.calls[0]?.resolve({ entries: [entry(10)] });
    await settle();
    for (let n = 16; n <= 60; n += 1) t.setLive(range(n - 4, n));
    expect(t.older.extra().map((e) => e.number)).toEqual([...range(11, 55).map((e) => e.number).reverse(), 10]);
    t.dispose();
  });

  it("sends the filters, and drops the pages when a filter or the workspace changes", async () => {
    const t = setup(range(11, 15));
    t.setFilter({ plugin: "demo", outcome: "refused", type: "all" });
    t.older.load();
    expect(t.calls[0]?.params).toEqual({ workspace: "dev", before: 11, limit: 3, plugin: "demo", outcome: "refused" });
    t.calls[0]?.resolve({ entries: [entry(4, { outcome: "refused" })] });
    await settle();
    expect(t.older.extra().map((e) => e.number)).toContain(4);
    expect(t.older.done()).toBe(true);

    t.setFilter({ plugin: null, outcome: "all", type: "all" });
    expect(t.older.extra()).toEqual([]);
    expect(t.older.done()).toBe(false);

    // An answer for the previous workspace is dropped.
    t.older.load();
    t.setSlug("other");
    t.calls[1]?.resolve({ entries: [entry(10)] });
    await settle();
    expect(t.older.extra()).toEqual([]);
    expect(t.older.status()).toBe("idle");
    t.dispose();
  });

  it("shows a failure and lets the person try again", async () => {
    const t = setup(range(11, 15));
    t.older.load();
    t.calls[0]?.reject("socket closed");
    await settle();
    expect(t.older.status()).toBe("error");
    expect(t.older.error()).toBe("socket closed");
    t.older.load();
    expect(t.calls[1]?.params.before).toBe(11);
    t.dispose();
  });
});

describe("the live window's slots", () => {
  it("takes the next slot whatever the numbers: a window seeded from the store at start", async () => {
    const transport = new FakeTransport();
    const frames: (() => void)[] = [];
    const topics = new Topics(transport, (fn) => frames.push(fn));
    const T = "workspace/dev/activity";
    const handle = topics.acquire<ActivitySnapshot>(T);
    // Numbers 7 and 8 at slots 0 and 1: not `(number - 1) % capacity`.
    transport.of("sub")[0]?.resolve({ topic: T, seq: 1, snapshot: { entries: [entry(7), entry(8)], capacity: 3 } });
    await settle();
    transport.push({ topic: T, seq: 2, ops: [{ op: "set", path: ["entries", 2], value: entry(9) }] });
    transport.push({ topic: T, seq: 3, ops: [{ op: "set", path: ["entries", 0], value: entry(10) }] });
    for (const fn of frames.splice(0)) fn();
    expect(handle.state.data?.entries.map((e) => e.number)).toEqual([10, 8, 9]);
    expect(topics.resubscribes).toBe(0);
  });
});
