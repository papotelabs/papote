// @vitest-environment jsdom
// The open conversation's header, "Status line" (mockups: conversation/header-redo): two rows,
// whose DOM order is the order seen (so Tab follows it); the state in words; the agent's avatar in
// its chip; the usage meter and its Details popover (cost, context with Compact, the model an
// outside agent ran, tags with Edit tags…, plugin pills); the turn notice under the head only while
// it lasts; the loading row; and Details closed when another conversation takes its place.

import type { Conversation } from "@bindings/Conversation";
import type { ConversationSnapshot } from "@bindings/ConversationSnapshot";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const fakes = vi.hoisted(() => {
  const state: { snapshot: unknown; status: "ready" | "loading" } = { snapshot: undefined, status: "ready" };
  return state;
});

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  useConversation: () => () => (fakes.status === "ready"
    ? { status: "ready", error: null, errorCode: null, data: fakes.snapshot }
    : { status: "loading", error: null, errorCode: null, data: undefined }),
}));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: { plugins: {} } }),
}));

const { ConversationView } = await import("../src/ui/dock/ConversationView");

const AT = new Date(2026, 11, 30, 10, 42).getTime();
const base = {
  id: "c_head", workspace: "dev", title: "Linux compatibility check", tags: ["linux"], state: "your-turn", agent: "assistant",
  provider: "demo", model: "demo", effort: null, approvalMode: "important-only", modelChosen: false, effortChosen: false,
  costMicros: 4_500_000, messageCount: 0, createdAt: AT, updatedAt: AT, contextTokens: 62_000, contextWindow: 200_000,
} as unknown as Conversation;

function snapshotOf(conversation: Conversation): ConversationSnapshot {
  return { conversation, messages: {}, cards: {}, turns: {}, feedback: {} };
}

let dispose: (() => void) | undefined;
let host: HTMLElement;

beforeEach(() => {
  fakes.status = "ready";
  vi.stubGlobal("ResizeObserver", class { observe() { /* nothing to measure */ } disconnect() { /* nothing held */ } });
  Element.prototype.scrollIntoView = () => undefined;
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
  HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; vi.unstubAllGlobals(); });

function open(conversation: Conversation): void {
  fakes.snapshot = snapshotOf(conversation);
  host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ConversationView, { id: conversation.id, frame: null, full: false }), host);
}

const head = () => host.querySelector<HTMLElement>("[data-conversation-head]");
const q = (selector: string) => document.querySelector<HTMLElement>(selector);
const button = (selector: string) => document.querySelector<HTMLButtonElement>(selector);
const before = (a: Element | null, b: Element | null) => a !== null && b !== null && (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;

describe("the header's two rows", () => {
  it("holds Back, the title whole in its tooltip, Stop and ⋯ on the first", () => {
    open({ ...base, state: "needs-you" });
    const top = head()?.firstElementChild;
    const title = top?.querySelector("h2");
    expect(title?.textContent).toBe("Linux compatibility check");
    expect(title?.getAttribute("title")).toBe("Linux compatibility check");
    const back = top?.querySelector('[data-action="back-to-list"]') ?? null;
    const stop = top?.querySelector('[data-action="stop-turn"]') ?? null;
    const menu = top?.querySelector('[data-action="conversation-menu"]') ?? null;
    expect(before(back, title ?? null) && before(title ?? null, stop) && before(stop, menu)).toBe(true);
  });

  it("holds the state in words, the chip with the avatar inside it, the folder chip, the tags and the meter, in that order in the DOM", () => {
    open({ ...base, state: "needs-you", workingFolder: { plugin: "git", path: "C:/work/x", label: "worktree papote/x" } });
    const line = head()?.querySelector("[data-status-line]");
    const state = line?.querySelector("[data-state]") ?? null;
    const chip = line?.querySelector('[data-action="agent-chip"]') ?? null;
    const folder = line?.querySelector('[data-action="working-folder-chip"]') ?? null;
    const tags = line?.querySelector("[data-tags]") ?? null;
    const meter = line?.querySelector('[data-action="usage-meter"]') ?? null;
    expect(before(state, chip) && before(chip, folder) && before(folder, tags) && before(tags, meter)).toBe(true);
    // Never its mark alone: the words are drawn.
    expect(state?.querySelector(".st-l")?.textContent.trim()).toBe("Needs you");
    // The avatar is in the chip, before the agent's name.
    expect(chip?.querySelector('[data-chip="agent"]')?.previousElementSibling).not.toBeNull();
    expect(folder?.textContent).toContain("worktree papote/x");
    expect(folder?.getAttribute("title")).toMatch(/^Works in .*: worktree papote\/x\nC:\/work\/x$/);
  });

  it("says the outside agent's turn notice under the head, and its model only in Details and the chip's tooltip", () => {
    const session = { provider: "claude-code", sessionId: "s", model: "claude-opus-5-6", synced: null, plan: null, planMicros: 0, planCostMicros: 0, notice: "Claude Code is retrying: overloaded" };
    open({ ...base, provider: "claude-code", model: "claude-opus-5-6", outsideSession: session });
    expect(host.querySelector('[data-run="notice"]')?.textContent).toBe("Claude Code is retrying: overloaded");
    expect(host.querySelector('[data-run="model"]')).toBeNull();
    // The chip's tooltip says it on its second line.
    expect(q('[data-action="agent-chip"]')?.getAttribute("title")?.split("\n")[1]).toMatch(/ ran Opus 5\.6$/);
  });

  it("keeps two rows while the conversation loads", () => {
    fakes.status = "loading";
    open(base);
    expect(head()?.querySelector("h2")?.textContent).toBe("Loading…");
    expect(head()?.querySelector('[data-status-line="loading"]')).not.toBeNull();
  });
});

describe("the usage meter", () => {
  it("says the cost, the share as a ring and a percent, and the word, named by what it says", () => {
    open(base);
    const meter = q('[data-action="usage-meter"]');
    expect(meter?.querySelector('[data-meter="cost"]')?.textContent).toBe("$4.50");
    expect(meter?.querySelector('[data-meter="share"]')?.textContent).toBe("31%");
    expect(meter?.querySelector("svg circle[stroke-dasharray]")?.getAttribute("stroke-dasharray")).toBe("31 100");
    expect(meter?.querySelector('[data-meter="word"]')?.textContent).toBe("context");
    expect(meter?.getAttribute("title")).toBe("Cost $4.50, context 31% full. Show the details");
    expect(meter?.getAttribute("data-usage")).toBe("neutral");
  });

  it("warns from 80% and alarms from 95%", () => {
    open({ ...base, contextTokens: 170_000 });
    expect(q('[data-action="usage-meter"]')?.getAttribute("data-usage")).toBe("warning");
    dispose?.();
    open({ ...base, contextTokens: 194_000 });
    expect(q('[data-action="usage-meter"]')?.getAttribute("data-usage")).toBe("danger");
  });

  it("says the cost alone before any model call", () => {
    open({ ...base, costMicros: 0, contextTokens: undefined, contextWindow: undefined });
    const meter = q('[data-action="usage-meter"]');
    expect(meter?.textContent).toBe("$0.00");
    expect(meter?.querySelector("svg")).toBeNull();
  });
});

describe("Details", () => {
  const outside = {
    ...base,
    state: "working",
    provider: "claude-code",
    model: "claude-opus-5-6",
    outsideSession: { provider: "claude-code", sessionId: "s", model: "claude-opus-5-6", synced: null, plan: null, notice: null },
    meta: [{ plugin: "git", key: "pr:o/r#412", kind: "pull-request", label: "#412", state: "open" }],
  } as unknown as Conversation;

  it("opens from the meter with the title, the cost and why it is an estimate, the context, the model that ran, tags and plugin pills", () => {
    open(outside);
    button('[data-action="usage-meter"]')?.click();
    const details = q("[data-usage-details]");
    expect(details?.firstElementChild?.textContent).toBe("Linux compatibility check");
    expect(details?.querySelector('[data-details="cost"]')?.textContent).toContain("$4.50 est.");
    expect(details?.querySelector('[data-details="cost"]')?.textContent).toContain("An estimate at list price");
    expect(details?.querySelector('[data-details="context"]')?.textContent).toContain("31% · 62,000 of 200,000 tokens");
    expect(details?.querySelector('[role="progressbar"]')?.getAttribute("aria-valuenow")).toBe("62000");
    expect(details?.querySelector('[data-run="model"]')?.textContent).toMatch(/ran Opus 5\.6$/);
    expect(details?.querySelector('[data-tag="linux"]')).not.toBeNull();
    expect(details?.querySelector('[data-meta-item="pr:o/r#412"]')?.textContent).toBe("#412");
    // A running turn is stopped before it is compacted, and its tags kept as they are.
    expect(details?.querySelector<HTMLButtonElement>('[data-action="details-compact"]')?.disabled).toBe(true);
    expect(details?.querySelector<HTMLButtonElement>('[data-action="details-edit-tags"]')?.disabled).toBe(true);
  });

  it("opens the tags dialog from Edit tags…, in place of itself", () => {
    open(base);
    button('[data-action="usage-meter"]')?.click();
    const edit = button('[data-action="details-edit-tags"]');
    expect(edit?.disabled).toBe(false);
    edit?.click();
    expect(q("[data-usage-details]")).toBeNull();
    // The meter's own dialog, not the ⋯ menu's.
    expect(document.querySelector<HTMLDialogElement>('[data-status-line] [data-dialog="conversation-tags"]')?.open).toBe(true);
  });

  it("says there is nothing to compact yet before a model call", () => {
    open({ ...base, contextTokens: undefined });
    button('[data-action="usage-meter"]')?.click();
    expect(q('[data-details="context"]')?.textContent).toContain("Nothing yet");
    expect(q('[data-action="details-compact"]')).toBeNull();
  });

  it("is closed when another conversation takes its place", () => {
    const [id, setId] = createSignal("c_head");
    fakes.snapshot = snapshotOf(base);
    host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(ConversationView, { get id() { return id(); }, frame: null, full: false }), host);
    button('[data-action="usage-meter"]')?.click();
    expect(q("[data-usage-details]")).not.toBeNull();
    fakes.snapshot = snapshotOf({ ...base, id: "c_other", title: "Another" });
    setId("c_other");
    expect(q("[data-usage-details]")).toBeNull();
    expect(head()?.querySelector("h2")?.textContent).toBe("Another");
  });
});
