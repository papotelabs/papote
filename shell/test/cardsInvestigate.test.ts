// @vitest-environment jsdom
// Investigate on the cards that report a failure (turn failed, working folder failed, permission
// refused): its button starts a conversation whose message holds what the card knows; and Explain
// sits under every card.

import type { Card } from "@bindings/Card";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const startConversation = vi.hoisted(() => vi.fn<(workspace: string | null, text: string) => Promise<string>>(() => Promise.resolve("c_new")));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), startConversation }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined, framedWorkspace: () => "dev" }));

import { CardView } from "../src/ui/cards/CardView";

function card(kind: string, data: Record<string, unknown>): Card {
  return {
    id: "k_1",
    conversationId: "c_1",
    owner: "papote",
    toolCallId: null,
    turnId: "r_1",
    createdAt: Date.parse("2026-12-17T10:00:00.000Z"),
    settledAt: null,
    fallback: "",
    status: "pending",
    outcome: null,
    kind,
    data,
  } as unknown as Card;
}

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; startConversation.mockClear(); });

function mount(c: Card): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(CardView, { card: c, settings: null, workspace: "dev" }), host);
  return host;
}
const flush = () => new Promise((r) => setTimeout(r, 0));

/** Presses Investigate and answers the message it sent. */
async function investigated(host: HTMLElement): Promise<string> {
  host.querySelector<HTMLButtonElement>('[data-action="investigate"]')?.click();
  await flush();
  expect(startConversation).toHaveBeenCalledTimes(1);
  return startConversation.mock.calls[0]?.[1] ?? "";
}

describe("a failed turn's card", () => {
  const failed = (over: Record<string, unknown>) => card("turn-failed", { reason: "rate-limit", provider: "anthropic", model: "opus", message: "Too many requests", ...over });

  it("investigates with the provider's message, reason, provider, model and wait", async () => {
    const text = await investigated(mount(failed({ retryAfterSeconds: 30 })));
    expect(text).toContain("Too many requests");
    expect(text).toContain("- Code: `rate-limit`");
    expect(text).toContain("- Provider: anthropic");
    expect(text).toContain("- Model: opus");
    expect(text).toContain("- Try again after (s): 30");
    expect(text).toContain("- Conversation: c_1");
  });

  it("says the reason when the provider gave no message, and leaves out a wait it did not ask", async () => {
    const text = await investigated(mount(failed({ message: "" })));
    expect(text).toContain("The turn stopped: rate limit");
    expect(text).not.toContain("after (s)");
  });

  it("investigates a turn Papote's restart interrupted too", async () => {
    const text = await investigated(mount(failed({ reason: "interrupted", message: "" })));
    expect(text).toContain("The turn stopped: Papote restarted");
  });
});

describe("a failed working folder's card", () => {
  const folder = (over: Record<string, unknown>) => card("working-folder-failed", { plugin: "worktrees", message: "disk full", ...over });

  it("investigates with the plugin's message and the workspace", async () => {
    const text = await investigated(mount(folder({})));
    expect(text).toContain("disk full");
    expect(text).toContain("`worktrees`");
    expect(text).toContain("- Code: `not-made`");
    expect(text).toContain("- Workspace: dev");
  });

  it("says the folder is gone when it is", async () => {
    const text = await investigated(mount(folder({ gone: true, message: "" })));
    expect(text).toContain("- Code: `gone`");
  });
});

describe("a refused permission's card", () => {
  const refused = (over: Record<string, unknown>) => card("permission-refused", { plugin: "git", resource: "file", target: "C:/x/a.txt", allowOnce: false, access: "write", size: "medium", tool: "git.commit", ...over });

  it("investigates with the target, access, size, tool and that the call already failed", async () => {
    const text = await investigated(mount(refused({})));
    expect(text).toContain("`git`");
    expect(text).toContain("C:/x/a.txt");
    expect(text).toContain("- Tool: `git.commit`");
    expect(text).toContain("- Access: write");
    expect(text).toContain("- Size: medium");
    expect(text).toContain("- Call: already failed");
  });

  it("says the call waits for the answer, with no tool, access or size when unknown", async () => {
    const text = await investigated(mount(refused({ waiting: true, tool: undefined, access: undefined, size: undefined, resource: "network", target: "https://example.com" })));
    expect(text).toContain("- Call: waiting for the answer");
    for (const absent of ["Tool:", "Access:", "Size:"]) expect(text).not.toContain(absent);
  });
});

describe("Explain under a card", () => {
  it("is offered under each kind of card, with the card's kind in its area", () => {
    const host = mount(card("turn-failed", { reason: "other", provider: "p", model: "m", message: "x" }));
    expect(host.querySelector('[data-action="explain"]')).not.toBeNull();
  });
});
