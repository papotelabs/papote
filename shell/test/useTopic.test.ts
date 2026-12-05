import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import { Topics } from "../src/api/topics";
import { useTopicOf } from "../src/state/useTopic";
import { FakeTransport, settle } from "./fakes";

describe("useTopicOf", () => {
  it("keeps its subscription and data when the connection drops and returns", async () => {
    const [ready, setReady] = createSignal(true);
    const transport = new FakeTransport();
    transport.isReady = () => ready(); // reactive, as the real connection's status is
    const topics = new Topics(transport, (fn) => { fn(); });

    await createRoot(async (dispose) => {
      const state = useTopicOf<{ n: number }>(topics, () => "conversation/c_1");
      await settle();
      transport.of("sub")[0]?.resolve({ topic: "conversation/c_1", seq: 1, snapshot: { n: 1 } });
      await settle();
      expect(state().data?.n).toBe(1);

      setReady(false);
      await settle();
      expect(transport.of("unsub")).toHaveLength(0);
      expect(state().data?.n).toBe(1);

      setReady(true);
      transport.becomeReady();
      expect(transport.of("sub")).toHaveLength(2);

      dispose();
      expect(transport.of("unsub")).toHaveLength(1);
    });
  });

  it("follows the name and releases the old topic", async () => {
    const transport = new FakeTransport();
    const topics = new Topics(transport, (fn) => { fn(); });
    const [name, setName] = createSignal<string | null>("conversation/c_1");
    await createRoot(async (dispose) => {
      useTopicOf(topics, name);
      await settle();
      setName("conversation/c_2");
      await settle();
      expect(transport.of("sub").map((c) => c.params)).toEqual([{ topic: "conversation/c_1" }, { topic: "conversation/c_2" }]);
      expect(transport.of("unsub").map((c) => c.params)).toEqual([{ topic: "conversation/c_1" }]);
      setName(null);
      await settle();
      expect(transport.of("unsub")).toHaveLength(2);
      dispose();
    });
  });
});
