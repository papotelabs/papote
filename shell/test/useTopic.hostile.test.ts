// A component's hold on topics: every sub it causes is matched by one unsub once it goes, however
// often its name changes, and a snapshot that comes after it went changes nothing.

import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import { Topics } from "../src/api/topics";
import { useTopicOf } from "../src/state/useTopic";
import { FakeTransport, settle } from "./fakes";

function setup() {
  const transport = new FakeTransport();
  const topics = new Topics(transport, (fn) => { fn(); });
  return { transport, topics };
}

describe("useTopicOf: no leaks", () => {
  it("matches every sub with an unsub after a storm of name changes and dispose", () => {
    const { transport, topics } = setup();
    const [name, setName] = createSignal<string | null>("conversation/c_0");
    const dispose = createRoot((d) => { useTopicOf(topics, name); return d; });
    for (let i = 1; i <= 200; i++) setName(i % 7 === 0 ? null : `conversation/c_${i % 3}`);
    expect(transport.of("sub").length).toBeGreaterThan(100);
    dispose();
    const subs = transport.of("sub").map((c) => (c.params as { topic: string }).topic);
    const unsubs = transport.of("unsub").map((c) => (c.params as { topic: string }).topic);
    expect(unsubs).toHaveLength(subs.length);
    expect([...unsubs].sort()).toEqual([...subs].sort());
  });

  it("does not subscribe again when the name is set to the same topic", () => {
    const { transport, topics } = setup();
    const [name, setName] = createSignal<string | null>("conversation/c_1");
    const dispose = createRoot((d) => { useTopicOf(topics, name); return d; });
    setName("conversation/c_1");
    setName("conversation/c_1");
    expect(transport.of("sub")).toHaveLength(1);
    dispose();
    expect(transport.of("unsub")).toHaveLength(1);
  });

  it("keeps the subscription while another component still holds the topic", () => {
    const { transport, topics } = setup();
    const name = () => "conversation/c_1";
    const disposeA = createRoot((d) => { useTopicOf(topics, name); return d; });
    const disposeB = createRoot((d) => { useTopicOf(topics, name); return d; });
    disposeA();
    disposeA(); // twice: still one release
    expect(transport.of("unsub")).toHaveLength(0);
    disposeB();
    expect(transport.of("unsub")).toHaveLength(1);
  });

  it("goes back to loading with no data when the name becomes null", async () => {
    const { transport, topics } = setup();
    const [name, setName] = createSignal<string | null>("conversation/c_1");
    await createRoot(async (dispose) => {
      const state = useTopicOf<{ n: number }>(topics, name);
      await settle();
      transport.of("sub")[0]?.resolve({ topic: "conversation/c_1", seq: 1, snapshot: { n: 1 } });
      await settle();
      expect(state().data?.n).toBe(1);
      setName(null);
      expect(state()).toEqual({ status: "loading", error: null, errorCode: null, data: undefined });
      dispose();
    });
  });

  it("ignores a snapshot that arrives after the component went", async () => {
    const { transport, topics } = setup();
    const [read, dispose] = createRoot((d) => {
      const state = useTopicOf<{ n: number }>(topics, () => "conversation/c_1");
      return [() => state().data, d] as const;
    });
    dispose();
    transport.of("sub")[0]?.resolve({ topic: "conversation/c_1", seq: 1, snapshot: { n: 1 } });
    await settle();
    expect(read()).toBeUndefined();
    expect(transport.of("unsub")).toHaveLength(1);
  });

  it("subscribes to a hostile-looking topic name as given, without throwing", () => {
    const { transport, topics } = setup();
    const dispose = createRoot((d) => {
      useTopicOf(topics, () => "__proto__");
      useTopicOf(topics, () => "constructor");
      return d;
    });
    dispose();
    expect(transport.of("sub").map((c) => c.params)).toEqual([{ topic: "__proto__" }, { topic: "constructor" }]);
    expect(transport.of("unsub")).toHaveLength(2);
  });
});
