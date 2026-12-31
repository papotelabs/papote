// @vitest-environment jsdom
// The status line's parts when the row has no room for them (ui/dock/headFit.tsx): each leaves
// whole, drawn for screen readers only, so a chip's name stays whole; its tooltip still names it.
// The agent chip keeps its avatar and caret, the folder chip its icon (the label is its name),
// and the meter its ring and percent, or its cost before any model call.

import type { Conversation } from "@bindings/Conversation";
import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { FitPart } from "../src/state/headFit";

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: { plugins: {} } }),
}));

const { AgentChip } = await import("../src/ui/dock/AgentChip");
const { WorkingFolderChip } = await import("../src/ui/dock/WorkingFolderChip");
const { UsageMeter } = await import("../src/ui/dock/UsageMeter");
const { HeadFitProvider } = await import("../src/ui/dock/headFit");

const conversation = {
  id: "c_narrow", workspace: null, title: "Narrow", tags: [], state: "your-turn", agent: "assistant", provider: "demo", model: "demo",
  effort: "high", approvalMode: "never-ask", modelChosen: false, effortChosen: true, costMicros: 4_500_000, messageCount: 2,
  createdAt: 0, updatedAt: 0, contextTokens: 62_000, contextWindow: 200_000,
} as unknown as Conversation;

let dispose: (() => void) | undefined;
// jsdom has none: a popover follows its size with one.
beforeEach(() => { vi.stubGlobal("ResizeObserver", class { observe() { /* nothing to measure */ } disconnect() { /* nothing held */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; vi.unstubAllGlobals(); });

/** Draws `view` in a status line where only `kept` parts fit. */
function inLine(kept: readonly FitPart[], view: () => JSX.Element): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(HeadFitProvider, { value: (part: FitPart) => kept.includes(part), get children() { return view(); } }), host);
  return host;
}

const hidden = (el: Element | null | undefined) => el?.classList.contains("sr-only") === true;

describe("the agent chip in a narrow line", () => {
  it("keeps its avatar and caret; its name, model, effort and approval leave for screen readers and stay in its tooltip", () => {
    const host = inLine([], () => createComponent(AgentChip, { value: conversation, workspace: null, panelId: "p", conversation, onChoose: () => Promise.resolve() }));
    const chip = host.querySelector('[data-action="agent-chip"]');
    expect(hidden(chip?.querySelector('[data-chip="agent"]'))).toBe(true);
    expect(chip?.querySelector('[data-chip="agent"]')?.hasAttribute("data-fit-cut")).toBe(false);
    expect(hidden(chip?.querySelector('[data-chip="model"]'))).toBe(true);
    expect(hidden(chip?.querySelector('[data-chip="approval"]')?.parentElement)).toBe(true);
    expect(chip?.textContent).toContain("Assistant");
    expect(chip?.getAttribute("title")).toContain("Assistant");
  });

  it("draws its name and model where they fit, and marks them for the measure", () => {
    const host = inLine(["agent", "model"], () => createComponent(AgentChip, { value: conversation, workspace: null, panelId: "p", onChoose: () => Promise.resolve() }));
    const name = host.querySelector('[data-chip="agent"]');
    expect(hidden(name)).toBe(false);
    expect(name?.hasAttribute("data-fit-cut")).toBe(true);
    expect(hidden(host.querySelector('[data-chip="model"]'))).toBe(false);
    expect(hidden(host.querySelector('[data-chip="approval"]')?.parentElement)).toBe(true);
  });
});

describe("the folder chip in a narrow line", () => {
  it("keeps its icon, its label its name, and gives the label first in its popover", () => {
    const folder = { plugin: "git", path: "C:/work/x", label: "worktree papote/x" };
    const host = inLine([], () => createComponent(WorkingFolderChip, { folder, panelId: "wf", workspace: null }));
    const chip = host.querySelector<HTMLButtonElement>('[data-action="working-folder-chip"]');
    expect(chip?.textContent).toBe("");
    expect(chip?.getAttribute("aria-label")).toBe("worktree papote/x");
    chip?.click();
    expect(document.querySelector("[data-working-folder-label]")?.textContent).toBe("worktree papote/x");
  });
});

describe("the meter in a narrow line", () => {
  it("keeps the ring and the percent; the cost and the word leave for screen readers", () => {
    const host = inLine([], () => createComponent(UsageMeter, { conversation }));
    const meter = host.querySelector('[data-action="usage-meter"]');
    expect(hidden(meter?.querySelector('[data-meter="cost"]'))).toBe(true);
    expect(hidden(meter?.querySelector('[data-meter="word"]'))).toBe(true);
    expect(hidden(meter?.querySelector('[data-meter="share"]'))).toBe(false);
    // Its name holds what it shows.
    expect(meter?.textContent).toContain("31%");
  });

  it("keeps the cost before any model call", () => {
    const host = inLine([], () => createComponent(UsageMeter, { conversation: { ...conversation, contextTokens: undefined } }));
    expect(hidden(host.querySelector('[data-meter="cost"]'))).toBe(false);
  });

  it("says a size in tokens while no provider has reported the window", () => {
    const host = inLine([], () => createComponent(UsageMeter, { conversation: { ...conversation, contextWindow: undefined } }));
    expect(host.querySelector('[data-meter="tokens"]')?.textContent).toBe("62k tokens");
  });
});
