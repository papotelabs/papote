// @vitest-environment jsdom
// Explain, wired: the button under a card (ui/cards/CardView.tsx), under a command line and a tool
// call (ui/dock/Blocks.tsx) asks for the text of that card or call, and the client sends it as card.explain.

import type { Card } from "@bindings/Card";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { ToolResult } from "../src/state/command";

const explainCardMock = vi.hoisted(() => vi.fn<(conversation: string, card: string) => Promise<string>>());
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), explainCard: explainCardMock }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined, framedWorkspace: () => "dev" }));

import { CardView } from "../src/ui/cards/CardView";
import { BlockView } from "../src/ui/dock/Blocks";
import type { TurnView } from "../src/ui/dock/TurnLines";

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; explainCardMock.mockReset(); });

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw as () => Element, host);
  return host;
}
const flush = async () => { for (let i = 0; i < 3; i++) await new Promise((r) => setTimeout(r, 0)); };
const explainButton = (host: HTMLElement) => host.querySelector<HTMLButtonElement>('[data-action="explain"]');
const block = (host: HTMLElement) => host.querySelector("[data-explain-block]");

const turn = { agent: () => "Claude", isHead: () => false, live: () => ({ kind: "idle" }), done: () => undefined } as unknown as TurnView;
const result = (over: Partial<ToolResult>): ToolResult => ({ type: "toolResult", toolCallId: "call_w", content: "all good", isError: false, ...over });

function call(id: string, name: string, res: ToolResult | undefined): HTMLElement {
  const b = { type: "toolCall", id, name, input: { path: "a" } } as never;
  return mount(() => createComponent(BlockView, { block: b, last: false, conversation: "c_w", resultOf: () => res, turn }));
}

describe("Explain under a command line", () => {
  it("asks for the command's text and shows the answer in place", async () => {
    explainCardMock.mockResolvedValue("It ran the tests.");
    const host = call("call_cmd", "papote.run_trimmed", result({ command: { argv: ["cargo", "test"], exitCode: 0, output: "o_1" } }));
    expect(block(host)).toBeNull();
    explainButton(host)?.click();
    await flush();
    expect(explainCardMock).toHaveBeenCalledTimes(1);
    expect(explainCardMock.mock.calls[0]?.[0]).toBe("c_w");
    expect(explainCardMock.mock.calls[0]?.[1]).toContain("papote.run_trimmed");
    expect(block(host)?.getAttribute("data-explain-state")).toBe("done");
    expect(block(host)?.textContent).toContain("It ran the tests.");
  });

  it("says a failure and offers Investigate under it", async () => {
    explainCardMock.mockRejectedValue(new Error("model down"));
    const host = call("call_cmd_fail", "papote.run_trimmed", result({ command: { argv: ["cargo", "test"], exitCode: 0, output: "o_1" } }));
    explainButton(host)?.click();
    await flush();
    expect(block(host)?.getAttribute("data-explain-state")).toBe("failed");
    expect(host.querySelector('[role="alert"]')?.textContent).toContain("model down");
    expect(host.querySelector('[data-action="investigate"]')).not.toBeNull();
  });
});

describe("Explain under a tool call", () => {
  it("asks for the call's text, with its tool, arguments and result", async () => {
    explainCardMock.mockResolvedValue("It read the status.");
    const host = call("call_tool", "git.status", result({ content: "clean" }));
    explainButton(host)?.click();
    await flush();
    const text = explainCardMock.mock.calls[0]?.[1] ?? "";
    expect(text).toContain("`git.status`");
    expect(text).toContain('"path": "a"');
    expect(text).toContain("clean");
    expect(block(host)?.textContent).toContain("It read the status.");
  });

  it("asks for a call with no result yet", async () => {
    explainCardMock.mockResolvedValue("Not answered.");
    const host = call("call_pending", "git.log", undefined);
    explainButton(host)?.click();
    await flush();
    expect(explainCardMock.mock.calls[0]?.[1]).toContain("no result yet");
  });
});

describe("Explain under a card", () => {
  const card = {
    id: "k_w", conversationId: "c_card", owner: "papote", toolCallId: null, turnId: "r_1", createdAt: 0, settledAt: null,
    fallback: "", status: "pending", outcome: null, kind: "turn-failed",
    data: { reason: "rate-limit", provider: "anthropic", model: "opus", message: "Too many requests" },
  } as unknown as Card;

  it("asks for the card's text in its conversation and shows the answer", async () => {
    explainCardMock.mockResolvedValue("The provider is busy.");
    const host = mount(() => createComponent(CardView, { card, settings: null, workspace: "dev" }));
    explainButton(host)?.click();
    await flush();
    expect(explainCardMock).toHaveBeenCalledWith("c_card", expect.stringContaining("`turn-failed`"));
    expect(block(host)?.textContent).toContain("The provider is busy.");
  });
});

describe("explainCard", () => {
  it("sends card.explain with the conversation and the card, and answers its text", async () => {
    const { connection, explainCard } = await vi.importActual<typeof import("../src/state/client")>("../src/state/client");
    const request = vi.spyOn(connection, "request").mockResolvedValue({ text: "In plain words." });
    try {
      await expect(explainCard("c_1", "# Card")).resolves.toBe("In plain words.");
      expect(request).toHaveBeenCalledWith("card.explain", { conversation: "c_1", card: "# Card" });
    } finally {
      request.mockRestore();
    }
  });
});
