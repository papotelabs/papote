// Subscriptions against notices that come late, twice, out of order, for no topic, or with ops
// that would reach outside the snapshot; snapshots that answer a released or older `sub`.

import { createEffect, createRoot } from "solid-js";
import { afterEach, describe, expect, it } from "vitest";
import { codes } from "../src/api/rpc";
import { Topics } from "../src/api/topics";
import { FakeTransport, settle } from "./fakes";

interface Snap {
  text: string;
  list: string[];
  items: Record<string, { id: string; v: number }>;
}

const T = "conversation/c_1";
const snap = (text = "a", list: string[] = []): Snap => ({ text, list, items: {} });
const append = (seq: number, text: string, topic = T) => ({ topic, seq, ops: [{ op: "append" as const, path: ["text"], text }] });

function setup() {
  const transport = new FakeTransport();
  const frames: (() => void)[] = [];
  const topics = new Topics(transport, (fn) => frames.push(fn));
  const frame = () => {
    for (const fn of frames.splice(0)) fn();
  };
  return { transport, topics, frame, frames };
}

async function loaded(seq = 1, data: Snap = snap()) {
  const t = setup();
  const handle = t.topics.acquire<Snap>(T);
  t.transport.of("sub")[0]?.resolve({ topic: T, seq, snapshot: data });
  await settle();
  return { ...t, handle };
}

const proto = Object.prototype as unknown as Record<string, unknown>;
afterEach(() => {
  Reflect.deleteProperty(proto, "polluted");
});

describe("Topics: notices out of line", () => {
  it("ignores notices for a topic nobody holds, and for one released", async () => {
    const { transport, topics, frame, handle } = await loaded();
    expect(() => { transport.push(append(2, "x", "conversation/c_nobody")); }).not.toThrow();
    handle.release();
    transport.push(append(2, "x"));
    frame();
    expect(transport.of("sub")).toHaveLength(1);
    expect(topics.resubscribes).toBe(0);
  });

  it("applies a notice repeated with the same seq once", async () => {
    const { transport, frame, handle } = await loaded();
    transport.push(append(2, "b"));
    transport.push(append(2, "b"));
    frame();
    transport.push(append(2, "b"));
    frame();
    expect(handle.state.data?.text).toBe("ab");
  });

  it("resubscribes once for a notice ahead of its turn, then drops the late one the snapshot holds", async () => {
    const { transport, topics, frame, handle } = await loaded();
    transport.push(append(3, "c")); // 2 is missing
    transport.push(append(2, "b")); // comes late, while the new snapshot loads
    transport.push(append(4, "d"));
    expect(transport.of("sub")).toHaveLength(2);
    expect(topics.resubscribes).toBe(1);
    transport.of("sub")[1]?.resolve({ topic: T, seq: 3, snapshot: snap("abc") });
    await settle();
    frame();
    expect(handle.state.data?.text).toBe("abcd");
    expect(transport.of("sub")).toHaveLength(2);
  });

  it("sends one sub for a flood of notices while a snapshot loads", async () => {
    const { transport, frame, handle } = await loaded();
    transport.push(append(5, "x")); // gap: resubscribe
    for (let seq = 1; seq <= 2_000; seq++) transport.push(append(seq, "."));
    expect(transport.of("sub")).toHaveLength(2);
    transport.of("sub")[1]?.resolve({ topic: T, seq: 1_990, snapshot: snap("fresh") });
    await settle();
    frame();
    expect(handle.state.data?.text).toBe("fresh..........");
    expect(transport.of("sub")).toHaveLength(2);
  });

  it("drops a notice with a fractional or a far-off seq as a gap, not as data", async () => {
    const { transport, topics, frame, handle } = await loaded();
    transport.push(append(1.5, "x"));
    frame();
    expect(handle.state.data?.text).toBe("a");
    expect(topics.resubscribes).toBe(1);
  });
});

describe("Topics: ops that do not fit", () => {
  it("resubscribes rather than pollute Object.prototype through the store", async () => {
    const { transport, frame, handle } = await loaded();
    transport.push({ topic: T, seq: 2, ops: [{ op: "set", path: ["__proto__", "polluted"], value: true }] });
    transport.push({ topic: T, seq: 3, ops: [{ op: "set", path: ["items", "__proto__", "polluted"], value: true }] });
    frame();
    expect(proto.polluted).toBeUndefined();
    expect(({} as Record<string, unknown>).polluted).toBeUndefined();
    expect(transport.of("sub")).toHaveLength(2);
    expect(handle.state.status).toBe("ready");
  });

  it("keeps a snapshot's own __proto__ key as data, on the first snapshot and a later one", async () => {
    const { transport, handle } = await loaded(1, JSON.parse('{"text":"a","list":[],"items":{},"__proto__":{"polluted":1}}') as Snap);
    transport.becomeReady(); // a reconnect: a second snapshot reconciles over the first
    transport.of("sub")[1]?.resolve({
      topic: T,
      seq: 9,
      snapshot: JSON.parse('{"text":"b","list":[],"items":{},"__proto__":{"polluted":2}}') as Snap,
    });
    await settle();
    expect(handle.state.data?.text).toBe("b");
    expect(proto.polluted).toBeUndefined();
  });

  it("drops the rest of a frame's ops after a misfit and takes a fresh snapshot", async () => {
    const { transport, frame, handle } = await loaded();
    transport.push(append(2, "b"));
    transport.push({ topic: T, seq: 3, ops: [{ op: "append", path: ["list", 4], text: "x" }] });
    transport.push(append(4, "d"));
    frame();
    expect(transport.of("sub")).toHaveLength(2);
    transport.of("sub")[1]?.resolve({ topic: T, seq: 4, snapshot: snap("server") });
    await settle();
    frame();
    expect(handle.state.data?.text).toBe("server");
  });

  it("grows a list to 10,000 items and empties it", async () => {
    const { transport, frame, handle } = await loaded();
    const ops = Array.from({ length: 10_000 }, (_, i) => ({ op: "set" as const, path: ["list", i], value: `i${i}` }));
    transport.push({ topic: T, seq: 2, ops });
    frame();
    expect(handle.state.data?.list.length).toBe(10_000);
    transport.push({ topic: T, seq: 3, ops: [{ op: "set", path: ["list"], value: [] }] });
    frame();
    expect(handle.state.data?.list).toEqual([]);
  });
});

describe("Topics: keys the store skips (constructor, prototype, an own __proto__)", () => {
  // Solid's reconcile and path setter skip these keys without a word: a view kept the old value.
  const json = (text: string) => JSON.parse(text) as Snap;
  const raw = (handle: { state: { data: unknown } }) => JSON.parse(JSON.stringify(handle.state.data)) as unknown;
  const intact = (value: unknown) => {
    expect(proto.polluted).toBeUndefined();
    expect(({} as Record<string, unknown>).polluted).toBeUndefined();
    expect(typeof Object.prototype.constructor).toBe("function");
    for (const node of [value, ...Object.values(value as Record<string, unknown>)]) {
      if (typeof node === "object" && node !== null && !Array.isArray(node)) expect(Object.getPrototypeOf(node)).toBe(Object.prototype);
    }
  };

  it("sets through a path that holds constructor or prototype, as plain keys", async () => {
    const { transport, frame, handle, topics } = await loaded(1, json('{"text":"a","list":[],"items":{"constructor":{"x":{"v":1}},"prototype":{"y":{"v":1}}}}'));
    transport.push({ topic: T, seq: 2, ops: [
      { op: "set", path: ["items", "constructor", "x"], value: { v: 2 } },
      { op: "set", path: ["items", "prototype", "y"], value: { v: 2 } },
      { op: "set", path: ["items", "constructor", "prototype"], value: { v: 2 } },
    ] });
    frame();
    expect(raw(handle)).toMatchObject({ items: { constructor: { x: { v: 2 }, prototype: { v: 2 } }, prototype: { y: { v: 2 } } } });
    expect(topics.resubscribes).toBe(0);
    intact(handle.state.data?.items);
  });

  it("keeps those keys, and an own __proto__, of an object set over an object, as data", async () => {
    const { transport, frame, handle } = await loaded(1, json('{"text":"a","list":[],"items":{"constructor":{"x":1},"a":{"id":"a","v":1}}}'));
    const value: unknown = JSON.parse('{"constructor":{"x":2},"prototype":{"p":1},"__proto__":{"polluted":1},"a":{"id":"a","v":2,"__proto__":{"polluted":2}}}');
    transport.push({ topic: T, seq: 2, ops: [{ op: "set", path: ["items"], value }] });
    frame();
    expect(raw(handle)).toMatchObject({ items: JSON.parse(JSON.stringify(value)) as object });
    expect(Object.keys(handle.state.data?.items ?? {})).toEqual(["constructor", "prototype", "__proto__", "a"]);
    intact(handle.state.data?.items);
  });

  it("replaces a snapshot whose keys the store skips whole, with nothing of the old one left", async () => {
    const { transport, handle } = await loaded(1, json('{"text":"a","list":[],"items":{"constructor":{"x":1},"prototype":{"p":1}}}'));
    transport.becomeReady();
    transport.of("sub")[1]?.resolve({ topic: T, seq: 5, snapshot: json('{"text":"b","list":[],"items":{"constructor":{"z":1}},"__proto__":{"polluted":1}}') });
    await settle();
    expect(raw(handle)).toEqual({ text: "b", list: [], items: { constructor: { z: 1 } }, ["__proto__"]: { polluted: 1 } });
    // The next snapshot holds none of them: the old own __proto__ key goes too.
    transport.becomeReady();
    transport.of("sub")[2]?.resolve({ topic: T, seq: 6, snapshot: snap("c") });
    await settle();
    expect(raw(handle)).toEqual(snap("c"));
    expect(Object.hasOwn(handle.state.data ?? {}, "__proto__")).toBe(false);
    intact(handle.state.data);
  });

  it("still reconciles an object with none of them, keeping its identity", async () => {
    const { transport, frame, handle } = await loaded(1, { text: "a", list: [], items: { a: { id: "a", v: 1 } } });
    const before = handle.state.data?.items;
    transport.push({ topic: T, seq: 2, ops: [{ op: "set", path: ["items"], value: { a: { id: "a", v: 2 } } }] });
    frame();
    expect(handle.state.data?.items).toBe(before);
    expect(handle.state.data?.items.a?.v).toBe(2);
  });
});

describe("Topics: answers to a sub that no longer counts", () => {
  it("ignores a snapshot that comes after the view released the topic", async () => {
    const { transport, topics } = setup();
    const gone = topics.acquire<Snap>(T);
    gone.release();
    expect(transport.of("unsub")).toHaveLength(1);
    transport.of("sub")[0]?.resolve({ topic: T, seq: 1, snapshot: snap("stale") });
    await settle();
    expect(gone.state.status).toBe("loading");

    const again = topics.acquire<Snap>(T);
    expect(again.state.data).toBeUndefined();
    transport.of("sub")[1]?.resolve({ topic: T, seq: 2, snapshot: snap("fresh") });
    await settle();
    expect(again.state.data?.text).toBe("fresh");
  });

  it("ignores the older of two subs when both answer, whatever their order", async () => {
    const { transport, topics } = setup();
    const handle = topics.acquire<Snap>(T);
    transport.becomeReady(); // a reconnect before the first sub answered
    transport.of("sub")[1]?.resolve({ topic: T, seq: 10, snapshot: snap("new") });
    await settle();
    transport.of("sub")[0]?.resolve({ topic: T, seq: 1, snapshot: snap("old") });
    await settle();
    expect(handle.state.data?.text).toBe("new");
  });

  it("ignores an older sub's error after a newer one succeeded", async () => {
    const { transport, topics } = setup();
    const handle = topics.acquire<Snap>(T);
    transport.becomeReady();
    transport.of("sub")[1]?.resolve({ topic: T, seq: 1, snapshot: snap() });
    await settle();
    transport.of("sub")[0]?.reject(new Error("late"));
    await settle();
    expect(handle.state.status).toBe("ready");
  });

  it("stays loading when the socket drops during sub, and subscribes again on hello", async () => {
    const { transport, topics } = setup();
    const handle = topics.acquire<Snap>(T);
    transport.ready = false;
    transport.dropAll();
    await settle();
    expect(handle.state.status).toBe("loading");
    expect(handle.state.error).toBeNull();
    transport.becomeReady();
    expect(transport.of("sub")).toHaveLength(2);
  });

  it("says why when sub fails with something that is not an RpcFailure", async () => {
    const { transport, topics } = setup();
    const handle = topics.acquire<Snap>(T);
    transport.of("sub")[0]?.reject(new TypeError("boom"));
    await settle();
    expect(handle.state).toMatchObject({ status: "error", error: "The subscription failed.", errorCode: null });
  });

  it("recovers from an error on the next hello", async () => {
    const { transport, topics } = setup();
    const handle = topics.acquire<Snap>(T);
    transport.failLast("sub", codes.internal, "store locked");
    await settle();
    expect(handle.state.status).toBe("error");
    transport.becomeReady();
    transport.of("sub")[1]?.resolve({ topic: T, seq: 1, snapshot: snap() });
    await settle();
    expect(handle.state).toMatchObject({ status: "ready", error: null, errorCode: null });
  });

  it("does not run a frame scheduled for a topic released meanwhile", async () => {
    const { transport, frames, handle } = await loaded();
    transport.push(append(2, "b"));
    expect(frames).toHaveLength(1);
    handle.release();
    expect(() => { for (const fn of frames.splice(0)) fn(); }).not.toThrow();
    expect(handle.state.data?.text).toBe("a");
  });

  it("swallows a failed unsub", async () => {
    const { transport, handle } = await loaded();
    handle.release();
    transport.failLast("unsub", codes.notFound, "not subscribed");
    await settle();
    expect(transport.of("unsub")).toHaveLength(1);
  });

  it("sends no unsub while disconnected", async () => {
    const { transport, handle } = await loaded();
    transport.ready = false;
    handle.release();
    expect(transport.of("unsub")).toHaveLength(0);
  });
});

describe("Topics: many views", () => {
  it("shares one sub among a hundred holders and unsubscribes after the last", async () => {
    const { transport, topics } = setup();
    const handles = Array.from({ length: 100 }, () => topics.acquire<Snap>(T));
    expect(transport.of("sub")).toHaveLength(1);
    for (const h of handles.slice(0, 99)) { h.release(); h.release(); }
    expect(transport.of("unsub")).toHaveLength(0);
    handles[99]?.release();
    expect(transport.of("unsub")).toHaveLength(1);
    await settle();
  });

  it("notifies a reader once per frame however many chunks arrive", async () => {
    const { transport, frame, handle } = await loaded();
    let runs = 0;
    const seen: number[] = [];
    const dispose = createRoot((d) => {
      createEffect(() => { seen.push(handle.state.data?.text.length ?? 0); runs += 1; });
      return d;
    });
    for (let seq = 2; seq < 502; seq++) transport.push(append(seq, "x"));
    frame();
    expect(runs).toBe(2);
    expect(seen).toEqual([1, 501]);
    expect(handle.state.data?.text.length).toBe(501);
    dispose();
  });
});
