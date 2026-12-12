// Starting a preset with the real effects (state/preparedStart.ts): the workspace's options asked,
// the conversation created with the expanded prompt as its draft, opened and focused; a missing
// fact or a failed create said in a toast; a failed options request falling back to what is held.

import { beforeEach, describe, expect, it, vi } from "vitest";

const h = vi.hoisted(() => ({
  log: [] as string[],
  toasts: [] as string[],
  choicesFail: false,
  createFail: null as Error | null,
}));

vi.mock("../src/state/client", () => ({
  connection: {
    request: (method: string, params: { workspace: string }) => {
      h.log.push(`${method} ${params.workspace}`);
      return h.choicesFail ? Promise.reject(new Error("offline")) : Promise.resolve({ agents: [], providers: [] });
    },
  },
  createConversation: (workspace: string) => {
    h.log.push(`create ${workspace}`);
    return h.createFail ? Promise.reject(h.createFail) : Promise.resolve("c_new");
  },
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));
vi.mock("../src/state/choices", () => ({ choices: { options: null }, workspaceAgents: {} }));
vi.mock("../src/state/drafts", () => ({ setDraft: (c: string, text: string) => { h.log.push(`draft ${c} ${text}`); } }));
vi.mock("../src/state/preparedNotes", () => ({
  setNote: () => undefined,
  requestComposerFocus: (c: string) => { h.log.push(`focus ${c}`); },
}));
vi.mock("../src/state/router", () => ({
  navigate: (to: string) => { h.log.push(`navigate ${to}`); },
  route: () => ({ name: "home" }),
  withConversation: (c: string) => `/?c=${c}`,
  workspaceParam: () => null,
}));
vi.mock("../src/state/toasts", () => ({
  toasts: { pushView: (_o: unknown, _id: unknown, _from: string, t: { text: string }) => { h.toasts.push(t.text); } },
}));

const { runPreset, startPrepared } = await import("../src/state/preparedStart");

beforeEach(() => {
  h.log.length = 0;
  h.toasts.length = 0;
  h.choicesFail = false;
  h.createFail = null;
});

describe("startPrepared", () => {
  it("creates the conversation with the expanded prompt, opens it and focuses its composer", async () => {
    const outcome = await startPrepared({ plugin: "files", prompt: "Explain {file}" }, { workspace: "dev", context: { file: "a.rs" } });
    expect(outcome).toMatchObject({ ok: true, conversation: "c_new" });
    expect(h.log).toEqual(["conversation.choices dev", "create dev", "draft c_new Explain a.rs", "focus c_new", "navigate /?c=c_new"]);
    expect(h.toasts).toEqual([]);
  });

  it("says a missing fact in a toast and creates nothing", async () => {
    const outcome = await startPrepared({ plugin: "files", prompt: "Explain {file}" }, { workspace: "dev", context: {} });
    expect(outcome.ok).toBe(false);
    expect(h.log).toEqual([]);
    expect(h.toasts).toHaveLength(1);
  });

  it("still starts when the options cannot be had, and says a failed create", async () => {
    h.choicesFail = true;
    expect((await startPrepared({ plugin: "own", prompt: "Hi" }, { workspace: "dev", context: {} })).ok).toBe(true);
    h.createFail = new Error("refused");
    const outcome = await startPrepared({ plugin: "own", prompt: "Hi" }, { workspace: "dev", context: {} });
    expect(outcome).toEqual({ ok: false, message: "refused" });
    expect(h.toasts).toEqual(["refused"]);
  });
});

describe("runPreset", () => {
  it("does nothing for an item lacking a fact, and calls onStarted once started", async () => {
    let started = 0;
    const place = { workspace: "dev", context: {}, onStarted: () => { started += 1; } };
    const preset = { plugin: "own", prompt: "Hi" };
    await runPreset(place, { preset, missing: ["file"] } as unknown as Parameters<typeof runPreset>[1]);
    expect(h.log).toEqual([]);
    await runPreset(place, { preset, missing: [] } as unknown as Parameters<typeof runPreset>[1]);
    expect(started).toBe(1);
  });
});
