// Hostile tests of the pre-flight's watch (state/runningWatch.ts): on/off and mount/unmount
// cycles that must release every topic, and workspace lists that change under it. Its page-long
// holder is test/preflightWatch.hostile.test.ts.

import type { ConversationState } from "@bindings/ConversationState";
import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import { Topics } from "../src/api/topics";
import { createRunningWatch, type WatchedWorkspaces } from "../src/state/runningWatch";
import { FakeTransport, settle } from "./fakes";
import { conversation, snapshot, topicOf, workspace } from "./runningFixtures";

describe("createRunningWatch: cycles", () => {
  it("releases every topic it took over 50 on/off cycles", async () => {
    const transport = new FakeTransport();
    const topics = new Topics(transport, (fn) => { fn(); });
    const [list] = createSignal<WatchedWorkspaces>({ status: "ready", list: [workspace("dev"), workspace("diet")] });
    const [active, setActive] = createSignal(false);
    await createRoot(async (dispose) => {
      createRunningWatch(topics, list, active, () => true);
      for (let i = 0; i < 50; i += 1) {
        setActive(true);
        await settle();
        transport.of("sub").forEach((c) => { c.resolve({ topic: topicOf(c), seq: 1, snapshot: snapshot(topicOf(c).slice(10), []) }); });
        await settle();
        setActive(false);
        await settle();
      }
      dispose();
    });
    expect(transport.of("sub")).toHaveLength(100);
    expect(transport.of("unsub")).toHaveLength(100);
  });

  it("releases its topics when its owner goes while it is still active", async () => {
    const transport = new FakeTransport();
    const topics = new Topics(transport, (fn) => { fn(); });
    await createRoot(async (dispose) => {
      createRunningWatch(topics, () => ({ status: "ready", list: [workspace("dev")] }), () => true, () => true);
      await settle();
      transport.of("sub")[0]?.resolve({ topic: "workspace/dev", seq: 1, snapshot: snapshot("dev", []) });
      await settle();
      dispose();
    });
    await settle();
    expect(transport.of("unsub")).toHaveLength(1);
  });

  it("releases a workspace that leaves the list, and takes one that joins, without touching the others", async () => {
    const transport = new FakeTransport();
    const topics = new Topics(transport, (fn) => { fn(); });
    const [list, setList] = createSignal<WatchedWorkspaces>({ status: "ready", list: [workspace("a"), workspace("b")] });
    await createRoot(async (dispose) => {
      const watch = createRunningWatch(topics, list, () => true, () => true);
      await settle();
      transport.of("sub").forEach((c) => { c.resolve({ topic: topicOf(c), seq: 1, snapshot: snapshot(topicOf(c).slice(10), [conversation(`c-${topicOf(c)}`, "x", "working")]) }); });
      await settle();
      expect(watch().kind).toBe("running");
      setList({ status: "ready", list: [workspace("b"), workspace("c")] });
      await settle();
      expect(transport.of("sub").map(topicOf)).toEqual(["workspace/a", "workspace/b", "workspace/c"]);
      expect(transport.of("unsub").map(topicOf)).toEqual(["workspace/a"]);
      // a's running turn is no longer counted.
      const pf = watch();
      expect(pf.kind === "running" ? pf.conversations.map((c) => c.workspace) : pf.kind).toEqual(["b"]);
      dispose();
    });
  });

  it("drops every topic when the workspace list fails while active, and says it cannot tell", async () => {
    const transport = new FakeTransport();
    const topics = new Topics(transport, (fn) => { fn(); });
    const [list, setList] = createSignal<WatchedWorkspaces>({ status: "ready", list: [workspace("dev")] });
    await createRoot(async (dispose) => {
      const watch = createRunningWatch(topics, list, () => true, () => true);
      await settle();
      transport.of("sub")[0]?.resolve({ topic: "workspace/dev", seq: 1, snapshot: snapshot("dev", [conversation("c", "dev", "working")]) });
      await settle();
      setList({ status: "error", list: [] });
      await settle();
      expect(transport.of("unsub")).toHaveLength(1);
      expect(watch()).toEqual({ kind: "unknown", workspaces: ["your workspaces"] });
      dispose();
    });
  });

  it("shares one subscription when a slug is listed twice, and releases it once both go", async () => {
    const transport = new FakeTransport();
    const topics = new Topics(transport, (fn) => { fn(); });
    const [active, setActive] = createSignal(true);
    await createRoot(async (dispose) => {
      const watch = createRunningWatch(topics, () => ({ status: "ready", list: [workspace("dev"), workspace("dev")] }), active, () => true);
      await settle();
      expect(transport.of("sub")).toHaveLength(1);
      transport.of("sub")[0]?.resolve({ topic: "workspace/dev", seq: 1, snapshot: snapshot("dev", [conversation("c", "dev", "working")]) });
      await settle();
      // Listed twice, counted twice: the dialog would say "2 conversations are running".
      const pf = watch();
      expect(pf.kind === "running" ? pf.conversations.length : 0).toBe(2);
      setActive(false);
      await settle();
      expect(transport.of("unsub")).toHaveLength(1);
      dispose();
    });
  });

  it("treats a hostile snapshot (a conversation with no state, a title of markup) as not running, without throwing", async () => {
    const transport = new FakeTransport();
    const topics = new Topics(transport, (fn) => { fn(); });
    await createRoot(async (dispose) => {
      const watch = createRunningWatch(topics, () => ({ status: "ready", list: [workspace("dev")] }), () => true, () => true);
      await settle();
      const odd = { ...conversation("c", "dev", "working"), title: "<script>alert(1)</script>", state: undefined as unknown as ConversationState };
      transport.of("sub")[0]?.resolve({ topic: "workspace/dev", seq: 1, snapshot: snapshot("dev", [odd]) });
      await settle();
      expect(watch()).toEqual({ kind: "clear" });
      dispose();
    });
  });
});
