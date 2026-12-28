// @vitest-environment jsdom
// `askAboutLines` (editor/askAboutStart.ts): the real effects handed to the flow: the Git plugin's
// `owners`, the conversations the shell lists (held, or waited for), reopening, a new conversation,
// the draft, the composer focus and the route; a failure is said in a toast.

import type { ConversationsSnapshot } from "@bindings/ConversationsSnapshot";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AskDeps, AskedLines } from "../src/editor/askAbout";

const held = vi.hoisted(() => {
  const state: { data: unknown; status: string } = { data: undefined, status: "loading" };
  return { state, release: vi.fn<() => void>() };
});
const client = vi.hoisted(() => ({
  topics: { acquire: vi.fn(() => held) },
  createConversation: vi.fn<(ws: string) => Promise<string>>(),
  setConversationState: vi.fn<(id: string, state: string) => Promise<void>>(),
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));
const flow = vi.hoisted(() => ({ askAbout: vi.fn<(lines: AskedLines, ws: string, folder: string | null, deps: AskDeps) => Promise<void>>() }));
const plugins = vi.hoisted(() => ({ callPlugin: vi.fn<(ws: string, plugin: string, method: string, args: unknown) => Promise<unknown>>() }));
const router = vi.hoisted(() => ({ navigate: vi.fn<(href: string) => void>(), route: vi.fn(() => ({ kind: "r" })), withConversation: vi.fn(), workspaceParam: vi.fn(() => "dev") }));
const toastsMock = vi.hoisted(() => ({ pushView: vi.fn() }));
const focus = vi.hoisted(() => vi.fn<(conversation: string) => void>());
const prepared = vi.hoisted(() => vi.fn<(...args: unknown[]) => string>(() => "/prepared-href"));

vi.mock("../src/state/client", () => client);
vi.mock("../src/editor/askAbout", () => flow);
vi.mock("../src/state/plugins", () => plugins);
vi.mock("../src/state/router", () => router);
vi.mock("../src/state/toasts", () => ({ toasts: toastsMock }));
vi.mock("../src/state/preparedNotes", () => ({ requestComposerFocus: focus }));
vi.mock("../src/state/preparedFlow", () => ({ preparedHref: prepared }));
vi.mock("../src/state/drafts", () => ({ draftOf: () => "draft", setDraft: () => undefined }));

import { askAboutLines } from "../src/editor/askAboutStart";

const lines: AskedLines = { path: "src/a.ts", from: 3, to: 4, text: "x" };
const snapshot = { conversations: { c_1: { workspace: "dev", state: "ended" }, c_gone: null } } as unknown as ConversationsSnapshot;

/** The deps the flow was handed on its one call. */
function deps(): AskDeps {
  const given = flow.askAbout.mock.calls[0]?.[3];
  if (given === undefined) throw new Error("the flow was never called");
  return given;
}

beforeEach(() => {
  held.state = { data: snapshot, status: "ready" };
  flow.askAbout.mockResolvedValue(undefined);
});
afterEach(() => { vi.useRealTimers(); vi.clearAllMocks(); });

describe("askAboutLines", () => {
  it("hands the flow the lines, the workspace and the worktree, and releases the conversations it held", async () => {
    await askAboutLines(lines, "dev", "wt-1");
    expect(flow.askAbout).toHaveBeenCalledWith(lines, "dev", "wt-1", expect.any(Object));
    expect(held.release).toHaveBeenCalledTimes(1);
  });

  it("asks the Git plugin's owners and acts on the conversations through the shell", async () => {
    plugins.callPlugin.mockResolvedValue({ owners: [] });
    client.createConversation.mockResolvedValue("c_new");
    await askAboutLines(lines, "dev", null);
    const d = deps();
    await expect(d.owners({ path: "src/a.ts", start: 1, end: 2 })).resolves.toEqual({ owners: [] });
    expect(plugins.callPlugin).toHaveBeenCalledWith("dev", "git", "owners", { path: "src/a.ts", start: 1, end: 2 });
    await d.reopen("c_1");
    expect(client.setConversationState).toHaveBeenCalledWith("c_1", "your-turn");
    await expect(d.create("dev")).resolves.toBe("c_new");
    expect(d.draftOf).toBeTypeOf("function");
  });

  it("says where a listed conversation lives, and nothing for an unknown or removed one", async () => {
    await askAboutLines(lines, "dev", null);
    const d = deps();
    expect(d.listed("c_1")).toEqual({ workspace: "dev", state: "ended" });
    expect(d.listed("c_unknown")).toBeUndefined();
    expect(d.listed("c_gone")).toBeUndefined();
  });

  it("opens the conversation with its composer focused", async () => {
    await askAboutLines(lines, "dev", null);
    deps().open("c_1", "dev");
    expect(focus).toHaveBeenCalledWith("c_1");
    expect(prepared).toHaveBeenCalledWith({ kind: "r" }, "c_1", "dev", router.withConversation, "dev");
    expect(router.navigate).toHaveBeenCalledWith("/prepared-href");
  });

  it("knows no conversation when the list never arrived, after waiting a moment", async () => {
    vi.useFakeTimers();
    held.state = { data: undefined, status: "loading" };
    const done = askAboutLines(lines, "dev", null);
    await vi.advanceTimersByTimeAsync(3100);
    await done;
    expect(deps().listed("c_1")).toBeUndefined();
    expect(held.release).toHaveBeenCalledTimes(1);
  });

  it("does not wait for a list that failed", async () => {
    held.state = { data: undefined, status: "error" };
    await askAboutLines(lines, "dev", null);
    expect(flow.askAbout).toHaveBeenCalledTimes(1);
  });

  it("says a failure in a toast", async () => {
    flow.askAbout.mockRejectedValue(new Error("no git"));
    await askAboutLines(lines, "dev", null);
    expect(toastsMock.pushView).toHaveBeenCalledWith(expect.anything(), "prepared", "Papote", { text: "no git", tone: "danger", cause: "no git" }, null);
  });
});
