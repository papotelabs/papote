// @vitest-environment jsdom
// The ⋯ menu of an open conversation drawn (ui/dock/ConversationMenu.tsx): its worktree item,
// "Switch to branch / worktree", presses showWorktreeInTabs.

import type { Conversation } from "@bindings/Conversation";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const shown = vi.hoisted(() => vi.fn());
vi.mock("../src/state/conversationWorktree", () => ({ showWorktreeInTabs: shown }));

const { ConversationMenu } = await import("../src/ui/dock/ConversationMenu");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
  }
  if (typeof HTMLDialogElement.prototype.close !== "function") {
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; shown.mockReset(); });

const flush = async () => { for (let i = 0; i < 3; i++) await new Promise((r) => setTimeout(r, 0)); };

const conversation = (over: Record<string, unknown> = {}) => ({
  id: "c_1", workspace: "dev", state: "your-turn", provider: "demo", model: "default", tags: [],
  workingFolder: { plugin: "git", path: ".papote/work/fix-x", label: "worktree fix-x" },
  ...over,
}) as unknown as Conversation;

async function open(c: Conversation, frame: string | null = "dev") {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ConversationMenu, { conversation: c, frame, full: false, onBack: () => undefined, onError: () => undefined }), host);
  host.querySelector<HTMLElement>('[data-action="conversation-menu"]')?.click();
  await flush();
}
const item = (action: string) => document.querySelector<HTMLElement>(`[data-action="${action}"]`);

describe("the conversation menu's worktree item", () => {
  it("offers to show the worktree and presses showWorktreeInTabs with its slug", async () => {
    await open(conversation());
    const wt = item("worktree");
    expect(wt?.textContent).toMatch(/switch to branch \/ worktree/i);
    wt?.click();
    expect(shown).toHaveBeenCalledWith("dev", "c_1", "fix-x");
  });

  it("is absent for a conversation without a worktree folder", async () => {
    await open(conversation({ workingFolder: undefined }));
    expect(item("worktree")).toBeNull();
    expect(item("rename")).not.toBeNull();
  });

  it("offers Tools…, which opens the conversation's tools in a dialog", async () => {
    await open(conversation());
    const tools = item("tools");
    expect(tools?.textContent).toContain("Tools…");
    tools?.click();
    await flush();
    expect(document.querySelector('[data-dialog="conversation-tools"]')).not.toBeNull();
  });

  it("leaves Tools… out of an automation's run", async () => {
    await open(conversation({ automation: { plugin: "dashboard", key: "k" } }));
    expect(item("tools")).toBeNull();
    expect(item("rename")).not.toBeNull();
  });

  it("is absent for a conversation outside any workspace, which offers Move instead", async () => {
    await open(conversation({ workspace: null }));
    expect(item("worktree")).toBeNull();
    expect(item("move")).not.toBeNull();
  });
});
