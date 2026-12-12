// @vitest-environment jsdom
// The composer's Send (Composer.tsx): the box stays editable while a message goes, so only what was
// sent leaves the draft; what was typed meanwhile stays (wiki: Conversations and agents).

import type { Conversation } from "@bindings/Conversation";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

const fakes = vi.hoisted(() => ({
  send: vi.fn<(conversation: string, text: string, attachments: unknown[]) => Promise<void>>(),
}));

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  sendMessage: fakes.send,
}));

const { Composer } = await import("../src/ui/dock/Composer");
const { AskerContext } = await import("../src/ui/cards/askerContext");
const { draftOf, setDraft } = await import("../src/state/drafts");

const conversation = {
  id: "c1", workspace: "w", title: "T", tags: [], state: "your-turn", agent: "papote.assistant", provider: "demo", model: "demo",
  effort: null, approvalMode: "ask", modelChosen: false, effortChosen: false, costMicros: 0, messageCount: 1, createdAt: 0, updatedAt: 0,
} as unknown as Conversation;

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; setDraft("c1", ""); });

const flush = async () => { for (let i = 0; i < 3; i++) await new Promise((r) => setTimeout(r, 0)); };

describe("the composer's Send", () => {
  it("keeps what was typed while the message was being sent", async () => {
    let answer: () => void = () => undefined;
    fakes.send.mockImplementation(() => new Promise<void>((resolve) => { answer = resolve; }));
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(Composer, { conversation }), host);
    const box = host.querySelector<HTMLTextAreaElement>("#composer-input");
    if (!box) throw new Error("no message box");
    box.value = "First message";
    box.dispatchEvent(new InputEvent("input", { bubbles: true }));
    host.querySelector<HTMLButtonElement>('[data-action="send"]')?.click();
    await flush();
    expect(fakes.send).toHaveBeenCalledWith("c1", "First message", []);
    // Typed on while it goes.
    box.value = "First message and a second thought";
    box.dispatchEvent(new InputEvent("input", { bubbles: true }));
    answer();
    await flush();
    expect(draftOf("c1")).toBe("and a second thought");
    expect(box.value).toBe("and a second thought");
  });

  it("says an ended conversation by the error's reason, whatever its message", async () => {
    const { RpcFailure, codes } = await import("../src/api/rpc");
    fakes.send.mockRejectedValue(new RpcFailure({ code: codes.conflict, message: "engine: refused", data: { reason: "ended" } }));
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(Composer, { conversation }), host);
    const box = host.querySelector<HTMLTextAreaElement>("#composer-input");
    if (!box) throw new Error("no message box");
    box.value = "Too late";
    box.dispatchEvent(new InputEvent("input", { bubbles: true }));
    host.querySelector<HTMLButtonElement>('[data-action="send"]')?.click();
    await flush();
    expect(host.textContent).toContain("This conversation has ended. Reopen it to go on.");
    expect(host.textContent).not.toContain("engine: refused");
  });
});

describe("the composer's hint", () => {
  it("names the conversation's agent, not the Assistant", () => {
    const host = document.createElement("div");
    document.body.append(host);
    const working = { ...conversation, state: "working" } as Conversation;
    dispose = render(() => createComponent(AskerContext.Provider, {
      value: () => "Reviewer",
      get children() { return createComponent(Composer, { conversation: working }); },
    }), host);
    const hint = host.querySelector("output")?.textContent ?? "";
    expect(hint).toContain("Reviewer");
    expect(hint).not.toContain("Assistant");
  });
});
