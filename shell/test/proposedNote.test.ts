// @vitest-environment jsdom
// A conversation a plugin proposed (`conversation.propose`, ProposedNote.tsx): while its task is
// unsent, the composer says who proposed it and holds the task in the box to review; nothing is
// sent until the person presses Send.

import type { Conversation } from "@bindings/Conversation";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { proposedTask } from "../src/ui/dock/suggestion";

const fakes = vi.hoisted(() => ({
  send: vi.fn<(conversation: string, text: string, attachments: unknown[]) => Promise<void>>(() => Promise.resolve()),
}));

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  sendMessage: fakes.send,
}));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: { plugins: { runner: { name: "Runner" } } } }),
}));

const { Composer } = await import("../src/ui/dock/Composer");
const { draftOf, setDraft } = await import("../src/state/drafts");

const proposed = {
  id: "c_p", workspace: "dev", title: "Fix the build", tags: [], state: "your-turn", agent: "rust.writer", provider: "demo", model: "demo",
  effort: null, approvalMode: "ask", modelChosen: false, effortChosen: false, costMicros: 0, messageCount: 0, createdAt: 0, updatedAt: 0,
  nextMessage: "Fix the failing build of crate x", proposedBy: "runner",
} as unknown as Conversation;

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; setDraft("c_p", ""); });

const flush = async () => { for (let i = 0; i < 3; i++) await new Promise((r) => setTimeout(r, 0)); };

describe("proposedTask", () => {
  it("is the plugin and its task while the task is unsent and nothing was sent yet", () => {
    expect(proposedTask({ proposedBy: "runner", nextMessage: "Go", messageCount: 0 })).toEqual({ plugin: "runner", task: "Go" });
  });

  it("is nothing for another conversation, a blank task, or once a message went", () => {
    expect(proposedTask({ nextMessage: "Go", messageCount: 0 })).toBeNull();
    expect(proposedTask({ proposedBy: "runner", messageCount: 0 })).toBeNull();
    expect(proposedTask({ proposedBy: "runner", nextMessage: "  ", messageCount: 0 })).toBeNull();
    // A later suggestion of the provider is no proposal.
    expect(proposedTask({ proposedBy: "runner", nextMessage: "Run the tests", messageCount: 4 })).toBeNull();
  });
});

describe("the composer of a proposed conversation", () => {
  it("names the plugin, puts the task in the box once, and sends nothing by itself", async () => {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(Composer, { conversation: proposed }), host);
    await flush();
    const note = host.querySelector("[data-proposed-by]");
    expect(note?.textContent).toBe("Proposed by Runner — review the task, then Send");
    expect(note?.getAttribute("role")).toBe("note");
    expect(draftOf("c_p")).toBe("Fix the failing build of crate x");
    expect(fakes.send).not.toHaveBeenCalled();
    // Emptied by the person, the box stays empty: the task is not put back.
    setDraft("c_p", "");
    await flush();
    expect(draftOf("c_p")).toBe("");
    host.querySelector<HTMLButtonElement>('[data-action="send"]')?.click();
    await flush();
    expect(fakes.send).not.toHaveBeenCalled();
  });

  it("says nothing for a conversation nobody proposed", async () => {
    const host = document.createElement("div");
    document.body.append(host);
    const plain = { ...proposed, id: "c_q", proposedBy: undefined } as Conversation;
    dispose = render(() => createComponent(Composer, { conversation: plain }), host);
    await flush();
    expect(host.querySelector("[data-proposed-by]")).toBeNull();
    expect(draftOf("c_q")).toBe("");
  });
});
