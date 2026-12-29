// The robot's popover as state (state/agentsMenu.ts, agentsStrings.ts): the scope in force and its
// topic, the two groups, where a row leads, and the robot's name.

import type { Conversation } from "@bindings/Conversation";
import { afterEach, describe, expect, it } from "vitest";
import { agentHref, agentsGroups, agentsScope, agentsTopic, chooseAgentsScope, parseScope, scopeIn, workspaceNameOf } from "../src/state/agentsMenu";
import { agentsLabel } from "../src/state/agentsStrings";
import { conversation } from "./runningFixtures";

const byId = (rows: Conversation[]) => Object.fromEntries(rows.map((c) => [c.id, c]));

afterEach(() => { chooseAgentsScope("workspace"); });

describe("the scope", () => {
  it("is this workspace unless All workspaces was stored", () => {
    expect(parseScope(null)).toBe("workspace");
    expect(parseScope("everything")).toBe("workspace");
    expect(parseScope("workspace")).toBe("workspace");
    expect(parseScope("all")).toBe("all");
  });

  it("is every workspace outside any, whatever was chosen", () => {
    expect(scopeIn("workspace", "dev")).toBe("workspace");
    expect(scopeIn("all", "dev")).toBe("all");
    expect(scopeIn("workspace", null)).toBe("all");
  });

  it("reads the workspace's own topic, or every conversation's", () => {
    expect(agentsTopic("workspace", "dev")).toBe("workspace/dev");
    expect(agentsTopic("all", "dev")).toBe("conversations");
    expect(agentsTopic("workspace", null)).toBe("conversations");
  });

  it("keeps the person's choice even where nothing can be stored", () => {
    expect(agentsScope()).toBe("workspace");
    chooseAgentsScope("all");
    expect(agentsScope()).toBe("all");
  });
});

describe("the groups", () => {
  const rows = byId([
    { ...conversation("need-dev", "dev", "needs-you"), createdAt: 10 },
    { ...conversation("work-dev-old", "dev", "working"), createdAt: 5 },
    { ...conversation("work-dev-new", "dev", "working"), createdAt: 20, updatedAt: 1 },
    { ...conversation("need-diet", "diet", "needs-you"), createdAt: 30 },
    { ...conversation("work-out", "dev", "working"), workspace: null, createdAt: 1 },
    conversation("turn", "dev", "your-turn"),
    conversation("done", "dev", "done"),
    conversation("ended", "diet", "ended"),
  ]);

  it("keep what needs the person and what works, of the workspace on screen", () => {
    const g = agentsGroups(rows, "workspace", "dev");
    expect(g.needsYou.map((c) => c.id)).toEqual(["need-dev"]);
    // The newest conversation first, whatever moved last.
    expect(g.working.map((c) => c.id)).toEqual(["work-dev-new", "work-dev-old"]);
  });

  it("keep every workspace's and those outside any when all show", () => {
    const g = agentsGroups(rows, "all", "dev");
    expect(g.needsYou.map((c) => c.id)).toEqual(["need-diet", "need-dev"]);
    expect(g.working.map((c) => c.id)).toEqual(["work-dev-new", "work-dev-old", "work-out"]);
    expect(agentsGroups(rows, "workspace", null).working).toHaveLength(3);
  });

  it("order conversations created together by their id, and skip a deleted one", () => {
    const same = { ...byId([conversation("a", "dev", "working"), conversation("b", "dev", "working")]), gone: null };
    expect(agentsGroups(same, "all", null).working.map((c) => c.id)).toEqual(["b", "a"]);
  });

  it("keep a conversation that waits for a free place with those working", () => {
    const waiting = { ...conversation("waits", "dev", "working"), createdAt: 40, waitingForPlaceSince: 41 };
    const g = agentsGroups({ ...rows, waits: waiting }, "workspace", "dev");
    expect(g.working.map((c) => c.id)).toEqual(["waits", "work-dev-new", "work-dev-old"]);
    expect(g.needsYou.map((c) => c.id)).toEqual(["need-dev"]);
  });

  it("are empty while the headers are not known", () => {
    expect(agentsGroups(undefined, "all", null)).toEqual({ needsYou: [], working: [] });
  });
});

describe("where a row leads", () => {
  it("opens a conversation of the workspace on screen in place, on the tab shown", () => {
    expect(agentHref({ id: "c1", workspace: "dev" }, "/w/dev/files?pane=tree&c=c0", "dev")).toBe("/w/dev/files?pane=tree&c=c1");
  });

  it("leads to another workspace's address, and to Home outside any", () => {
    expect(agentHref({ id: "c1", workspace: "diet" }, "/w/dev/files", "dev")).toBe("/w/diet?c=c1");
    expect(agentHref({ id: "c1", workspace: null }, "/w/dev/files", "dev")).toBe("/?c=c1");
    expect(agentHref({ id: "c1", workspace: "dev" }, "/", null)).toBe("/w/dev?c=c1");
  });

  it("stays on a Settings page framed on the conversation's workspace", () => {
    expect(agentHref({ id: "c1", workspace: "dev" }, "/settings/papote/general?ws=dev", "dev")).toBe("/settings/papote/general?ws=dev&c=c1");
  });
});

describe("the words", () => {
  it("name a workspace by its name, or its slug while unknown", () => {
    const list = [{ slug: "dev", name: "Dev" }];
    expect(workspaceNameOf("dev", list)).toBe("Dev");
    expect(workspaceNameOf("diet", list)).toBe("diet");
  });

  it("name the robot with what waits and what works", () => {
    expect(agentsLabel(0, 0)).toBe("Active conversations");
    expect(agentsLabel(1, 0)).toBe("Active conversations: 1 needs you");
    expect(agentsLabel(2, 0)).toBe("Active conversations: 2 need you");
    expect(agentsLabel(0, 3)).toBe("Active conversations: 3 working");
    expect(agentsLabel(2, 1)).toBe("Active conversations: 2 need you and 1 working");
  });
});
