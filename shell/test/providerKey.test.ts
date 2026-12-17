// @vitest-environment jsdom
// An API provider's key on its row of Settings › Providers & models (ui/settings/ProviderKey.tsx):
// where the key comes from, never the key; Save key sends the field's value to `providers.setKey`
// and empties the field at once; Remove saved key sends null; a refusal is said on the row; a
// locked store offers Unlock… and no field.

import type { ProviderKeyStatus } from "@bindings/ProviderKeyStatus";
import type { ProvidersView } from "@bindings/ProvidersView";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createProvidersPage, type ProvidersDeps } from "../src/state/providers";

const askUnlock = vi.hoisted(() => vi.fn());
vi.mock("../src/state/unlockPrompt", async (importOriginal) => ({ ...(await importOriginal<object>()), askUnlock }));

import { ProviderKey } from "../src/ui/settings/ProviderKey";

const KEY = "sk-proj-s3cret";
const VIEW: ProvidersView = { providers: [], detectedAt: null, forcedBy: null, savedDefault: null };
const settle = () => new Promise((r) => setTimeout(r, 0));

let dispose: (() => void) | undefined;
let host: HTMLElement;

afterEach(() => {
  dispose?.();
  dispose = undefined;
  host.remove();
  askUnlock.mockReset();
});

/** Draws the OpenAI row's key over a real page state whose `providers.setKey` the test answers. */
function mount(start: ProviderKeyStatus, locked = false) {
  const calls: { key: string | null; resolve: (v: ProvidersView) => void; reject: (e: unknown) => void }[] = [];
  const deps: ProvidersDeps = {
    list: () => Promise.resolve(VIEW),
    detect: () => Promise.resolve(VIEW),
    setDefault: () => Promise.resolve(VIEW),
    setKey: (_provider, key) => new Promise((resolve, reject) => { calls.push({ key, resolve, reject }); }),
    changed: () => undefined,
    messageOf: (e) => (e instanceof Error ? e.message : String(e)),
  };
  const page = createProvidersPage(deps);
  const onUnlocked = vi.fn();
  const [keyStatus, setKeyStatus] = createSignal(start);
  host = document.createElement("div");
  document.body.append(host);
  dispose = render(
    () => createComponent(ProviderKey, {
      provider: "openai",
      label: "OpenAI API",
      get keyStatus() { return keyStatus(); },
      locked,
      get busy() { return page.state.busy; },
      get error() { return page.state.keyError?.provider === "openai" ? page.state.keyError : null; },
      get done() { return page.state.keyDone?.provider === "openai" ? page.state.keyDone : null; },
      onSetKey: page.setKey,
      onUnlocked,
    }),
    host,
  );
  return { calls, setKeyStatus, page, onUnlocked };
}

const field = () => host.querySelector<HTMLInputElement>('[data-key-field="openai"]');
const button = (action: string) => host.querySelector<HTMLButtonElement>(`[data-key-action="${action}"]`);
const part = (name: string) => host.querySelector<HTMLElement>(`[data-pv="${name}"]`);

describe("an API provider's key", () => {
  it("offers a labelled password field, says there is no key, and offers no Remove", () => {
    mount({ variable: "OPENAI_API_KEY", variableSet: false, saved: false });
    expect(field()?.type).toBe("password");
    expect(field()?.getAttribute("aria-label")).toBe("OpenAI API key");
    // Not a site password: no browser or password manager offers to fill or keep it.
    expect(field()?.getAttribute("autocomplete")).toBe("new-password");
    expect(field()?.hasAttribute("data-1p-ignore")).toBe(true);
    expect(field()?.getAttribute("data-lpignore")).toBe("true");
    expect(field()?.getAttribute("aria-describedby")).toBe("provider-key-openai-hint");
    expect(part("key-source")?.textContent).toBe("Key: none. Save one here, or set OPENAI_API_KEY and start Papote again.");
    expect(button("save")?.getAttribute("aria-label")).toBe("Save key: OpenAI API");
    expect(button("remove")).toBeNull();
    expect(part("key-locked")).toBeNull();
  });

  it("saves the field's key, empties the field at once, never draws the key, and says it was saved", async () => {
    const m = mount({ variable: "OPENAI_API_KEY", variableSet: false, saved: false });
    const input = field();
    if (!input) throw new Error("no field");
    input.value = `  ${KEY} `;
    button("save")?.click();
    expect(m.calls.map((c) => c.key)).toEqual([KEY]);
    expect(input.value).toBe("");
    expect(button("save")?.textContent).toBe("Saving…");
    m.calls[0]?.resolve(VIEW);
    m.setKeyStatus({ variable: "OPENAI_API_KEY", variableSet: false, saved: true });
    await settle();
    expect(part("key-done")?.textContent).toBe("Key saved.");
    expect(part("key-source")?.textContent).toBe("Key: saved in Papote.");
    expect(field()?.placeholder).toBe("Paste a new key to replace the saved one");
    expect(host.innerHTML).not.toContain(KEY);
  });

  it("saves on Enter, and asks for a key rather than sending an empty one", () => {
    const m = mount({ variable: "OPENAI_API_KEY", variableSet: false, saved: false });
    const input = field();
    if (!input) throw new Error("no field");
    input.value = "   ";
    button("save")?.click();
    expect(m.calls).toEqual([]);
    expect(part("key-error")?.textContent).toContain("Paste a key first.");
    expect(input.getAttribute("aria-invalid")).toBe("true");
    input.value = KEY;
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    expect(m.calls.map((c) => c.key)).toEqual([KEY]);
    expect(part("key-error")).toBeNull();
  });

  it("drops \"Paste a key first.\" once another action starts", async () => {
    const m = mount({ variable: "OPENAI_API_KEY", variableSet: false, saved: false });
    button("save")?.click();
    expect(part("key-error")?.textContent).toContain("Paste a key first.");
    m.page.detect();
    await settle();
    expect(part("key-error")).toBeNull();
    expect(field()?.hasAttribute("aria-invalid")).toBe(false);
  });

  it("ties the server's refusal of a key to the field and marks it invalid", async () => {
    const m = mount({ variable: "OPENAI_API_KEY", variableSet: false, saved: false });
    const input = field();
    if (!input) throw new Error("no field");
    input.value = KEY;
    button("save")?.click();
    m.calls[0]?.reject(new Error("the key was refused"));
    await settle();
    expect(part("key-error")?.id).toBe("provider-key-openai-error");
    expect(input.getAttribute("aria-describedby")).toBe("provider-key-openai-hint provider-key-openai-error");
    expect(input.getAttribute("aria-invalid")).toBe("true");
  });

  it("removes the saved key with null, and says a refusal on the row", async () => {
    const m = mount({ variable: "OPENAI_API_KEY", variableSet: false, saved: true });
    expect(button("remove")?.getAttribute("aria-label")).toBe("Remove saved key: OpenAI API");
    button("remove")?.click();
    expect(m.calls.map((c) => c.key)).toEqual([null]);
    expect(button("remove")?.textContent).toBe("Removing…");
    m.calls[0]?.reject(new Error("the secret store is locked"));
    await settle();
    expect(part("key-error")?.getAttribute("role")).toBe("alert");
    expect(part("key-error")?.textContent).toContain("The key could not be removed: the secret store is locked.");
    expect(part("key-done")?.textContent).toBe("");
  });

  it("says the variable wins over a saved key, and still lets the saved one be replaced or removed", () => {
    mount({ variable: "OPENAI_API_KEY", variableSet: true, saved: true });
    expect(part("key")?.dataset.keySource).toBe("variable");
    expect(part("key-source")?.textContent).toContain("from OPENAI_API_KEY");
    expect(part("key-source")?.textContent).toContain("unused while it is set");
    expect(field()).not.toBeNull();
    expect(button("remove")).not.toBeNull();
  });

  it("with a locked store, gives the advice and Unlock…, and no field; once unlocked, the list is read again", () => {
    const m = mount({ variable: "OPENAI_API_KEY", variableSet: false, saved: null }, true);
    expect(part("key-locked")?.textContent).toContain("Unlock the secret store to use the key saved there");
    expect(field()).toBeNull();
    expect(button("save")).toBeNull();
    button("unlock")?.click();
    expect(askUnlock).toHaveBeenCalledTimes(1);
    const asked: unknown = askUnlock.mock.calls[0]?.[0];
    expect(m.onUnlocked).not.toHaveBeenCalled();
    (asked as { onUnlocked?: () => void } | undefined)?.onUnlocked?.();
    expect(m.onUnlocked).toHaveBeenCalledTimes(1);
  });
});
