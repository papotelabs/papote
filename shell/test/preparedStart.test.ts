// @vitest-environment jsdom
// Starting a preset with the real effects (state/preparedStart.ts): the workspace's options asked,
// the message rendered by the core, the conversation created from the preset with it as its draft,
// opened and focused; a failed render or create said in a toast; a failed options request falling
// back to what is held; a preset with a Start dialog opening it; the open tab's selection read.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { MAX_SELECTION_CHARS, cutLine } from "../src/state/prepared";
import { presetFixture } from "./preparedFixtures";

interface Held {
  log: string[];
  params: [string, unknown][];
  toasts: string[];
  /** Each toast's button and what it runs. */
  actions: { label: string | undefined; run: (() => void) | null }[];
  choicesFail: boolean;
  createFail: Error | null;
  /** What `prepared.render` answers (set before each test). */
  render: unknown;
}

const h = vi.hoisted((): Held => ({ log: [], params: [], toasts: [], actions: [], choicesFail: false, createFail: null, render: null }));

vi.mock("../src/state/client", () => ({
  connection: {
    request: (method: string, params: { workspace: string }) => {
      h.log.push(`${method} ${params.workspace}`);
      h.params.push([method, params]);
      if (method === "conversation.choices") return h.choicesFail ? Promise.reject(new Error("offline")) : Promise.resolve({ agents: [], providers: [] });
      if (method === "prepared.render") return Promise.resolve(h.render);
      return h.createFail ? Promise.reject(h.createFail) : Promise.resolve({ conversation: { id: "c_new" } });
    },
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
  conversationParam: () => null,
}));
vi.mock("../src/state/toasts", () => ({
  toasts: {
    pushView: (_o: unknown, _id: unknown, _from: string, t: { text: string; action?: { label: string } }, run: (() => void) | null) => {
      h.toasts.push(t.text);
      h.actions.push({ label: t.action?.label, run });
    },
  },
}));

const { runPreset, sayStartedLate, selectionInTab, selectionOf, startPrepared } = await import("../src/state/preparedStart");
const { closeStartDialog, startDialog } = await import("../src/state/preparedDialog");

beforeEach(() => {
  h.log.length = 0;
  h.params.length = 0;
  h.toasts.length = 0;
  h.actions.length = 0;
  h.choicesFail = false;
  h.createFail = null;
  h.render = { status: "rendered", text: "Explain a.rs", env: [], papote: {}, inputs: [], parts: [], at: "t", missingInputs: [] };
});
afterEach(() => {
  closeStartDialog();
  document.body.innerHTML = "";
  window.getSelection()?.removeAllRanges();
});

const item = (over: Parameters<typeof presetFixture>[1] = {}, missing: string[] = []) => {
  const preset = presetFixture("files.explain", over);
  return { preset, plugin: null, id: `prepared.${preset.id}`, icon: "wand", missing };
};

describe("startPrepared", () => {
  it("renders, creates the conversation from the preset, prefills it, opens it and focuses its composer", async () => {
    const outcome = await startPrepared({ id: "files.explain", plugin: "files" }, { workspace: "dev", place: "files.tree-row", context: { file: "a.rs" } });
    expect(outcome).toMatchObject({ ok: true, conversation: "c_new" });
    expect(h.log).toEqual(["prepared.render dev", "conversation.choices dev", "conversation.create dev", "draft c_new Explain a.rs", "focus c_new", "navigate /?c=c_new"]);
    expect(h.params.find(([m]) => m === "conversation.create")?.[1]).toEqual({ workspace: "dev", choice: {}, preset: "files.explain" });
    expect(h.toasts).toEqual([]);
  });

  it("says a failed render in a toast and creates nothing", async () => {
    h.render = { status: "failed", message: "fact.file is undefined", missingEnv: [], missingInputs: [], parts: [] };
    const outcome = await startPrepared({ id: "files.explain", plugin: "files", title: "Explain" }, { workspace: "dev", context: {} });
    expect(outcome.ok).toBe(false);
    expect(h.log).toEqual(["prepared.render dev"]);
    expect(h.toasts).toEqual(["Explain could not be written: fact.file is undefined"]);
  });

  it("still starts when the options cannot be had, and says a failed create", async () => {
    h.choicesFail = true;
    expect((await startPrepared({ plugin: "own" }, { workspace: "dev", context: {} })).ok).toBe(true);
    h.createFail = new Error("refused");
    const outcome = await startPrepared({ plugin: "own", choice: { agent: "a" } }, { workspace: "dev", context: {} });
    expect(outcome).toEqual({ ok: false, message: "refused" });
    // The options unknown, the setup is not checked: create's own refusal is what is said.
    expect(h.params.at(-1)?.[1]).toEqual({ workspace: "dev", choice: { agent: "a" } });
    expect(h.toasts).toEqual(["refused"]);
  });
});

describe("sayStartedLate", () => {
  it("says a start answered after its dialog closed, with Open opening the conversation", () => {
    sayStartedLate("c_late", "dev");
    expect(h.toasts).toEqual(["The prepared conversation started and its message was sent."]);
    expect(h.actions[0]?.label).toBe("Open");
    h.actions[0]?.run?.();
    expect(h.log).toEqual(["focus c_late", "navigate /?c=c_late"]);
  });
});

describe("runPreset", () => {
  const place = (onStarted: () => void) => ({ workspace: "dev", place: "files.tree-row", context: { path: "a.rs" }, onStarted });

  it("does nothing for an item lacking a fact, and calls onStarted once started", async () => {
    let started = 0;
    await runPreset(place(() => { started += 1; }), item({}, ["path"]));
    expect(h.log).toEqual([]);
    await runPreset(place(() => { started += 1; }), item());
    expect(started).toBe(1);
  });

  it("opens the Start dialog for a preset that needs it, with the facts as text, the selection and the file", async () => {
    const onStarted = vi.fn();
    const preset = item({ inputs: [{ name: "ticket", type: "text" }] });
    await runPreset({ ...place(onStarted), context: { path: "a.rs", n: 2 }, selection: "picked", file: "src/a.rs" }, preset);
    expect(h.log).toEqual([]);
    expect(startDialog()?.request).toMatchObject({ workspace: "dev", place: "files.tree-row", facts: { path: "a.rs", n: "2" }, selection: "picked", file: "src/a.rs", onStarted });
    expect(startDialog()?.request.preset.id).toBe("files.explain");
    expect(onStarted).not.toHaveBeenCalled();
  });

  it("cuts the selection once, for the dialog and the unsent path alike", async () => {
    const long = "s".repeat(MAX_SELECTION_CHARS + 10);
    const cut = `${"s".repeat(MAX_SELECTION_CHARS)}\n${cutLine(10)}`;
    await runPreset({ ...place(() => undefined), selection: long }, item());
    expect((h.params[0]?.[1] as { selection?: string }).selection).toBe(cut);
    await runPreset({ ...place(() => undefined), selection: long }, item({ inputs: [{ name: "t", type: "text" }] }));
    expect(startDialog()?.request.selection).toBe(cut);
  });

  it("sends the place as the preset lists it, not the shell's normalised form", async () => {
    const pane = item({ places: ["pane:explorer/item"] });
    await runPreset({ ...place(() => undefined), place: "pane:files:explorer/item" }, pane);
    expect(h.params[0]?.[1]).toMatchObject({ place: "pane:explorer/item" });
    await runPreset({ ...place(() => undefined), place: "pane:files:explorer/item" }, item({ places: ["pane:explorer/item"], inputs: [{ name: "t", type: "text" }] }));
    expect(startDialog()?.request.place).toBe("pane:explorer/item");
  });

  it("sends the code editor's selection fact as papote.selection, before the tab's", async () => {
    await runPreset({ ...place(() => undefined), context: { path: "a.rs", selection: "from editor" }, selection: "from tab" }, item());
    expect(h.params[0]?.[1]).toMatchObject({ selection: "from editor", facts: { selection: "from editor" } });
    expect(selectionOf({}, "tab")).toBe("tab");
    expect(selectionOf({ selection: "" }, undefined)).toBeUndefined();
  });
});

describe("selectionInTab", () => {
  it("is the text selected inside the work area only", () => {
    document.body.innerHTML = `<main id="work-area"><p id="in">inside text</p></main><aside><p id="out">outside</p></aside>`;
    const select = (id: string) => {
      const range = document.createRange();
      range.selectNodeContents(document.getElementById(id) as Node);
      window.getSelection()?.removeAllRanges();
      window.getSelection()?.addRange(range);
    };
    expect(selectionInTab()).toBeUndefined();
    select("in");
    expect(selectionInTab()).toBe("inside text");
    select("out");
    expect(selectionInTab()).toBeUndefined();
    document.body.innerHTML = `<p id="out">no area</p>`;
    select("out");
    expect(selectionInTab()).toBeUndefined();
  });
});
