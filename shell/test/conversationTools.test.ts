// The Tools entry of the agent chip's panel and the thread's tool lines (state/conversationTools.ts):
// listing, Add, Remove, "Also in the agent's file", a tool the level denies, refusals, and where a
// change's line goes among the messages.

import type { ConversationSetToolsParams } from "@bindings/ConversationSetToolsParams";
import type { ConversationTools } from "@bindings/ConversationTools";
import type { ToolChange } from "@bindings/ToolChange";
import type { ToolEntry } from "@bindings/ToolEntry";
import { describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import {
  FILE_WARNING,
  actionFor,
  appliesLine,
  changeDetails,
  changeLine,
  changeTool,
  changedCount,
  clockOf,
  listTools,
  originLine,
  toolGroups,
  toolsEntryLabel,
  toolsFailure,
  ulidTime,
  withToolLines,
  type ToolsCalls,
} from "../src/state/conversationTools";

const entry = (name: string, extra: Partial<ToolEntry> = {}): ToolEntry => ({
  name,
  description: `${name} does things`,
  size: "small",
  call: "allow",
  inFile: true,
  ...extra,
});

const AT = Date.UTC(2026, 11, 13, 14, 3);
const change = (tool: string, extra: Partial<ToolChange> = {}): ToolChange => ({ tool, action: "add", by: "person", scope: "conversation", at: AT, ...extra });

const view = (extra: Partial<ConversationTools> = {}): ConversationTools => ({
  agent: "assistant",
  fileWritable: true,
  applies: "next-step",
  offered: [entry("papote.ask", { origin: "always" }), entry("files.read", { origin: "file" }), entry("git.status", { origin: "added", inFile: false })],
  notOffered: [entry("git.push", { size: "large", inFile: false }), entry("papote.read_conversation", { inFile: false }), entry("shell.rm", { call: "deny", inFile: false })],
  changes: [],
  ...extra,
});

const explain = (e: unknown) => (e instanceof Error ? e.message : "unknown");
const name = (a: string) => (a === "assistant" ? "Assistant" : a);

function fakeCalls(answer: ConversationTools | Error = view()) {
  const set = vi.fn<(p: ConversationSetToolsParams) => Promise<ConversationTools>>(() => (answer instanceof Error ? Promise.reject(answer) : Promise.resolve(answer)));
  const list = vi.fn<(c: string) => Promise<ConversationTools>>(() => (answer instanceof Error ? Promise.reject(answer) : Promise.resolve(answer)));
  const calls: ToolsCalls = { list, set };
  return { calls, set, list };
}

describe("listing", () => {
  it("groups by plugin, owners and names sorted, and filters by name in any case", () => {
    const groups = toolGroups([entry("git.push"), entry("files.read"), entry("git.add"), entry("papote.ask")], "");
    expect(groups.map((g) => g.owner)).toEqual(["files", "git", "papote"]);
    expect(groups[1]?.tools.map((t) => t.name)).toEqual(["git.add", "git.push"]);
    expect(toolGroups([entry("git.push"), entry("files.read")], " PUSH ").map((g) => g.owner)).toEqual(["git"]);
    expect(toolGroups([entry("git.push")], "nothing")).toEqual([]);
  });

  it("asks conversation.tools and says a refusal in the person's words", async () => {
    const ok = fakeCalls();
    expect(await listTools(ok.calls, "c_1", explain)).toEqual({ kind: "done", view: view() });
    expect(ok.list).toHaveBeenCalledWith("c_1");
    const gone = fakeCalls(new RpcFailure({ code: codes.notFound, message: "unknown conversation" }));
    expect(await listTools(gone.calls, "c_1", explain)).toEqual({ kind: "failed", error: "This conversation no longer exists." });
  });

  it("counts the tools changed here, each once, not a called agent's turn-only grant", () => {
    const changes = [change("git.push"), change("git.push", { action: "remove" }), change("files.read"), change("x.y", { scope: "turn", by: "agent" })];
    expect(changedCount(changes)).toBe(2);
    expect(toolsEntryLabel(changes)).toBe("Tools · 2 changed");
    expect(toolsEntryLabel(undefined)).toBe("Tools");
  });

  it("says where each offered tool comes from", () => {
    expect(originLine(entry("files.read", { origin: "file" }), name)).toBe("From the agent's file");
    expect(originLine(entry("papote.ask", { origin: "always" }), name)).toBe("Always present");
    expect(originLine(entry("git.status", { origin: "added", change: change("git.status") }), name)).toBe(`Added here by you · ${clockOf(AT)}`);
    expect(originLine(entry("git.status", { origin: "added", change: change("git.status", { by: "agent", agent: "assistant" }) }), name)).toBe(`Added here by Assistant · ${clockOf(AT)}`);
  });

  it("says when a change applies, by the provider", () => {
    expect(appliesLine("next-step")).toContain("next step");
    expect(appliesLine("next-message")).toContain("next message");
  });
});

describe("Add and Remove", () => {
  it("offers Remove on an offered tool, none on the three always present, Add on the others", () => {
    expect(actionFor(entry("files.read", { origin: "file" }), true, "Ask before big").kind).toBe("remove");
    expect(actionFor(entry("papote.ask", { origin: "always" }), true, "Ask before big").kind).toBe("none");
    expect(actionFor(entry("papote.confirm"), true, "Ask before big").kind).toBe("none");
    expect(actionFor(entry("git.push"), false, "Ask before big").kind).toBe("add");
  });

  it("adds for this conversation only by default", async () => {
    const f = fakeCalls();
    const o = await changeTool(f.calls, view(), "c_1", "git.push", "add", "conversation", "Ask", explain);
    expect(o.kind).toBe("done");
    expect(f.set).toHaveBeenCalledWith({ conversation: "c_1", add: ["git.push"] });
  });

  it("removes a tool the agent's file gives", async () => {
    const f = fakeCalls();
    await changeTool(f.calls, view(), "c_1", "files.read", "remove", "conversation", "Ask", explain);
    expect(f.set).toHaveBeenCalledWith({ conversation: "c_1", remove: ["files.read"] });
  });

  it("never sends a removal of ask, confirm or notify", async () => {
    const f = fakeCalls();
    const o = await changeTool(f.calls, view(), "c_1", "papote.ask", "remove", "conversation", "Ask", explain);
    expect(o).toEqual({ kind: "failed", error: "papote.ask is always present: it cannot be removed." });
    expect(f.set).not.toHaveBeenCalled();
  });
});

describe("Also in the agent's file", () => {
  it("sends file: true where the file can be written", async () => {
    const f = fakeCalls();
    await changeTool(f.calls, view(), "c_1", "papote.read_conversation", "add", "file", "Ask", explain);
    expect(f.set).toHaveBeenCalledWith({ conversation: "c_1", add: ["papote.read_conversation"], file: true });
    await changeTool(f.calls, view(), "c_1", "files.read", "remove", "file", "Ask", explain);
    expect(f.set).toHaveBeenLastCalledWith({ conversation: "c_1", remove: ["files.read"], file: true });
  });

  it("warns that a file in git changes the agent for everyone", () => {
    expect(FILE_WARNING).toContain("everyone who pulls it");
  });
});

describe("a tool the level denies", () => {
  it("is shown disabled with the level's name and the way out", () => {
    expect(actionFor(entry("shell.rm", { call: "deny" }), false, "Never ask")).toEqual({
      kind: "denied",
      why: "Denied by Never ask: change the approval level to add it.",
    });
  });

  it("is never sent", async () => {
    const f = fakeCalls();
    const o = await changeTool(f.calls, view(), "c_1", "shell.rm", "add", "conversation", "Ask every command", explain);
    expect(o).toEqual({ kind: "failed", error: "Denied by Ask every command: change the approval level to add it." });
    expect(f.set).not.toHaveBeenCalled();
  });

  it("refused by the server all the same (the level changed meanwhile) says its words", async () => {
    const f = fakeCalls(new RpcFailure({ code: codes.invalidParams, message: "denied by ask-big: change the level to add git.push" }));
    const o = await changeTool(f.calls, view(), "c_1", "git.push", "add", "conversation", "Ask", explain);
    expect(o).toEqual({ kind: "failed", error: "Refused: denied by ask-big: change the level to add git.push." });
  });
});

describe("refusals", () => {
  it("words an ended conversation, a busy one and anything else", () => {
    expect(toolsFailure(new RpcFailure({ code: codes.conflict, message: "ended" }), explain)).toContain("has ended");
    expect(toolsFailure(new RpcFailure({ code: codes.busy, message: "busy" }), explain)).toContain("try again");
    expect(toolsFailure(new Error("socket closed"), explain)).toBe("socket closed");
  });
});

describe("the thread's lines", () => {
  it("names who changed what, the agent's reason, and the time", () => {
    expect(changeLine(change("papote.read_conversation"), name)).toEqual({ who: "You", verb: "added", tool: "papote.read_conversation", reason: null, time: clockOf(AT) });
    const agent = changeLine(change("papote.read_conversation", { by: "agent", agent: "assistant", reason: "to check the report" }), name);
    expect(agent.who).toBe("Assistant");
    expect(agent.reason).toBe("to check the report");
    expect(changeLine(change("git.push", { action: "remove" }), name).verb).toBe("removed");
  });

  it("has more to show for a file change, an agent's request or a turn-only grant", () => {
    expect(changeDetails(change("git.push"))).toEqual([]);
    expect(changeDetails(change("git.push", { inFile: true }))).toEqual(["Also written into the agent's file."]);
    expect(changeDetails(change("git.push", { by: "agent", scope: "turn" }))).toHaveLength(2);
    expect(changeDetails(change("git.push", { by: "agent" }))).toEqual(["Asked with papote.request_tool; your approval level or a card let it through."]);
  });

  it("reads a ULID's time", () => {
    expect(ulidTime("m_01ARZ3NDEKTSV4RRFFQ69G5FAV")).toBe(1469922850259);
    expect(Number.isNaN(ulidTime("m_short"))).toBe(true);
  });

  it("puts each change before the first item made after it, the rest at the end", () => {
    const ulid = (ms: number) => {
      const B32 = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
      let s = "";
      for (let i = 0, n = ms; i < 10; i++, n = Math.floor(n / 32)) s = (B32[n % 32] ?? "0") + s;
      return `${s}0000000000000000`;
    };
    const keys = [`m:m_${ulid(1000)}`, `k:k_${ulid(3000)}`, `m:m_${ulid(5000)}`];
    const changes = [change("b", { at: 6000 }), change("a", { at: 2000 })];
    expect(withToolLines(keys, changes)).toEqual([keys[0], "t:1", keys[1], keys[2], "t:0"]);
    expect(withToolLines(keys, undefined)).toEqual(keys);
  });
});
