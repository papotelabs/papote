// Row 115: patch notices of a topic wait while its `sub` snapshot loads, at most 100 of them;
// past that the oldest are dropped and the newest 100 kept.

import { describe, expect, it } from "vitest";
import { MAX_BUFFERED_NOTICES, Topics } from "../src/api/topics";
import { FakeTransport, settle } from "./fakes";

const T = "conversation/c_1";
const append = (seq: number) => ({ topic: T, seq, ops: [{ op: "append" as const, path: ["text"], text: `${seq},` }] });
const texts = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, i) => `${from + i},`).join("");

/** A topic whose first `sub` is still loading while `count` notices (seq 2…) come. */
function loadingWith(count: number) {
  const transport = new FakeTransport();
  const frames: (() => void)[] = [];
  const topics = new Topics(transport, (fn) => frames.push(fn));
  const handle = topics.acquire<{ text: string }>(T);
  for (let seq = 2; seq < 2 + count; seq++) transport.push(append(seq));
  const resolve = async (seq: number) => {
    transport.of("sub")[0]?.resolve({ topic: T, seq, snapshot: { text: "s:" } });
    await settle();
    for (const fn of frames.splice(0)) fn();
  };
  return { transport, topics, handle, resolve };
}

describe("Topics: the buffer while a snapshot loads", () => {
  it("keeps 99 and 100 notices, dropping none", async () => {
    for (const count of [MAX_BUFFERED_NOTICES - 1, MAX_BUFFERED_NOTICES]) {
      const { topics, handle, transport, resolve } = loadingWith(count);
      await resolve(1);
      expect(topics.droppedWhileLoading).toBe(0);
      expect(handle.state.data?.text).toBe(`s:${texts(2, count + 1)}`);
      expect(transport.of("sub")).toHaveLength(1);
    }
  });

  it("drops the oldest at 101: the newest 100 apply on a snapshot that holds the dropped one", async () => {
    const { topics, handle, transport, resolve } = loadingWith(MAX_BUFFERED_NOTICES + 1); // seq 2…102
    expect(topics.droppedWhileLoading).toBe(1);
    await resolve(2); // the snapshot already holds seq 2
    expect(handle.state.data?.text).toBe(`s:${texts(3, 102)}`);
    expect(transport.of("sub")).toHaveLength(1);
  });

  it("resubscribes when a dropped notice is not in the snapshot, rather than skip it", async () => {
    const { topics, transport, resolve } = loadingWith(MAX_BUFFERED_NOTICES + 1);
    await resolve(1); // seq 2 was dropped and is not in the snapshot: a gap
    expect(topics.resubscribes).toBe(1);
    expect(transport.of("sub")).toHaveLength(2);
  });

  it("keeps only the newest 100 of a flood of ten thousand", async () => {
    const { topics, handle, transport, resolve } = loadingWith(10_000); // seq 2…10,001
    expect(topics.droppedWhileLoading).toBe(10_000 - MAX_BUFFERED_NOTICES);
    await resolve(9_901);
    expect(handle.state.data?.text).toBe(`s:${texts(9_902, 10_001)}`);
    expect(transport.of("sub")).toHaveLength(1);
  });
});
