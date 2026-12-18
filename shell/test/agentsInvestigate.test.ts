// @vitest-environment jsdom
// Settings › Agents: the general default, the agents' defaults and the agent list each offer
// Investigate when they cannot be read.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const startConversation = vi.hoisted(() => vi.fn<(workspace: string | null, text: string) => Promise<string>>(() => Promise.resolve("c_new")));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), startConversation }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined, framedWorkspace: () => "dev" }));
vi.mock("../src/state/choices", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  listAgentDefaults: () => Promise.reject(new Error("defaults are unreadable")),
  getGeneralAgentDefault: () => Promise.reject(new Error("general is unreadable")),
}));
vi.mock("../src/state/agentList", () => ({ useAgents: () => () => ({ status: "error", data: undefined, error: "the list is gone" }) }));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: "loading", data: undefined, error: null }),
}));

import { Agents } from "../src/ui/settings/Agents";

const snapshot = { workspace: { slug: "dev", name: "Dev" }, agentDefaults: [], generalAgentDefault: null } as unknown as WorkspaceSnapshot;
let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; startConversation.mockClear(); });

const flush = () => new Promise((r) => setTimeout(r, 0));

describe("Settings › Agents, when nothing can be read", () => {
  it("investigates each failure with its own section and message", async () => {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(Agents, { snapshot }), host);
    await flush();
    await flush();
    const sections = ["general-default", "agent-defaults", "agents"];
    const asked: string[] = [];
    for (const view of sections) {
      startConversation.mockClear();
      host.querySelector<HTMLButtonElement>(`[data-view-error="${view}"] [data-action="investigate"]`)?.click();
      await flush();
      asked.push(startConversation.mock.calls[0]?.[1] ?? "");
    }
    expect(asked[0]).toContain("general is unreadable");
    expect(asked[0]).toContain("- Page or section: Agents: general default");
    expect(asked[1]).toContain("defaults are unreadable");
    expect(asked[1]).toContain("- Page or section: Agents: defaults");
    expect(asked[2]).toContain("the list is gone");
    expect(asked[2]).toContain("- Page or section: Agents\n");
  });
});
