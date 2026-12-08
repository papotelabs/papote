import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import { Topics } from "../src/api/topics";
import { createRunningWatch, type WatchedWorkspaces } from "../src/state/runningWatch";
import { FakeTransport, settle } from "./fakes";
import { conversation, snapshot, topicOf, workspace } from "./runningFixtures";

function setup() {
  const transport = new FakeTransport();
  const topics = new Topics(transport, (fn) => { fn(); });
  const [list] = createSignal<WatchedWorkspaces>({ status: "ready", list: [workspace("dev"), workspace("diet")] });
  const [active, setActive] = createSignal(false);
  return { transport, topics, list, active, setActive };
}

describe("createRunningWatch", () => {
  it("subscribes to every workspace only while active, and lists the running turns", async () => {
    const { transport, topics, list, active, setActive } = setup();
    await createRoot(async (dispose) => {
      const watch = createRunningWatch(topics, list, active, () => true);
      await settle();
      expect(transport.of("sub")).toHaveLength(0);
      expect(watch()).toEqual({ kind: "loading" });

      setActive(true);
      await settle();
      expect(transport.of("sub").map(topicOf)).toEqual(["workspace/dev", "workspace/diet"]);
      expect(watch()).toEqual({ kind: "loading" });

      transport.of("sub")[0]?.resolve({ topic: "workspace/dev", seq: 1, snapshot: snapshot("dev", [conversation("c_1", "dev", "working")]) });
      await settle();
      // One runs already: no need to wait for Diet plan to know an install must wait.
      expect(watch()).toMatchObject({ kind: "running", conversations: [{ id: "c_1", workspaceName: "Dev" }] });

      transport.of("sub")[1]?.resolve({ topic: "workspace/diet", seq: 1, snapshot: snapshot("diet", [conversation("c_2", "diet", "needs-you")]) });
      await settle();
      expect(watch().kind).toBe("running");

      // The turn ends: its header is patched.
      transport.push({ topic: "workspace/dev", seq: 2, ops: [{ op: "set", path: ["conversations", "c_1", "state"], value: "your-turn" }] });
      await settle();
      expect(watch()).toEqual({ kind: "clear" });

      setActive(false);
      await settle();
      expect(transport.of("unsub")).toHaveLength(2);
      dispose();
    });
  });

  it("is unknown when a workspace cannot be read, or the list itself failed", async () => {
    const { transport, topics, list, active, setActive } = setup();
    await createRoot(async (dispose) => {
      const watch = createRunningWatch(topics, list, active, () => true);
      setActive(true);
      await settle();
      transport.of("sub")[0]?.resolve({ topic: "workspace/dev", seq: 1, snapshot: snapshot("dev", []) });
      transport.failLast("sub", -32001, "no such workspace");
      await settle();
      expect(watch()).toEqual({ kind: "unknown", workspaces: ["Diet plan"] });
      dispose();
    });
    await createRoot(async (dispose) => {
      const watch = createRunningWatch(topics, () => ({ status: "error", list: [] }), () => true, () => true);
      await settle();
      expect(watch()).toEqual({ kind: "unknown", workspaces: ["your workspaces"] });
      dispose();
    });
  });

  it("is unknown while the socket is down, though the topics still hold their last data", async () => {
    const { transport, topics, list } = setup();
    const [connected, setConnected] = createSignal(true);
    await createRoot(async (dispose) => {
      const watch = createRunningWatch(topics, list, () => true, connected);
      await settle();
      transport.of("sub")[0]?.resolve({ topic: "workspace/dev", seq: 1, snapshot: snapshot("dev", []) });
      transport.of("sub")[1]?.resolve({ topic: "workspace/diet", seq: 1, snapshot: snapshot("diet", []) });
      await settle();
      expect(watch()).toEqual({ kind: "clear" });
      setConnected(false);
      expect(watch()).toEqual({ kind: "unknown", workspaces: ["Dev", "Diet plan"] });
      setConnected(true);
      expect(watch()).toEqual({ kind: "clear" });
      dispose();
    });
  });
});
