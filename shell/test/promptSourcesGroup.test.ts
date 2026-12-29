// @vitest-environment jsdom
// A later reply that only made tool calls is folded whole into the tool group of the reply before
// (ToolGroup.tsx), so it is not drawn itself: when its instructions changed, the closed group shows
// "Instructions changed" above its summary, for the first such reply; opened, each such reply shows
// its own and the group's goes, so it is never shown twice (state/promptSources.ts, foldedChanges).

import type { Conversation } from "@bindings/Conversation";
import type { ConversationSnapshot } from "@bindings/ConversationSnapshot";
import type { PromptSources } from "@bindings/PromptSources";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { foldedChanges, type PromptView } from "../src/state/promptSources";

const fakes = vi.hoisted((): { snapshot: unknown } => ({ snapshot: undefined }));

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  useConversation: () => () => ({ status: "ready", error: null, errorCode: null, data: fakes.snapshot }),
}));

const { ConversationView } = await import("../src/ui/dock/ConversationView");

const header = {
  id: "c_1", workspace: "dev", title: "Folded", tags: [], state: "done", agent: "assistant", provider: "demo", model: "demo",
  effort: null, approvalMode: "important-only", modelChosen: false, effortChosen: false, costMicros: 0, messageCount: 6,
  createdAt: 0, updatedAt: 0,
} as unknown as Conversation;

const RULES = { kind: "rules", origin: { kind: "papote" }, path: "crates/papote-core/src/rules.md", fingerprint: "a".repeat(40) } as const;
const WS = { kind: "workspaceInstructions", origin: { kind: "workspace" }, path: ".papote/instructions.md", fingerprint: "c".repeat(40) } as const;
const A: PromptSources = { fingerprint: "1".repeat(40), sources: [RULES] };
const B: PromptSources = { fingerprint: "2".repeat(40), sources: [RULES, WS] };
const C: PromptSources = { fingerprint: "3".repeat(40), sources: [WS] };

/**
 * One turn: m_02 says a word then calls a tool, m_03 to m_05 only call tools (folded whole into
 * m_02's group), m_06 answers. `calls`: the instructions of m_03, m_04 and m_05.
 */
function snapshotOf(calls: [PromptSources, PromptSources, PromptSources]): ConversationSnapshot {
  const text = (t: string) => ({ type: "text", text: t });
  const call = (id: string) => ({ type: "toolCall", id, name: "files.read", input: {} });
  const m = (id: string, role: string, blocks: unknown[], promptSources?: PromptSources) =>
    ({ id, conversationId: header.id, turnId: "r_1", role, status: "complete", createdAt: Number(id.slice(2)), blocks, ...(promptSources ? { promptSources } : {}) });
  return {
    conversation: header,
    messages: {
      m_01: m("m_01", "user", [text("Read them.")]),
      m_02: m("m_02", "assistant", [text("Reading."), call("t_1")], A),
      m_03: m("m_03", "assistant", [call("t_2")], calls[0]),
      m_04: m("m_04", "assistant", [call("t_3")], calls[1]),
      m_05: m("m_05", "assistant", [call("t_4")], calls[2]),
      m_06: m("m_06", "assistant", [text("Done.")], calls[2]),
    },
    cards: {},
    turns: { r_1: { id: "r_1", conversationId: header.id, status: "completed", steps: 5, stepAllowance: 50, costMicros: 0, costAllowanceMicros: 1, interrupted: false, startedAt: 0, endedAt: 1000 } },
    feedback: {},
  } as unknown as ConversationSnapshot;
}

let dispose: (() => void) | undefined;
let host: HTMLElement;

beforeEach(() => {
  vi.stubGlobal("ResizeObserver", class { observe() { /* nothing to measure */ } disconnect() { /* nothing held */ } });
  Element.prototype.scrollIntoView = () => undefined;
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; vi.unstubAllGlobals(); });

function open(calls: [PromptSources, PromptSources, PromptSources]): void {
  fakes.snapshot = snapshotOf(calls);
  host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ConversationView, { id: header.id, frame: null, full: false }), host);
}

const group = () => host.querySelector<HTMLDetailsElement>("details[data-tool-group]");
const groupButton = () => host.querySelector<HTMLButtonElement>('[data-group-prompt] button[data-action="prompt-sources"]');
/** The replies that show "Instructions changed", by the message each button names. */
const changedShown = () =>
  [...host.querySelectorAll('button[data-action="prompt-sources"][data-changed]')].map((b) => b.getAttribute("aria-controls"));
async function unfold(): Promise<void> {
  const g = group();
  if (g === null) throw new Error("no tool group");
  g.open = true;
  await vi.waitFor(() => { expect(groupButton()).toBeNull(); });
}

describe("instructions changed inside a folded tool group", () => {
  it("shows the change on the closed group, then on its reply once opened, never twice", async () => {
    open([B, B, B]);
    expect(group()?.hasAttribute("open")).toBe(false);
    expect(host.querySelector('[data-message="m_03"]')?.hasAttribute("data-folded")).toBe(true);
    expect(groupButton()?.textContent).toBe("Instructions changed");
    expect(changedShown()).toEqual(["instructions-m_03"]);
    // The group's button comes before its summary, where a later reply's would stand.
    expect(groupButton()?.closest("[data-group-prompt]")?.nextElementSibling).toBe(group());
    await unfold();
    expect(host.querySelector('[data-message="m_03"] button[data-changed]')?.textContent).toBe("Instructions changed");
    expect(changedShown()).toEqual(["instructions-m_03"]);
  });

  it("opens the first change's popover from the closed group", () => {
    open([B, B, B]);
    groupButton()?.click();
    const rows = [...document.querySelectorAll("#instructions-m_03 [data-prompt-changes] [data-change]")];
    expect(rows.map((r) => [r.getAttribute("data-change"), r.getAttribute("data-prompt-source")])).toEqual([["added", WS.path]]);
  });

  it("shows one button for two changes while closed, each on its reply once opened", async () => {
    open([B, B, C]);
    expect(changedShown()).toEqual(["instructions-m_03"]);
    await unfold();
    expect(changedShown()).toEqual(["instructions-m_03", "instructions-m_05"]);
    expect(host.querySelector('[data-message="m_05"] button[data-changed]')).not.toBeNull();
    expect(host.querySelector('[data-message="m_04"] button[data-action="prompt-sources"]')).toBeNull();
  });

  it("shows nothing on a group whose instructions did not change", async () => {
    open([A, A, A]);
    expect(group()).not.toBeNull();
    expect(groupButton()).toBeNull();
    expect(changedShown()).toEqual([]);
    expect(host.querySelector('[data-message="m_02"] button[data-action="prompt-sources"]')?.textContent).toBe("Instructions");
    const g = group();
    if (g === null) throw new Error("no tool group");
    // The view's own toggle listener was added first, so it has run when this one does.
    const toggled = new Promise((done) => { g.addEventListener("toggle", done, { once: true }); });
    g.open = true;
    await toggled;
    expect(changedShown()).toEqual([]);
  });
});

describe("foldedChanges", () => {
  const view = (changed: boolean): PromptView => ({ sources: A, at: 0, beforeAt: null, changes: changed ? [] : null });
  const views: Record<string, PromptView> = { m_1: view(true), m_2: view(true), m_3: view(false), m_4: view(true) };
  const prompt = (id: string) => views[id];

  it("keeps the changed replies folded whole, in order", () => {
    const hidden = (id: string) => id !== "m_1";
    expect(foldedChanges(["m_1", "m_2", "m_3", "m_4", "m_5"], hidden, prompt).map((c) => c.message)).toEqual(["m_2", "m_4"]);
  });

  it("is empty without the instructions", () => {
    expect(foldedChanges(["m_2"], () => true, undefined)).toEqual([]);
  });
});
