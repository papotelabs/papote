import { createEffect, createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { codes } from "../src/api/rpc";
import { Topics } from "../src/api/topics";
import { FakeTransport, settle } from "./fakes";

interface Snap {
  conversation: { state: string };
  messages: Record<string, { id: string; blocks: { type: string; text: string }[] }>;
}

const T = "conversation/c_1";

function snapshot(text = ""): Snap {
  return {
    conversation: { state: "your-turn" },
    messages: text ? { m_1: { id: "m_1", blocks: [{ type: "text", text }] } } : {},
  };
}

/** Runs scheduled flushes at once, as a frame would. */
function setup() {
  const transport = new FakeTransport();
  const frames: (() => void)[] = [];
  const topics = new Topics(transport, (fn) => frames.push(fn));
  const frame = () => {
    for (const fn of frames.splice(0)) fn();
  };
  return { transport, topics, frame };
}

describe("Topics", () => {
  it("loads the snapshot, then applies patches in seq order once per frame", async () => {
    const { transport, topics, frame } = setup();
    const handle = topics.acquire<Snap>(T);
    expect(handle.state.status).toBe("loading");
    transport.of("sub")[0]?.resolve({ topic: T, seq: 7, snapshot: snapshot("Hel") });
    await settle();
    expect(handle.state.status).toBe("ready");

    transport.push({ topic: T, seq: 8, ops: [{ op: "append", path: ["messages", "m_1", "blocks", 0, "text"], text: "lo" }] });
    transport.push({ topic: T, seq: 9, ops: [{ op: "set", path: ["conversation", "state"], value: "working" }] });
    expect(handle.state.data?.messages.m_1?.blocks[0]?.text).toBe("Hel"); // not before the frame
    frame();
    expect(handle.state.data?.messages.m_1?.blocks[0]?.text).toBe("Hello");
    expect(handle.state.data?.conversation.state).toBe("working");
  });

  it("stores a turn's record from its `set` and lets a view peek at a held snapshot", async () => {
    const { transport, topics, frame } = setup();
    expect(topics.peek(T)).toBeUndefined();
    const handle = topics.acquire<Snap & { turns: Record<string, { startedAt: number; endedAt?: number }> }>(T);
    expect(topics.peek(T)).toBeUndefined(); // held, not loaded yet
    transport.of("sub")[0]?.resolve({ topic: T, seq: 1, snapshot: { ...snapshot(), turns: {} } });
    await settle();
    transport.push({ topic: T, seq: 2, ops: [{ op: "set", path: ["turns", "r_1"], value: { startedAt: 10 } }] });
    transport.push({ topic: T, seq: 3, ops: [{ op: "set", path: ["turns", "r_1"], value: { startedAt: 10, endedAt: 41_010 } }] });
    frame();
    expect(handle.state.data?.turns.r_1).toEqual({ startedAt: 10, endedAt: 41_010 });
    expect(topics.peek(T)).toBe(handle.state.data);
  });

  it("ignores patches already in the snapshot and resubscribes on a gap", async () => {
    const { transport, topics, frame } = setup();
    const handle = topics.acquire<Snap>(T);
    transport.of("sub")[0]?.resolve({ topic: T, seq: 3, snapshot: snapshot("a") });
    await settle();

    transport.push({ topic: T, seq: 3, ops: [{ op: "append", path: ["messages", "m_1", "blocks", 0, "text"], text: "dup" }] });
    transport.push({ topic: T, seq: 5, ops: [{ op: "append", path: ["messages", "m_1", "blocks", 0, "text"], text: "lost" }] });
    frame();
    expect(handle.state.data?.messages.m_1?.blocks[0]?.text).toBe("a");
    expect(transport.of("sub")).toHaveLength(2);
    expect(topics.resubscribes).toBe(1);

    // A notice arriving while the fresh snapshot loads waits for it, then applies if newer.
    transport.push({ topic: T, seq: 10, ops: [{ op: "append", path: ["messages", "m_1", "blocks", 0, "text"], text: "!" }] });
    transport.of("sub")[1]?.resolve({ topic: T, seq: 9, snapshot: snapshot("abc") });
    await settle();
    frame();
    expect(handle.state.data?.messages.m_1?.blocks[0]?.text).toBe("abc!");
  });

  it("treats an op that does not fit as a lost patch", async () => {
    const { transport, topics, frame } = setup();
    topics.acquire<Snap>(T);
    transport.of("sub")[0]?.resolve({ topic: T, seq: 1, snapshot: snapshot() });
    await settle();
    transport.push({ topic: T, seq: 2, ops: [{ op: "append", path: ["messages", "m_9", "blocks", 0, "text"], text: "x" }] });
    frame();
    expect(transport.of("sub")).toHaveLength(2);
  });

  it("shares one subscription and unsubscribes when the last view releases it", async () => {
    const { transport, topics } = setup();
    const a = topics.acquire<Snap>(T);
    const b = topics.acquire<Snap>(T);
    expect(transport.of("sub")).toHaveLength(1);
    a.release();
    a.release();
    expect(transport.of("unsub")).toHaveLength(0);
    b.release();
    expect(transport.of("unsub")).toHaveLength(1);
    await settle();
  });

  it("reports a topic that does not exist", async () => {
    const { transport, topics } = setup();
    const handle = topics.acquire<Snap>("conversation/c_nope");
    transport.failLast("sub", codes.notFound, "no such conversation");
    await settle();
    expect(handle.state.status).toBe("error");
    expect(handle.state.errorCode).toBe(codes.notFound);
  });

  it("after a gap whose resubscription is not found, shows the error; refresh brings it back", async () => {
    const { transport, topics, frame } = setup();
    const handle = topics.acquire<Snap>(T);
    transport.of("sub")[0]?.resolve({ topic: T, seq: 1, snapshot: snapshot("a") });
    await settle();
    expect(handle.state.status).toBe("ready");

    // The conversation was deleted: a notice that skips a seq, then the fresh `sub` fails.
    transport.push({ topic: T, seq: 3, ops: [] });
    frame();
    expect(transport.of("sub")).toHaveLength(2);
    transport.failLast("sub", codes.notFound, "no such conversation");
    await vi.waitFor(() => { expect(handle.state.status).toBe("error"); });
    expect(handle.state.errorCode).toBe(codes.notFound);

    // It was restored: refresh subscribes again, whatever the topic shows.
    topics.refresh((topic) => topic === T);
    expect(transport.of("sub")).toHaveLength(3);
    transport.of("sub")[2]?.resolve({ topic: T, seq: 5, snapshot: snapshot("back") });
    await vi.waitFor(() => { expect(handle.state.status).toBe("ready"); });
    expect(handle.state.errorCode).toBeNull();
    expect(handle.state.error).toBeNull();
    expect(handle.state.data?.messages.m_1?.blocks[0]?.text).toBe("back");
  });

  it("subscribes once ready, and again after a reconnect, keeping the old data meanwhile", async () => {
    const { transport, topics } = setup();
    transport.ready = false;
    const handle = topics.acquire<Snap>(T);
    expect(transport.of("sub")).toHaveLength(0);
    transport.becomeReady();
    transport.of("sub")[0]?.resolve({ topic: T, seq: 1, snapshot: snapshot("old") });
    await settle();

    transport.ready = false; // the socket dropped
    transport.becomeReady();
    expect(transport.of("sub")).toHaveLength(2);
    expect(handle.state.status).toBe("ready");
    expect(handle.state.data?.messages.m_1?.blocks[0]?.text).toBe("old");
    transport.of("sub")[1]?.resolve({ topic: T, seq: 40, snapshot: snapshot("new") });
    await settle();
    expect(handle.state.data?.messages.m_1?.blocks[0]?.text).toBe("new");
  });

  it("notifies only the streamed text on an append, not other messages or the header", async () => {
    const { transport, topics, frame } = setup();
    const handle = topics.acquire<Snap>(T);
    const start = snapshot("Hel");
    start.messages.m_2 = { id: "m_2", blocks: [{ type: "text", text: "other" }] };
    transport.of("sub")[0]?.resolve({ topic: T, seq: 1, snapshot: start });
    await settle();

    const runs = { m1: 0, m2: 0, header: 0, keys: 0 };
    const seen: Record<string, unknown> = {};
    const dispose = createRoot((d) => {
      createEffect(() => { seen.m1 = handle.state.data?.messages.m_1?.blocks[0]?.text; runs.m1 += 1; });
      createEffect(() => { seen.m2 = handle.state.data?.messages.m_2?.blocks[0]?.text; runs.m2 += 1; });
      createEffect(() => { seen.header = handle.state.data?.conversation.state; runs.header += 1; });
      createEffect(() => { void Object.keys(handle.state.data?.messages ?? {}); runs.keys += 1; });
      return d;
    });
    const m1 = handle.state.data?.messages.m_1;
    expect(runs).toEqual({ m1: 1, m2: 1, header: 1, keys: 1 });

    transport.push({ topic: T, seq: 2, ops: [{ op: "append", path: ["messages", "m_1", "blocks", 0, "text"], text: "l" }] });
    transport.push({ topic: T, seq: 3, ops: [{ op: "append", path: ["messages", "m_1", "blocks", 0, "text"], text: "o" }] });
    frame();
    expect(handle.state.data?.messages.m_1?.blocks[0]?.text).toBe("Hello");
    // Two chunks in one frame: one run. The message object is kept, the rest untouched.
    expect(runs).toEqual({ m1: 2, m2: 1, header: 1, keys: 1 });
    expect(handle.state.data?.messages.m_1).toBe(m1);
    dispose();
  });
});
