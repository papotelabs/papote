// @vitest-environment jsdom
// Settings pages whose reading failed each offer Investigate: Providers, Model tiers, New workspaces,
// Automations, Keyboard shortcuts and the Marketplace list.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const startConversation = vi.hoisted(() => vi.fn<(workspace: string | null, text: string) => Promise<string>>(() => Promise.resolve("c_new")));
vi.mock("../src/state/client", async (importOriginal) => {
  const original = await importOriginal<typeof import("../src/state/client")>();
  vi.spyOn(original.connection, "request").mockImplementation(() => Promise.reject(new Error("the sidecar is gone")));
  vi.spyOn(original.connection, "onReady").mockImplementation(() => () => undefined);
  return { ...original, startConversation };
});
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined, framedWorkspace: () => "dev" }));
vi.mock("../src/state/generalSettings", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  generalLoad: () => ({ status: "error", message: "general is unreadable" }),
  generalView: () => null,
  startGeneral: () => undefined,
}));
vi.mock("../src/state/keymap", async (importOriginal) => ({ ...(await importOriginal<object>()), loadKeys: () => undefined }));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: "error", data: undefined, error: "the catalogue is gone" }),
}));

import { setKeys } from "../src/state/keymap";
import { AutomationLimits } from "../src/ui/settings/AutomationLimits";
import { KeyboardShortcuts } from "../src/ui/settings/KeyboardShortcuts";
import { Marketplace } from "../src/ui/settings/Marketplace";
import { NewWorkspaces } from "../src/ui/settings/NewWorkspaces";
import { Providers } from "../src/ui/settings/Providers";
import { Tiers } from "../src/ui/settings/Tiers";

const snapshot = { workspace: { slug: "dev", name: "Dev" } } as unknown as WorkspaceSnapshot;
let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; startConversation.mockClear(); });

const flush = () => new Promise((r) => setTimeout(r, 0));

/** Draws the page, presses the Investigate button under `where` and answers the message it sent. */
async function investigated(draw: () => unknown, where: string): Promise<string> {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw as () => Element, host);
  await flush();
  await flush();
  const button = host.querySelector<HTMLButtonElement>(`${where} [data-action="investigate"]`);
  expect(button).not.toBeNull();
  button?.click();
  await flush();
  expect(startConversation).toHaveBeenCalledTimes(1);
  return startConversation.mock.calls[0]?.[1] ?? "";
}

describe("Settings pages that could not read", () => {
  it("Providers investigates the list that failed", async () => {
    const text = await investigated(() => createComponent(Providers, { snapshot }), '[data-view-error="providers"]');
    expect(text).toContain("- Page or section: Providers");
  });

  it("Model tiers investigates the tiers that failed", async () => {
    const text = await investigated(() => createComponent(Tiers, { stamp: null }), '[data-view-error="tiers"]');
    expect(text).toContain("- Page or section: Providers: tiers");
    expect(text).toContain("the sidecar is gone");
  });

  it("New workspaces investigates the general settings that failed", async () => {
    const text = await investigated(() => createComponent(NewWorkspaces, {}), '[data-settings-card="new-workspaces"]');
    expect(text).toContain("- Page or section: New workspaces");
    expect(text).toContain("general is unreadable");
  });

  it("Automations investigates the general settings that failed", async () => {
    const text = await investigated(() => createComponent(AutomationLimits, {}), '[data-settings-card="automations"]');
    expect(text).toContain("- Page or section: Automation limits");
    expect(text).toContain("general is unreadable");
  });

  it("Keyboard shortcuts investigates the key bindings that failed", async () => {
    setKeys({ status: "error", error: "keys are unreadable" });
    const text = await investigated(() => createComponent(KeyboardShortcuts, { snapshot }), '[data-view-error="keys"]');
    expect(text).toContain("- Page or section: Keyboard shortcuts");
    expect(text).toContain("keys are unreadable");
  });

  it("the Marketplace investigates the plugin list that failed", async () => {
    const text = await investigated(() => createComponent(Marketplace, { snapshot }), '[data-view-error="marketplace"]');
    expect(text).toContain("- Page or section: Marketplace");
    expect(text).toContain("the catalogue is gone");
  });
});
