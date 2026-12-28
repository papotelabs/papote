// @vitest-environment jsdom
// Investigate beside the errors of a form dialog (ui/lib/feedback/Feedback.tsx), a plugin that failed
// (ui/plugins/PluginTabPage.tsx) and the "can't start" line of a plugin (ui/plugins/UnusableNote.tsx),
// and Explain's text when asked on a tool call or a card.

import type { Card } from "@bindings/Card";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const startConversation = vi.hoisted(() => vi.fn<(workspace: string | null, text: string) => Promise<string>>(() => Promise.resolve("c_new")));
const explainCard = vi.hoisted(() => vi.fn<(conversation: string, card: string) => Promise<string>>(() => Promise.resolve("In words.")));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), startConversation, explainCard }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined, framedWorkspace: () => "dev" }));

import type { ToolResult } from "../src/state/command";
import { CardView } from "../src/ui/cards/CardView";
import { BlockView } from "../src/ui/dock/Blocks";
import type { TurnView } from "../src/ui/dock/TurnLines";
import { FormDialog } from "../src/ui/lib/feedback/Feedback";
import { PluginFailed } from "../src/ui/plugins/PluginTabPage";
import { CantStartLine } from "../src/ui/plugins/UnusableNote";

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  // jsdom's <dialog> may lack the modal calls: a plain open is enough here.
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; startConversation.mockClear(); explainCard.mockClear(); });

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw as () => Element, host);
  return host;
}
const flush = () => new Promise((r) => setTimeout(r, 0));
const press = async (root: ParentNode, action: string): Promise<void> => {
  root.querySelector<HTMLButtonElement>(`[data-action="${action}"]`)?.click();
  await flush();
};
const sent = () => startConversation.mock.calls[0]?.[1] ?? "";

describe("a form dialog's error", () => {
  it("offers Investigate with the dialog's title, the error and its cause", async () => {
    mount(() => createComponent(FormDialog, { open: true, title: "Rename", error: "The rename failed", cause: "EPERM", onSubmit: () => undefined, onClose: () => undefined }));
    await press(document.body, "investigate");
    expect(sent()).toContain("The rename failed");
    expect(sent()).toContain("- Page or section: Form dialog: Rename");
    expect(sent()).toContain("- Cause: EPERM");
  });

  it("offers none on a plain validation message, which carries no cause", () => {
    mount(() => createComponent(FormDialog, { open: true, title: "Rename", error: "Name taken", onSubmit: () => undefined, onClose: () => undefined }));
    expect(document.querySelector('[role="alert"]')?.textContent).toContain("Name taken");
    expect(document.querySelector('[data-action="investigate"]')).toBeNull();
  });

  it("offers none without an error", () => {
    mount(() => createComponent(FormDialog, { open: true, title: "Rename", onSubmit: () => undefined, onClose: () => undefined }));
    expect(document.body.querySelector('[data-action="investigate"]')).toBeNull();
  });
});

describe("a plugin that failed", () => {
  it("offers Investigate with its name, error, id and workspace", async () => {
    const host = mount(() => createComponent(PluginFailed, { workspace: "dev", id: "git", name: "Git", error: "spawn failed" }));
    await press(host, "investigate");
    expect(sent()).toContain("Git failed.\nspawn failed");
    expect(sent()).toContain("`git`");
    expect(sent()).toContain("- Workspace: dev");
  });

  it("tells the name alone when it gave no error", async () => {
    const host = mount(() => createComponent(PluginFailed, { workspace: "dev", id: "git", name: "Git", error: null }));
    await press(host, "investigate");
    expect(sent()).toContain("Git failed.");
    expect(sent()).not.toContain("spawn failed");
  });
});

describe("a plugin that can't start", () => {
  it("offers Investigate with each root's reason and the plugin", async () => {
    const host = mount(() => createComponent(CantStartLine, {
      plugin: "rust",
      name: "Rust",
      unusable: [{ root: "~/.cargo", reason: "noHome" }, { root: "src", reason: "noFolder" }],
      extra: [{ root: "C:/data", reason: "appData" }],
    }));
    await press(host, "investigate");
    expect(sent()).toContain("C:/data");
    expect(sent()).toContain("`rust`");
    expect(sent()).toContain("- ~/.cargo: noHome");
    expect(sent()).toContain("- C:/data: appData");
  });
});

describe("Explain's text, built when asked", () => {
  const turn = { agent: () => "Claude", isHead: () => false, live: () => ({ kind: "idle" }), done: () => undefined } as unknown as TurnView;

  it("tells a tool call's name, arguments and result", async () => {
    const block = { type: "toolCall", id: "call_9", name: "git.log", input: { limit: 3 } } as never;
    const result: ToolResult = { type: "toolResult", toolCallId: "call_9", content: "3 commits", isError: false };
    const host = mount(() => createComponent(BlockView, { block, last: false, conversation: "c_1", resultOf: () => result, turn }));
    await press(host, "explain");
    expect(explainCard).toHaveBeenCalledWith("c_1", expect.stringContaining("git.log"));
    expect(explainCard.mock.calls[0]?.[1]).toContain("3 commits");
  });

  it("tells a command's name and result", async () => {
    const block = { type: "toolCall", id: "call_10", name: "papote.run_trimmed", input: { argv: ["ls"] } } as never;
    const result: ToolResult = { type: "toolResult", toolCallId: "call_10", content: "a.txt", isError: false, command: { argv: ["ls"], exitCode: 0, output: "o_1" } };
    const host = mount(() => createComponent(BlockView, { block, last: false, conversation: "c_1", resultOf: () => result, turn }));
    await press(host, "explain");
    expect(explainCard.mock.calls[0]?.[1]).toContain("papote.run_trimmed");
  });

  it("tells a card's kind and words, asking once for the card", async () => {
    const card = { id: "k_7", conversationId: "c_1", owner: "papote", toolCallId: null, turnId: "r", createdAt: 0, settledAt: null, fallback: "", status: "pending", outcome: null, kind: "turn-failed", data: { reason: "other", provider: "p", model: "m", message: "odd failure" } } as unknown as Card;
    const host = mount(() => createComponent(CardView, { card, settings: null, workspace: "dev" }));
    await press(host, "explain");
    expect(explainCard).toHaveBeenCalledTimes(1);
    expect(explainCard).toHaveBeenCalledWith("c_1", expect.stringContaining("turn-failed"));
    expect(host.querySelector("[data-explain-block]")?.textContent).toContain("In words.");
  });
});
