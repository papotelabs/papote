// Patches that keep not fitting (a first subscriber arriving mid-stream on a server that loses the
// streamed text), a flush failing while the transport is down, and a resubscribe while a frame is
// pending (S-shell-1).

import { describe, expect, it } from "vitest";
import type { PatchOp } from "@bindings/PatchOp";
import { checkOps, PatchError } from "../src/api/patch";
import { MAX_RESUBSCRIBES, Topics } from "../src/api/topics";
import { FakeTransport, settle } from "./fakes";

const T = "conversation/c_1";

interface Snap {
  state: string;
  blocks: { text: string }[];
}

function setup() {
  const transport = new FakeTransport();
  const frames: (() => void)[] = [];
  const topics = new Topics(transport, (fn) => frames.push(fn));
  const frame = () => {
    for (const fn of frames.splice(0)) fn();
  };
  const handle = topics.acquire<Snap>(T);
  const answer = async (seq: number, snapshot: Snap) => {
    transport.of("sub").at(-1)?.resolve({ topic: T, seq, snapshot });
    await settle();
  };
  return { transport, topics, frame, handle, answer };
}

const appendText = (seq: number, text: string) => ({
  topic: T,
  seq,
  ops: [{ op: "append" as const, path: ["blocks", 0, "text"], text }],
});

describe("Topics: patches that do not fit", () => {
  it("gives up with an error after MAX_RESUBSCRIBES snapshots that each lose the stream", async () => {
    const { transport, topics, frame, handle, answer } = setup();
    let seq = 1;
    // Each fresh snapshot still has no block; the next chunk does not fit it.
    for (let round = 0; round <= MAX_RESUBSCRIBES; round++) {
      await answer(seq, { state: "working", blocks: [] });
      expect(handle.state.status).toBe("ready");
      seq += 1;
      transport.push(appendText(seq, "x"));
      frame();
    }
    expect(transport.of("sub")).toHaveLength(MAX_RESUBSCRIBES + 1);
    expect(topics.resubscribes).toBe(MAX_RESUBSCRIBES + 1);
    expect(handle.state.status).toBe("error");
    expect(handle.state.error).toMatch(/losing its updates/);

    // Further chunks no longer subscribe again…
    transport.push(appendText(seq + 1, "y"));
    frame();
    expect(transport.of("sub")).toHaveLength(MAX_RESUBSCRIBES + 1);

    // …until the connection is ready again: a fresh start.
    transport.becomeReady();
    expect(transport.of("sub")).toHaveLength(MAX_RESUBSCRIBES + 2);
    await answer(40, { state: "your-turn", blocks: [{ text: "done" }] });
    expect(handle.state.status).toBe("ready");
    expect(handle.state.error).toBeNull();
  });

  it("refills the budget once patches apply cleanly", async () => {
    const { transport, frame, handle, answer } = setup();
    let seq = 1;
    for (let round = 0; round < MAX_RESUBSCRIBES * 2; round++) {
      await answer(seq, { state: "working", blocks: [{ text: "" }] });
      transport.push(appendText(seq + 1, "ok")); // fits
      frame();
      transport.push(appendText(seq + 3, "lost")); // a gap
      seq += 10;
    }
    expect(handle.state.status).toBe("ready");
    expect(transport.of("sub")).toHaveLength(MAX_RESUBSCRIBES * 2 + 1);
  });

  it("leaves the store untouched when an op of a frame fails, the ones before it included", async () => {
    const { transport, frame, handle, answer } = setup();
    await answer(1, { state: "your-turn", blocks: [{ text: "a" }] });
    transport.ready = false; // the socket dropped: no resubscribe until `hello`
    transport.push({ topic: T, seq: 2, ops: [{ op: "set", path: ["state"], value: "working" }] });
    transport.push(appendText(3, "b"));
    transport.push({ topic: T, seq: 4, ops: [{ op: "append", path: ["blocks", 5, "text"], text: "!" }] });
    frame();
    expect(handle.state.data).toEqual({ state: "your-turn", blocks: [{ text: "a" }] });
    expect(transport.of("sub")).toHaveLength(1);

    transport.becomeReady();
    expect(transport.of("sub")).toHaveLength(2);
    await answer(9, { state: "working", blocks: [{ text: "ab!" }] });
    expect(handle.state.data).toEqual({ state: "working", blocks: [{ text: "ab!" }] });
  });

  it("flushes a patch that came after a resubscribe while an older frame was pending", async () => {
    const { transport, frame, handle, answer } = setup();
    await answer(1, { state: "your-turn", blocks: [{ text: "a" }] });
    transport.push(appendText(2, "b")); // schedules a frame (a hidden window holds it)
    transport.push(appendText(4, "lost")); // a gap: subscribe again
    await answer(10, { state: "working", blocks: [{ text: "abc" }] });
    transport.push(appendText(11, "d")); // the last patch of a quiet topic
    frame();
    expect(handle.state.data?.blocks[0]?.text).toBe("abcd");
  });
});

describe("checkOps", () => {
  it("changes neither the root nor the values the ops bring", () => {
    const root = { a: { list: [{ text: "x" }] } };
    const value = { text: "" };
    const ops: PatchOp[] = [
      { op: "set", path: ["a", "list", 1], value },
      { op: "append", path: ["a", "list", 1, "text"], text: "y" },
      { op: "append", path: ["a", "list", 0, "text"], text: "z" },
      { op: "set", path: ["b", "c"], value: 1 },
    ];
    checkOps(root, ops);
    expect(root).toEqual({ a: { list: [{ text: "x" }] } });
    expect(value).toEqual({ text: "" });
  });

  it("throws on the first op that does not fit", () => {
    expect(() => { checkOps({ list: [] }, [{ op: "append", path: ["list", 0, "text"], text: "x" }]); })
      .toThrow(PatchError);
    expect(() => { checkOps({}, [{ op: "set", path: ["__proto__", "x"], value: 1 }]); }).toThrow(PatchError);
  });
});
