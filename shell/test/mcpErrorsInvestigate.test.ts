// @vitest-environment jsdom
// Investigate beside the MCP servers page's errors: the list that failed to load (McpTopicStates.tsx)
// and a connection test that failed (TestOutcome.tsx).

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { TestState } from "../src/state/mcpAddFlow";

const startConversation = vi.hoisted(() => vi.fn<(workspace: string | null, text: string) => Promise<string>>(() => Promise.resolve("c_new")));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), startConversation }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined, framedWorkspace: () => "dev" }));

import { TopicStates, type LinksTopic } from "../src/ui/settings/mcp/McpTopicStates";
import { TestOutcome } from "../src/ui/settings/mcp/TestOutcome";

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; startConversation.mockClear(); });

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw as () => Element, host);
  return host;
}
const investigate = (host: HTMLElement) => host.querySelector<HTMLButtonElement>('[data-action="investigate"]');
const flush = () => new Promise((r) => setTimeout(r, 0));

describe("the MCP links list", () => {
  const topic = (state: object): LinksTopic => ({ state: (() => state) as LinksTopic["state"], retry: () => undefined });

  it("offers Investigate with the error when it failed to load", async () => {
    const host = mount(() => createComponent(TopicStates, { topic: topic({ status: "error", error: "socket closed", data: undefined }) }));
    investigate(host)?.click();
    await flush();
    const text = startConversation.mock.calls[0]?.[1] ?? "";
    expect(text).toContain("socket closed");
    expect(text).toContain("- Page or section: MCP servers");
  });

  it("offers none while it loads", () => {
    const host = mount(() => createComponent(TopicStates, { topic: topic({ status: "loading", data: undefined }) }));
    expect(investigate(host)).toBeNull();
  });
});

describe("a connection test", () => {
  const draw = (test: TestState) => mount(() => createComponent(TestOutcome, { test, link: "files", ticked: () => false, onTick: () => undefined, disabled: false }));

  it("offers Investigate with the reason when it failed", async () => {
    const host = draw({ kind: "failed", reason: "connection refused" });
    investigate(host)?.click();
    await flush();
    const text = startConversation.mock.calls[0]?.[1] ?? "";
    expect(text).toContain("connection refused");
    expect(text).toContain("- Page or section: MCP servers: connection test");
  });

  it("offers none before a test ran", () => {
    expect(investigate(draw({ kind: "idle" }))).toBeNull();
  });
});
