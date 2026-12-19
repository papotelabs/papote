// @vitest-environment jsdom
// The instructions of each model call in an open conversation (ConversationView.tsx, MessageView.tsx):
// a turn's first reply carries "Instructions" beside its name line; a later reply of the turn shows
// "Instructions changed" only when its call was given other instructions; a reply without the
// field shows nothing. The head's meta line still says the cost and the context (CostAndContext.tsx).

import type { Conversation } from "@bindings/Conversation";
import type { ConversationSnapshot } from "@bindings/ConversationSnapshot";
import type { PromptSources } from "@bindings/PromptSources";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const fakes = vi.hoisted((): { snapshot: unknown } => ({ snapshot: undefined }));

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  useConversation: () => () => ({ status: "ready", error: null, errorCode: null, data: fakes.snapshot }),
}));

const { ConversationView } = await import("../src/ui/dock/ConversationView");

const header = {
  id: "c_1", workspace: "dev", title: "Instructions", tags: [], state: "done", agent: "assistant", provider: "demo", model: "demo",
  effort: null, approvalMode: "important-only", modelChosen: false, effortChosen: false, costMicros: 1200, messageCount: 6,
  createdAt: 0, updatedAt: 0,
} as unknown as Conversation;

const RULES = { kind: "rules", origin: { kind: "papote" }, path: "crates/papote-core/src/rules.md", fingerprint: "a".repeat(40) } as const;
const WS = { kind: "workspaceInstructions", origin: { kind: "workspace" }, path: ".papote/instructions.md", fingerprint: "c".repeat(40) } as const;
const A: PromptSources = { fingerprint: "1".repeat(40), sources: [RULES] };
const B: PromptSources = { fingerprint: "2".repeat(40), sources: [RULES, WS] };

function snapshotOf(conversation: Conversation): ConversationSnapshot {
  const m = (id: string, turnId: string, role: string, text: string, promptSources?: PromptSources) =>
    ({ id, conversationId: conversation.id, turnId, role, status: "complete", createdAt: Number(id.slice(2)), blocks: [{ type: "text", text }], ...(promptSources ? { promptSources } : {}) });
  const turn = (id: string) => ({ id, conversationId: conversation.id, status: "completed", steps: 1, stepAllowance: 50, costMicros: 0, costAllowanceMicros: 1, interrupted: false, startedAt: 0, endedAt: 1000 });
  return {
    conversation,
    messages: {
      m_01: m("m_01", "r_1", "user", "Hello."),
      m_02: m("m_02", "r_1", "assistant", "First call.", A),
      m_03: m("m_03", "r_1", "assistant", "Same instructions.", A),
      m_04: m("m_04", "r_1", "assistant", "A plugin was added.", B),
      m_05: m("m_05", "r_2", "user", "Again."),
      m_06: m("m_06", "r_2", "assistant", "An older reply."),
    },
    cards: {},
    turns: { r_1: turn("r_1"), r_2: turn("r_2") },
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

function open(conversation: Conversation): void {
  fakes.snapshot = snapshotOf(conversation);
  host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ConversationView, { id: conversation.id, frame: null, full: false }), host);
}

const buttonOf = (id: string) => host.querySelector(`[data-message="${id}"] button[data-action="prompt-sources"]`);

describe("a conversation's instructions", () => {
  it("shows them by the turn's name line, and on a later reply only when they changed", () => {
    open(header);
    const head = buttonOf("m_02");
    expect(head?.textContent).toBe("Instructions");
    expect(head?.closest("[data-message]")?.querySelector("[data-turn-head]")).not.toBeNull();
    expect(buttonOf("m_03")).toBeNull();
    const changed = buttonOf("m_04");
    expect(changed?.textContent).toBe("Instructions changed");
    expect(changed?.hasAttribute("data-changed")).toBe(true);
    expect(buttonOf("m_06")).toBeNull();
    expect(host.querySelector('[data-message="m_06"] [data-turn-head]')).not.toBeNull();
  });

  it("says in the changed reply's popover which file was added", () => {
    open(header);
    (buttonOf("m_04") as HTMLButtonElement).click();
    const rows = [...document.querySelectorAll("[data-prompt-changes] [data-change]")];
    expect(rows.map((r) => [r.getAttribute("data-change"), r.getAttribute("data-prompt-source")])).toEqual([["added", WS.path]]);
  });

  it("keeps the cost and the context in the head's meta line", () => {
    open({ ...header, contextTokens: 84_000 });
    expect(host.querySelector("[data-context-tokens]")?.textContent).toBe("84k tokens");
    dispose?.();
    open({ ...header, contextTokens: 500, contextWindow: 200_000 });
    expect(host.querySelector("[data-context-window]")?.textContent).toBe("<1% context");
    dispose?.();
    open({ ...header, contextTokens: 16_000, contextWindow: 200_000 });
    expect(host.querySelector("[data-context-window]")?.textContent).toBe("8% context");
  });
});
