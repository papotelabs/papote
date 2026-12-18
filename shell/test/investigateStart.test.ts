// @vitest-environment jsdom
// Investigate's start (state/investigate.ts): the conversation it opens, how it names a conversation
// and what it tells of a failed tool call.

import type { Conversation } from "@bindings/Conversation";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ToolResult } from "../src/state/command";

const startConversation = vi.hoisted(() => vi.fn<(workspace: string | null, text: string) => Promise<string>>());
const knownConversation = vi.hoisted(() => vi.fn<(id: string) => Conversation | undefined>());
const navigate = vi.hoisted(() => vi.fn<(href: string) => void>());
const framedWorkspace = vi.hoisted(() => vi.fn<() => string | null>());
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), startConversation, knownConversation }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate, framedWorkspace }));

import { conversationRef, investigate, toolCallContext } from "../src/state/investigate";

afterEach(() => { vi.resetAllMocks(); });

const result = (over: Partial<ToolResult>): ToolResult => ({ type: "toolResult", toolCallId: "t_1", content: "boom", isError: true, ...over });
const known = (title: string) => ({ id: "c_1", title }) as unknown as Conversation;

describe("conversationRef", () => {
  it("adds the title the shell knows", () => {
    knownConversation.mockReturnValue(known("Fix the build"));
    expect(conversationRef("c_1")).toEqual({ id: "c_1", title: "Fix the build" });
  });
  it("is the id alone for an unknown conversation or an empty title", () => {
    expect(conversationRef("c_1")).toEqual({ id: "c_1" });
    knownConversation.mockReturnValue(known(""));
    expect(conversationRef("c_1")).toEqual({ id: "c_1" });
  });
});

describe("toolCallContext", () => {
  it("tells the result, the tool, its plugin, arguments, failure and call id", () => {
    const ctx = toolCallContext("tool-call", "c_1", "git.status", { path: "a" }, result({ failure: "secretStoreLocked" }));
    expect(ctx).toMatchObject({
      surface: "tool-call",
      message: "boom",
      conversation: { id: "c_1" },
      plugin: "git",
      tool: { name: "git.status", args: { path: "a" } },
      code: "secretStoreLocked",
      details: { "Tool call id": "t_1" },
    });
    expect(ctx.at).toBeInstanceOf(Date);
  });
  it("leaves out the plugin of an undotted tool and the code of a result with no failure", () => {
    const ctx = toolCallContext("command", "c_1", "Bash", "ls", result({}));
    expect(ctx).not.toHaveProperty("plugin");
    expect(ctx).not.toHaveProperty("code");
    expect(ctx.surface).toBe("command");
  });
});

describe("investigate", () => {
  it("starts a conversation in the framed workspace with the message, opens it and answers its id", async () => {
    framedWorkspace.mockReturnValue("dev");
    startConversation.mockResolvedValue("c_new");
    const id = await investigate({ surface: "toast", message: "Boom", at: "2026-12-17T10:00:00.000Z" });
    expect(id).toBe("c_new");
    expect(startConversation).toHaveBeenCalledWith("dev", expect.stringContaining("Boom"));
    expect(navigate).toHaveBeenCalledTimes(1);
    expect(String(navigate.mock.calls[0]?.[0])).toContain("c_new");
  });

  it("starts outside any workspace when none is framed", async () => {
    framedWorkspace.mockReturnValue(null);
    startConversation.mockResolvedValue("c_new");
    await investigate({ surface: "toast", message: "Boom", at: 0 });
    expect(startConversation).toHaveBeenCalledWith(null, expect.any(String));
  });

  it("rejects, opening nothing, when the conversation cannot be created", async () => {
    framedWorkspace.mockReturnValue("dev");
    startConversation.mockRejectedValue(new Error("no backend"));
    await expect(investigate({ surface: "toast", message: "Boom", at: 0 })).rejects.toThrow("no backend");
    expect(navigate).not.toHaveBeenCalled();
  });
});
