// @vitest-environment jsdom
// Settings › General › Updates › Advanced: a failed read and a failed save each offer Investigate.

import type { UpdateSettings } from "@bindings/UpdateSettings";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const startConversation = vi.hoisted(() => vi.fn<(workspace: string | null, text: string) => Promise<string>>(() => Promise.resolve("c_new")));
const state = vi.hoisted(() => ({ desktop: true, settings: null as UpdateSettings | null, settingsError: "the store is locked" }));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), startConversation }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined, framedWorkspace: () => "dev" }));
vi.mock("../src/state/updateClient", () => ({ updates: { state, saveSettings: () => Promise.resolve() } }));

import { GeneralAdvanced } from "../src/ui/settings/GeneralAdvanced";

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; startConversation.mockClear(); });

const flush = () => new Promise((r) => setTimeout(r, 0));

async function investigate(): Promise<string> {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(GeneralAdvanced, { workspace: "dev" }), host);
  await flush();
  const button = host.querySelector<HTMLButtonElement>('[data-action="investigate"]');
  expect(button).not.toBeNull();
  button?.click();
  await flush();
  expect(startConversation).toHaveBeenCalledTimes(1);
  return startConversation.mock.calls[0]?.[1] ?? "";
}

describe("General › Updates › Advanced", () => {
  it("investigates settings that could not be read", async () => {
    state.settings = null;
    const text = await investigate();
    expect(text).toContain("- Page or section: General: updates");
    expect(text).toContain("the store is locked");
  });

  it("investigates settings that could not be saved", async () => {
    state.settings = { channel: "stable", check: "manual", install: "ask" };
    const text = await investigate();
    expect(text).toContain("- Page or section: General: updates");
    expect(text).toContain("the store is locked");
  });
});
