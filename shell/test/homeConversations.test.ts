// Home's conversations: the list grouped by workspace (outside any first), the addresses of a
// conversation outside any workspace, and the `conversations` topic following a move.

import type { Conversation } from "@bindings/Conversation";
import type { ConversationsSnapshot } from "@bindings/ConversationsSnapshot";
import { describe, expect, it } from "vitest";
import { Topics } from "../src/api/topics";
import { OUTSIDE_LABEL, groupConversations, presentConversations } from "../src/state/conversationGroups";
import { conversationsHref, entryTarget, homeHref, parseRoute } from "../src/state/routes";
import { FakeTransport, settle } from "./fakes";

function conv(id: string, workspace: string | null, updatedAt: number): Conversation {
  return {
    id, workspace, title: id, state: "your-turn", agent: "assistant", provider: "anthropic", model: "m", effort: null,
    costMicros: 0, createdAt: 0, updatedAt, tags: [], approvalMode: "ask-large", messageCount: 0, modelChosen: false, effortChosen: false,
  };
}

const all = (list: Conversation[]) => Object.fromEntries(list.map((c) => [c.id, c]));

describe("groupConversations", () => {
  const workspaces = [{ slug: "diet", name: "Diet plan" }, { slug: "dev", name: "Dev" }];

  it("puts the conversations outside any workspace first, then the workspaces in Home's order", () => {
    const groups = groupConversations(
      all([conv("c_1", "dev", 5), conv("c_2", null, 1), conv("c_3", "diet", 2), conv("c_4", null, 9)]),
      workspaces,
    );
    expect(groups.map((g) => g.slug)).toEqual([null, "diet", "dev"]);
    expect(groups[0]?.name).toBe(OUTSIDE_LABEL);
    expect(groups[0]?.rows.map((c) => c.id)).toEqual(["c_4", "c_2"]);
    expect(groups[1]?.name).toBe("Diet plan");
  });

  it("leaves out empty groups and keeps a workspace Home does not list yet, by its slug, last", () => {
    const groups = groupConversations(all([conv("c_1", "new-one", 1), conv("c_2", "dev", 1)]), workspaces);
    expect(groups.map((g) => [g.slug, g.name])).toEqual([["dev", "Dev"], ["new-one", "new-one"]]);
    expect(groupConversations({}, workspaces)).toEqual([]);
  });

  it("orders equal times by the newest id", () => {
    const groups = groupConversations(all([conv("c_01A", null, 3), conv("c_01B", null, 3)]), []);
    expect(groups[0]?.rows.map((c) => c.id)).toEqual(["c_01B", "c_01A"]);
  });
});

describe("a deleted conversation (null in the map)", () => {
  it("is absent from the present conversations and from every group", () => {
    const map = { ...all([conv("c_1", null, 1), conv("c_2", "dev", 2)]), c_3: null };
    expect(presentConversations(map).map((c) => c.id)).toEqual(["c_1", "c_2"]);
    expect(presentConversations({ c_1: null })).toEqual([]);
    const groups = groupConversations({ ...map, c_1: null }, [{ slug: "dev", name: "Dev" }]);
    expect(groups.map((g) => g.slug)).toEqual(["dev"]);
    expect(groups[0]?.rows.map((c) => c.id)).toEqual(["c_2"]);
  });
});

describe("addresses of a conversation outside any workspace", () => {
  it("reads /conversations, and not its sub-paths", () => {
    expect(parseRoute("/conversations")).toEqual({ name: "conversations" });
    expect(parseRoute("/conversations/x").name).toBe("not-found");
  });

  it("leads /c/<id> to Home's panel, or to the workspace it was moved into, keeping the fragment", () => {
    expect(entryTarget("c_1", null, "")).toBe("/?c=c_1");
    expect(entryTarget("c_1", null, "m_2")).toBe("/?c=c_1#m_2");
    expect(entryTarget("c_1", "dev", "")).toBe("/w/dev?c=c_1");
    expect(homeHref()).toBe("/");
    expect(conversationsHref("c_1")).toBe("/conversations?c=c_1");
  });
});

describe("the conversations topic", () => {
  it("regroups a conversation moved into a workspace from its set patch", async () => {
    const transport = new FakeTransport();
    const frames: (() => void)[] = [];
    const topics = new Topics(transport, (fn) => frames.push(fn));
    const handle = topics.acquire<ConversationsSnapshot>("conversations");
    const snapshot: ConversationsSnapshot = { conversations: all([conv("c_1", null, 1), conv("c_2", "dev", 2)]) };
    transport.of("sub")[0]?.resolve({ topic: "conversations", seq: 4, snapshot });
    await settle();
    const ws = [{ slug: "dev", name: "Dev" }];
    expect(groupConversations(handle.state.data?.conversations ?? {}, ws).map((g) => g.slug)).toEqual([null, "dev"]);

    transport.push({ topic: "conversations", seq: 5, ops: [{ op: "set", path: ["conversations", "c_1"], value: conv("c_1", "dev", 3) }] });
    for (const fn of frames.splice(0)) fn();
    const groups = groupConversations(handle.state.data?.conversations ?? {}, ws);
    expect(groups.map((g) => g.slug)).toEqual(["dev"]);
    expect(groups[0]?.rows.map((c) => c.id)).toEqual(["c_1", "c_2"]);
  });

  it("adds a new conversation from a set patch at a new id", async () => {
    const transport = new FakeTransport();
    const frames: (() => void)[] = [];
    const topics = new Topics(transport, (fn) => frames.push(fn));
    const handle = topics.acquire<ConversationsSnapshot>("conversations");
    transport.of("sub")[0]?.resolve({ topic: "conversations", seq: 0, snapshot: { conversations: {} } });
    await settle();
    transport.push({ topic: "conversations", seq: 1, ops: [{ op: "set", path: ["conversations", "c_9"], value: conv("c_9", null, 1) }] });
    for (const fn of frames.splice(0)) fn();
    expect(handle.state.data?.conversations.c_9?.workspace).toBeNull();
  });

  it("drops a conversation set to null (deleted) and brings it back on restore", async () => {
    const transport = new FakeTransport();
    const frames: (() => void)[] = [];
    const topics = new Topics(transport, (fn) => frames.push(fn));
    const handle = topics.acquire<ConversationsSnapshot>("conversations");
    transport.of("sub")[0]?.resolve({ topic: "conversations", seq: 0, snapshot: { conversations: all([conv("c_1", null, 1), conv("c_2", null, 2)]) } });
    await settle();
    const ids = () => groupConversations(handle.state.data?.conversations ?? {}, []).flatMap((g) => g.rows.map((c) => c.id));
    transport.push({ topic: "conversations", seq: 1, ops: [{ op: "set", path: ["conversations", "c_1"], value: null }] });
    for (const fn of frames.splice(0)) fn();
    expect(handle.state.data?.conversations.c_1).toBeNull();
    expect(ids()).toEqual(["c_2"]);
    transport.push({ topic: "conversations", seq: 2, ops: [{ op: "set", path: ["conversations", "c_1"], value: conv("c_1", null, 3) }] });
    for (const fn of frames.splice(0)) fn();
    expect(ids()).toEqual(["c_1", "c_2"]);
  });
});
