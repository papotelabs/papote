// @vitest-environment jsdom
// The queued messages drawn (ui/dock/QueuedMessages.tsx) with files: a queued message shows its file
// chips and text, Cancel takes it back into the composer's draft with its files as ready chips, a
// failed Cancel says why, and messages left on the person's turn offer Send.

import type { Conversation } from "@bindings/Conversation";
import type { Message } from "@bindings/Message";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";

const fakes = vi.hoisted(() => ({
  unqueue: vi.fn<(conversation: string, message: string) => Promise<void>>(),
  sendQueued: vi.fn<(conversation: string) => Promise<void>>(),
}));

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  unqueueMessage: fakes.unqueue,
  sendQueuedMessages: fakes.sendQueued,
}));

const { QueuedMessages } = await import("../src/ui/dock/QueuedMessages");
const { draftFiles } = await import("../src/state/attach");
const { draftOf, setDraft } = await import("../src/state/drafts");

const queued = (id: string, text: string): Message => ({
  id, conversationId: "c_q", status: "queued", role: "user",
  blocks: [
    { type: "file", attachment: `a_${id}`, name: "report.pdf", path: "docs/report.pdf", size: 2048 },
    { type: "text", text },
  ],
}) as unknown as Message;

const conversation = (state: string) => ({ id: "c_q", workspace: "w", state }) as unknown as Conversation;

let dispose: (() => void) | undefined;
beforeEach(() => { fakes.unqueue.mockReset(); fakes.sendQueued.mockReset(); });
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setDraft("c_q", "");
  draftFiles.drop("c_q");
});

const flush = async () => { for (let i = 0; i < 4; i++) await new Promise((r) => setTimeout(r, 0)); };

function mount(state: string, messages: Message[]): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(QueuedMessages, { conversation: conversation(state), queued: messages, agent: "Reviewer" }), host);
  return host;
}

describe("a queued message with files", () => {
  it("shows its file chips and its text, waiting while a turn runs", () => {
    const host = mount("working", [queued("m_1", "Please read it")]);
    expect(host.querySelector("[data-queued-messages]")?.getAttribute("data-queued-messages")).toBe("queued");
    expect(host.querySelector("[data-message-files]")?.textContent).toContain("report.pdf");
    expect(host.querySelector("[data-message-text]")?.textContent).toBe("Please read it");
    expect(host.querySelector('[data-action="send-queued"]')).toBeNull();
  });

  it("draws nothing when none is queued", () => {
    const host = mount("working", []);
    expect(host.querySelector("[data-queued-messages]")).toBeNull();
  });

  it("goes back into the composer on Cancel: its text in the draft, its files as ready chips", async () => {
    fakes.unqueue.mockResolvedValue(undefined);
    const host = mount("working", [queued("m_1", "Please read it")]);
    host.querySelector<HTMLElement>('[data-action="unqueue"]')?.click();
    await flush();
    expect(fakes.unqueue).toHaveBeenCalledWith("c_q", "m_1");
    expect(draftOf("c_q")).toBe("Please read it");
    expect(draftFiles.ready("c_q").map((f) => [f.name, f.path, f.attachment])).toEqual([["report.pdf", "docs/report.pdf", "a_m_1"]]);
  });

  it("says the agent already has it when Cancel comes too late, leaving the draft alone", async () => {
    fakes.unqueue.mockRejectedValue(new RpcFailure({ code: codes.conflict, message: "conflict" }));
    const host = mount("working", [queued("m_1", "Please read it")]);
    host.querySelector<HTMLElement>('[data-action="unqueue"]')?.click();
    await flush();
    expect(host.querySelector("[data-queued-error]")?.textContent).toContain("Reviewer");
    expect(draftFiles.filesOf("c_q")).toEqual([]);
  });

  it("says another Cancel failure in its own words", async () => {
    fakes.unqueue.mockRejectedValue(new Error("socket lost"));
    const host = mount("working", [queued("m_1", "x")]);
    host.querySelector<HTMLElement>('[data-action="unqueue"]')?.click();
    await flush();
    expect(host.querySelector("[data-queued-error]")?.textContent).toContain("socket lost");
  });
});

describe("queued messages left on the person's turn", () => {
  it("are marked as left and offer Send, which starts a turn from them", async () => {
    fakes.sendQueued.mockResolvedValue(undefined);
    const host = mount("your-turn", [queued("m_1", "x")]);
    expect(host.querySelector("[data-queued-messages]")?.getAttribute("data-queued-messages")).toBe("left");
    host.querySelector<HTMLElement>('[data-action="send-queued"]')?.click();
    await flush();
    expect(fakes.sendQueued).toHaveBeenCalledWith("c_q");
  });

  it("say why when Send fails", async () => {
    fakes.sendQueued.mockRejectedValue(new Error("no provider"));
    const host = mount("your-turn", [queued("m_1", "x")]);
    host.querySelector<HTMLElement>('[data-action="send-queued"]')?.click();
    await flush();
    expect(host.querySelector("[data-queued-error]")?.textContent).toContain("no provider");
  });
});
