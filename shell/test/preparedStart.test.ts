// Starting a preset with the real effects (state/preparedStart.ts): the workspace's options asked,
// the core's rendering of the prompt as the new conversation's draft, opened and focused; a failed
// render or create said in a toast; a failed options request falling back to what is held; a
// preset that asks for something opening the Start dialog instead.

import type { PreparedPreset } from "@bindings/PreparedPreset";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { formOf } from "../src/state/preparedSettings";

const h = vi.hoisted(() => {
  const render: Record<string, unknown> = { status: "rendered", text: "Explain a.rs", env: [], papote: {}, inputs: [] };
  return { log: [] as string[], toasts: [] as string[], choicesFail: false, createFail: null as Error | null, render };
});

vi.mock("../src/state/client", () => ({
  connection: {
    request: (method: string, params: { workspace: string }) => {
      h.log.push(`${method} ${params.workspace}`);
      if (method === "prepared.render") return Promise.resolve(h.render);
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

const { runPreset, startPrepared, testStart } = await import("../src/state/preparedStart");
const { closeStartDialog, startRequest } = await import("../src/state/preparedDialog");

beforeEach(() => {
  h.log.length = 0;
  h.toasts.length = 0;
  h.choicesFail = false;
  h.createFail = null;
  h.render = { status: "rendered", text: "Explain a.rs", env: [], papote: {}, inputs: [] };
  closeStartDialog();
});

describe("startPrepared", () => {
  it("creates the conversation with the core's rendering as its draft, opens it and focuses its composer", async () => {
    const outcome = await startPrepared({ plugin: "files", id: "files.explain" }, { workspace: "dev", place: "files.tree-row", context: { file: "a.rs" } });
    expect(outcome).toMatchObject({ ok: true, conversation: "c_new" });
    expect(h.log).toEqual(["prepared.render dev", "conversation.choices dev", "create dev", "draft c_new Explain a.rs", "focus c_new", "navigate /?c=c_new"]);
    expect(h.toasts).toEqual([]);
  });

  it("says a failed render in a toast and creates nothing", async () => {
    h.render = { status: "failed", line: 1, message: "undefined value" };
    const outcome = await startPrepared({ plugin: "files", id: "files.explain" }, { workspace: "dev", place: "start", context: {} });
    expect(outcome.ok).toBe(false);
    expect(h.log).toEqual(["prepared.render dev"]);
    expect(h.toasts).toHaveLength(1);
  });

  it("still starts when the options cannot be had, and says a failed create", async () => {
    h.choicesFail = true;
    expect((await startPrepared({ plugin: "own" }, { workspace: "dev", context: {} })).ok).toBe(true);
    h.createFail = new Error("refused");
    const outcome = await startPrepared({ plugin: "own" }, { workspace: "dev", context: {} });
    expect(outcome).toEqual({ ok: false, message: "refused" });
    expect(h.toasts).toEqual(["refused"]);
  });
});

function itemOf(preset: Record<string, unknown>, extra: Record<string, unknown> = {}): Parameters<typeof runPreset>[1] {
  return { preset: { id: "own.1", plugin: "own", places: ["start"], inputs: [], needs: [], needsDialog: false, ...preset }, missing: [], place: "start", rawPlace: "start", file: null, ...extra } as unknown as Parameters<typeof runPreset>[1];
}

describe("runPreset", () => {
  it("does nothing for an item lacking a fact, and calls onStarted once started", async () => {
    let started = 0;
    const place = { workspace: "dev", context: {}, onStarted: () => { started += 1; } };
    await runPreset(place, itemOf({}, { missing: ["file"] }));
    expect(h.log).toEqual([]);
    await runPreset(place, itemOf({}));
    expect(started).toBe(1);
    expect(h.log).toContain("prepared.render dev");
    expect(startRequest()).toBeNull();
  });

  it("opens the Start dialog, and renders nothing yet, for a preset that asks for something", async () => {
    let started = 0;
    const item = itemOf({ needsDialog: true, title: "Review" }, { rawPlace: "new-menu", file: "src/a.rs" });
    await runPreset({ workspace: "dev", context: { selection: "x = 1", file: "a.rs" }, onStarted: () => { started += 1; } }, item);
    expect(h.log).toEqual([]);
    expect(started).toBe(1);
    expect(startRequest()).toMatchObject({
      workspace: "dev",
      place: "new-menu",
      test: false,
      file: "src/a.rs",
      selection: "x = 1",
      facts: { file: "a.rs", workspace: "dev", plugin: "own" },
    });
  });
});

describe("testStart", () => {
  it("opens the dialog in draft mode on the form, with a sample for each fact the template names", () => {
    const form = { ...formOf(null), title: "Ask", prompt: "Reply to {{ fact.message }}", places: ["conversation/message"] };
    testStart("dev", form, null);
    expect(startRequest()).toMatchObject({
      test: true,
      place: "conversation/message",
      facts: { message: "‹message›", workspace: "dev" },
      draft: { prompt: "Reply to {{ fact.message }}", places: ["conversation/message"] },
      preset: { title: "Ask" },
    });
  });

  it("keeps a plugin's own places for the draft, and names an untitled one by a sample", () => {
    const saved = { id: "files.explain", plugin: "files", places: ["files.tree-row"] } as unknown as PreparedPreset;
    testStart("dev", { ...formOf(null), prompt: "x", places: ["start"] }, saved);
    expect(startRequest()).toMatchObject({ place: "files.tree-row", draft: { places: ["files.tree-row"] }, facts: { plugin: "files" } });
    expect(startRequest()?.preset.title).toBe("‹draft›");
  });
});
