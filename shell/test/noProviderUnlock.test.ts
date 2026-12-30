// @vitest-environment jsdom
// "No AI provider found" with the secret store locked: the Anthropic row alone offers Unlock…,
// which opens the app's one unlock prompt; Not now gives the focus back to the button and leaves
// the dialog under it open; once the store is unlocked, Detect runs again by itself.

import type { ProviderStatus } from "@bindings/ProviderStatus";
import type { ProvidersView } from "@bindings/ProvidersView";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const request = vi.hoisted(() => vi.fn());
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.assign(real.connection, { request });
  return real;
});

/** The secrets topic: `set` moves it. */
const secretsTopic = vi.hoisted(() => ({ target: null as ((value: unknown) => void) | null, set(value: unknown): void { this.target?.(value); } }));
vi.mock("../src/state/secrets", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/secrets")>();
  const { createSignal } = await import("solid-js");
  const [state, setState] = createSignal<unknown>({ status: "loading", error: null, errorCode: null, data: undefined });
  secretsTopic.target = setState;
  return { ...real, useSecrets: () => state };
});

const { NoProviderDialog } = await import("../src/ui/frame/NoProviderDialog");
const { UnlockPrompt } = await import("../src/ui/secrets/UnlockPrompt");

const row = (over: Partial<ProviderStatus> & Pick<ProviderStatus, "id" | "label">): ProviderStatus => ({
  kind: "api", state: "not-configured", detail: "", models: [], detectedModels: [], isDefault: false, defaultReason: null, problem: null, ...over,
});
const view = (anthropic: Partial<ProviderStatus>): ProvidersView => ({
  providers: [
    row({ id: "claude-code", label: "Claude Code", kind: "outside-agent", problem: "not-found" }),
    row({ id: "anthropic", label: "Anthropic API", ...anthropic }),
    row({ id: "demo", label: "Demo", kind: "demo", state: "available", isDefault: true }),
  ],
  detectedAt: null, forcedBy: null, savedDefault: null,
});
const topic = (locked: boolean) => ({ status: "ready", error: null, errorCode: null, data: { status: { locked, created: true }, set: {} } });

let dispose: (() => void) | undefined;
beforeAll(() => {
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  request.mockReset();
});

function mount(): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => [createComponent(NoProviderDialog, {}), createComponent(UnlockPrompt, {})], host);
  return host;
}

const np = () => document.querySelector<HTMLDialogElement>('[data-dialog="no-provider"]');
const unlockDialog = () => document.querySelector<HTMLDialogElement>('[data-dialog="unlock-secrets"]');
const unlockButton = () => document.querySelector<HTMLButtonElement>('[data-np="unlock"]');

describe("Unlock… in No AI provider found", () => {
  it("is on the locked row alone, opens the unlock prompt, and gives the focus back on Not now", async () => {
    secretsTopic.set(topic(true));
    request.mockImplementation((method: string) => Promise.resolve(method === "providers.list" ? view({ problem: "locked" }) : view({ problem: "locked" })));
    mount();
    await vi.waitFor(() => { expect(np()?.open).toBe(true); });
    await vi.waitFor(() => { expect(unlockButton()).not.toBeNull(); });
    expect(document.querySelectorAll('[data-np="unlock"]')).toHaveLength(1);
    expect(unlockButton()?.closest("[data-provider]")?.getAttribute("data-provider")).toBe("anthropic");
    expect(unlockButton()?.getAttribute("aria-label")).toBe("Unlock the secret store, where the API key for Anthropic API may be saved");

    unlockButton()?.focus();
    unlockButton()?.click();
    await vi.waitFor(() => { expect(unlockDialog()?.open).toBe(true); });
    expect(document.querySelector("[data-unlock-who]")?.textContent).toContain("secret:anthropic/apiKey");

    // Escape on the prompt (its `cancel`) closes the prompt alone.
    unlockDialog()?.dispatchEvent(new Event("cancel", { cancelable: true }));
    await vi.waitFor(() => { expect(unlockDialog()?.open).toBe(false); });
    expect(np()?.open).toBe(true);
    expect(document.activeElement).toBe(unlockButton());
  });

  it("runs Detect again once the store is unlocked, and the row loses its button", async () => {
    secretsTopic.set(topic(true));
    request.mockImplementation((method: string) => Promise.resolve(method === "providers.detect" ? view({ problem: "no-key" }) : view({ problem: "locked" })));
    mount();
    await vi.waitFor(() => { expect(unlockButton()).not.toBeNull(); });
    expect(request).not.toHaveBeenCalledWith("providers.detect", {});
    unlockButton()?.focus();
    secretsTopic.set(topic(false));
    await vi.waitFor(() => { expect(request).toHaveBeenCalledWith("providers.detect", {}); });
    await vi.waitFor(() => { expect(unlockButton()).toBeNull(); });
    // The focus that was on Unlock… goes to Detect again, never to the page.
    await vi.waitFor(() => { expect(document.activeElement?.getAttribute("data-np")).toBe("detect"); });
  });

  it("is not offered on a row with another problem", async () => {
    secretsTopic.set(topic(false));
    request.mockImplementation(() => Promise.resolve(view({ problem: "no-key" })));
    mount();
    await vi.waitFor(() => { expect(np()?.open).toBe(true); });
    await vi.waitFor(() => { expect(document.querySelector('[data-provider="anthropic"]')).not.toBeNull(); });
    expect(unlockButton()).toBeNull();
  });
});
