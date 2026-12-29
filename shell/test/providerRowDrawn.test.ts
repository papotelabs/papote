// @vitest-environment jsdom
// A row of Settings › Providers, drawn: the problem in a sentence of ours (the server's detail its
// tooltip), badges in sentence case, and one action that fixes it: a link to where the API key is
// set (the plugin's settings when it is added to the workspace, else its Marketplace page), Unlock
// for a key the locked secret store hides, or Detect again.

import type { ProviderStatus } from "@bindings/ProviderStatus";
import type { ProvidersView } from "@bindings/ProvidersView";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined, framedWorkspace: () => "dev" }));

import type { AddedPlugins, ProvidersBusy } from "../src/state/providers";
import { pluginSettingsHref, storeHref } from "../src/state/router";
import { closeUnlock, unlockRequest } from "../src/state/unlockPrompt";
import { ProviderRow } from "../src/ui/settings/ProviderRow";

const base: ProviderStatus = {
  id: "openai", label: "OpenAI", kind: "api", state: "not-configured", detail: "OPENAI_API_KEY is not set",
  models: [], detectedModels: [], isDefault: false, defaultReason: null, problem: "no-key",
};
const cli: ProviderStatus = { ...base, id: "gemini-cli", label: "Gemini CLI", kind: "outside-agent", detail: "gemini was not found on PATH", problem: "not-found" };
const ready: ProviderStatus = { ...base, state: "available", detail: "OPENAI_API_KEY is set", problem: null };

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function draw(row: ProviderStatus, over: { added?: AddedPlugins; busy?: ProvidersBusy | null } = {}) {
  const onDetect = vi.fn();
  const onMakeDefault = vi.fn();
  const view: ProvidersView = { providers: [row], detectedAt: null, forcedBy: null, savedDefault: null };
  const host = document.createElement("ul");
  document.body.append(host);
  dispose = render(() => createComponent(ProviderRow, {
    row, view, busy: over.busy ?? null, forcedNote: undefined, workspace: "dev", added: over.added === undefined ? new Set<string>() : over.added, onMakeDefault, onDetect,
  }), host);
  const part = (name: string) => host.querySelector(`[data-pv="${name}"]`);
  return { host, onDetect, onMakeDefault, part, actions: () => [...host.querySelectorAll("li > a, li > button")] };
}

const text = (el: Element | null) => el?.textContent ?? null;

describe("a provider that is not configured", () => {
  // The sentences themselves, per problem, are providers.test.ts's.
  it("draws the problem's sentence, the server's words as its tooltip, and a second line only when it tells more", () => {
    const { part, host } = draw(base);
    expect(text(part("problem"))).toBe("Papote found no API key for OpenAI.");
    expect(part("problem")?.getAttribute("title")).toBe("OPENAI_API_KEY is not set");
    expect(part("detail")).toBeNull();
    expect(part("advice")).toBeNull();
    expect(host.textContent).toContain("Not configured");
    dispose?.();
    expect(text(draw({ ...base, problem: "bad-key", detail: "OpenAI refused the key: 401" }).part("detail"))).toBe("OpenAI refused the key: 401");
    dispose?.();
    // A detail that reads like a locked store changes nothing: only the server's `locked` problem says so.
    const guessed = draw({ ...base, detail: "OPENAI_API_KEY is not set and the secret store is locked" });
    expect([text(guessed.part("problem")), guessed.part("detail")]).toEqual(["Papote found no API key for OpenAI.", null]);
  });

  it("says the secret store is locked and offers Unlock alone, through the unlock prompt", () => {
    const { host, part, actions } = draw({ ...base, problem: "locked", detail: "OPENAI_API_KEY is not set and the secret store is locked" }, { added: new Set(["openai"]) });
    expect(text(part("problem"))).toBe("The secret store is locked, so Papote cannot read the API key for OpenAI.");
    expect([part("detail"), part("advice")]).toEqual([null, null]);
    const button = host.querySelector<HTMLButtonElement>('[data-unlock="openai"]');
    expect(actions()).toEqual([button]);
    expect(button?.textContent).toBe("Unlock…");
    expect(button?.getAttribute("aria-label")).toBe("Unlock the secret store, where the API key for OpenAI may be saved");
    expect(unlockRequest()).toBeNull();
    button?.click();
    expect(unlockRequest()).toEqual({ plugin: "OpenAI", secret: "secret:openai/apiKey" });
    closeUnlock();
  });

  // Where the API key is set: the plugin's settings when it is added to the workspace, else its Marketplace page.
  it.each([
    [new Set(["openai"]), "Set the API key", "Set the API key: OpenAI", pluginSettingsHref("openai", "dev")],
    [new Set<string>(), "Add the plugin", "Add the plugin", storeHref("openai", "dev")],
    // The plugins could not be listed: the plugin's page, under a name true whether it is added or not.
    ["unknown" as const, "Open the plugin's page", "Open the plugin's page: OpenAI", storeHref("openai", "dev")],
  ])("offers one link to where the key is set: %#", (added, words, label, href) => {
    const { host, actions } = draw(base, { added });
    const link = host.querySelector<HTMLAnchorElement>('[data-set-key="openai"]');
    expect(actions()).toEqual([link]);
    expect(link?.textContent).toBe(words);
    expect(link?.getAttribute("aria-label")).toContain(label);
    expect(link?.getAttribute("href")).toBe(href);
  });

  it("offers nothing until the workspace's plugins are listed", () => {
    expect(draw(base, { added: null }).actions()).toEqual([]);
  });

  it("says what to do about a program that was not found and offers Detect again, off while the page is busy", () => {
    const { host, part, onDetect, actions } = draw(cli);
    expect(text(part("advice"))).toBe("Install it, then detect again.");
    const button = host.querySelector<HTMLButtonElement>('[data-detect-again="gemini-cli"]');
    expect(actions()).toEqual([button]);
    expect(button?.textContent).toContain("Detect again");
    expect(button?.getAttribute("aria-label")).toBe("Detect again: Gemini CLI");
    button?.click();
    expect(onDetect).toHaveBeenCalledTimes(1);
    dispose?.();
    expect(draw(cli, { busy: { kind: "detect" } }).host.querySelector<HTMLButtonElement>('[data-detect-again="gemini-cli"]')?.disabled).toBe(true);
  });
});

describe("an available provider", () => {
  it("offers Make default alone, and no problem line", () => {
    const { host, part, onMakeDefault, actions } = draw(ready);
    expect(part("problem")).toBeNull();
    expect(text(part("detail"))).toBe("OPENAI_API_KEY is set");
    const button = host.querySelector<HTMLButtonElement>('[data-make-default="openai"]');
    expect(actions()).toEqual([button]);
    button?.click();
    expect(onMakeDefault).toHaveBeenCalledWith("openai");
    expect(host.textContent).toContain("Available");
  });
});
