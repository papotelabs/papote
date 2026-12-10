// @vitest-environment jsdom
// A plugin's secret setting (wiki: Secrets › The shell): Set… and Clear go to the secret store
// (`secrets.set`, `secrets.clear`, never `plugin.settings.set`), a camelCase id included; Show
// reads the value back with `secrets.revealSetting { workspace, plugin, id }` and writes it into
// the page, hidden after 30 s, on Hide, on leaving the page and when Papote loses focus; a locked
// store offers Unlock…, an unavailable secret says so.

import type { SecretsSnapshot } from "@bindings/SecretsSnapshot";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { REVEAL_MS } from "../src/state/secretReveal";

const request = vi.hoisted(() => vi.fn<(method: string, params: unknown) => Promise<unknown>>());
const askUnlock = vi.hoisted(() => vi.fn());
const snapshot = vi.hoisted(() => ({ get: (): unknown => undefined }));
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  // The real connection (other modules listen on it), its requests answered here.
  Object.assign(real.connection, { request });
  return {
    ...real,
    useTopic: (name: () => string | null) => () =>
      name() === "secrets" ? { status: "ready", error: null, errorCode: null, data: snapshot.get() } : { status: "loading", error: null, errorCode: null, data: undefined },
  };
});
vi.mock("../src/state/unlockPrompt", async (importOriginal) => ({ ...(await importOriginal<object>()), askUnlock }));

import { SecretSetting } from "../src/ui/settings/SecretSetting";

const VALUE = "ghp_s3cret-value";
const [topic, setTopic] = createSignal<SecretsSnapshot>({
  status: { mode: "vault", locked: false, vaultAvailable: true, created: true },
  set: { keeper: ["githubToken"] },
});
snapshot.get = topic;

const refusal = (reason: string) => new RpcFailure({ code: codes.conflict, message: "refused", data: { reason } });

let dispose: (() => void) | undefined;
let host: HTMLElement;

function mount() {
  host = document.createElement("div");
  document.body.append(host);
  dispose = render(
    () => createComponent(SecretSetting, {
      workspace: "dev",
      plugin: "keeper",
      pluginName: "Keeper",
      setting: "githubToken",
      title: "GitHub token",
      description: undefined,
      workspaceName: "Dev",
    }),
    host,
  );
}
const button = (action: string) => host.querySelector<HTMLButtonElement>(`[data-action="${action}"]`);
const shownValue = () => host.querySelector<HTMLElement>("[data-secret-value]");
const flush = async () => { await vi.advanceTimersByTimeAsync(0); };

/** The server: the plugin declares `githubToken`; reveal answers `answer`. */
function serve(answer: () => Promise<unknown> = () => Promise.resolve({ value: VALUE })) {
  request.mockImplementation((method: string) => {
    if (method === "secrets.list") return Promise.resolve({ plugin: "keeper", secrets: [{ id: "githubToken", label: "GitHub token" }], set: ["githubToken"] });
    if (method === "secrets.revealSetting") return answer();
    if (method === "secrets.set" || method === "secrets.clear") return Promise.resolve({ plugin: "keeper", secrets: [], set: [] });
    return Promise.reject(new Error(`unexpected ${method}`));
  });
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
  setTopic({ status: { mode: "vault", locked: false, vaultAvailable: true, created: true }, set: { keeper: ["githubToken"] } });
  serve();
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  host.remove();
  request.mockReset();
  askUnlock.mockReset();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

describe("a secret setting's Show", () => {
  it("asks secrets.revealSetting with the workspace, the plugin and the camelCase id, and shows the value", async () => {
    mount();
    await flush();
    expect(shownValue()?.hidden).toBe(true);
    expect(shownValue()?.textContent).not.toContain(VALUE);
    button("show-secret")?.click();
    await flush();
    expect(request).toHaveBeenCalledWith("secrets.revealSetting", { workspace: "dev", plugin: "keeper", id: "githubToken" });
    expect(shownValue()?.hidden).toBe(false);
    expect(shownValue()?.textContent).toContain(VALUE);
    expect(button("hide-secret")).not.toBeNull();
    expect(host.querySelector("[data-secret-setting]")?.hasAttribute("data-secret-shown")).toBe(true);
  });

  it("hides the value after 30 s", async () => {
    mount();
    await flush();
    button("show-secret")?.click();
    await flush();
    await vi.advanceTimersByTimeAsync(REVEAL_MS - 1000);
    expect(shownValue()?.textContent).toContain(VALUE);
    await vi.advanceTimersByTimeAsync(1000);
    expect(shownValue()?.hidden).toBe(true);
    expect(shownValue()?.textContent).not.toContain(VALUE);
    expect(button("show-secret")).not.toBeNull();
  });

  it("hides the value on Hide", async () => {
    mount();
    await flush();
    button("show-secret")?.click();
    await flush();
    button("hide-secret")?.click();
    expect(shownValue()?.hidden).toBe(true);
    expect(shownValue()?.textContent).not.toContain(VALUE);
  });

  it("hides the value when Papote loses focus, and when the store locks", async () => {
    mount();
    await flush();
    button("show-secret")?.click();
    await flush();
    window.dispatchEvent(new Event("blur"));
    expect(shownValue()?.textContent).not.toContain(VALUE);

    button("show-secret")?.click();
    await flush();
    expect(shownValue()?.textContent).toContain(VALUE);
    setTopic({ status: { mode: "password", locked: true, vaultAvailable: true, created: true }, set: {} });
    expect(shownValue()?.textContent).not.toContain(VALUE);
  });

  it("never writes a value that comes back after the page was left", async () => {
    let answer: (v: unknown) => void = () => undefined;
    serve(() => new Promise((resolve) => { answer = resolve; }));
    mount();
    await flush();
    button("show-secret")?.click();
    const value = shownValue();
    dispose?.();
    dispose = undefined;
    answer({ value: VALUE });
    await flush();
    expect(value?.textContent ?? "").not.toContain(VALUE);
  });

  it("offers Unlock… when the store is locked", async () => {
    serve(() => Promise.reject(refusal("locked")));
    mount();
    await flush();
    button("show-secret")?.click();
    await flush();
    expect(askUnlock).toHaveBeenCalledWith({ plugin: "Keeper", secret: "secret:keeper/githubToken", workspace: "Dev" });
    expect(shownValue()?.hidden).toBe(true);
  });

  it("says a short line when the secret is unavailable", async () => {
    serve(() => Promise.reject(refusal("unavailable")));
    mount();
    await flush();
    button("show-secret")?.click();
    await flush();
    expect(askUnlock).not.toHaveBeenCalled();
    expect(host.querySelector('[role="alert"]')?.textContent).toContain("cannot be shown");
  });
});

describe("a secret setting's Set… and Clear", () => {
  it("go to the secret store with the camelCase id, never to the plugin's settings", async () => {
    mount();
    await flush();
    button("replace-secret")?.click();
    await flush();
    const field = host.querySelector<HTMLInputElement>('[data-field="secret-value"]');
    expect(field).not.toBeNull();
    if (field) field.value = "new-token";
    button("save-secret")?.click();
    await flush();
    expect(request).toHaveBeenCalledWith("secrets.set", { plugin: "keeper", id: "githubToken", value: "new-token" });
    expect(field?.value).toBe("");

    button("clear-secret")?.click();
    await flush();
    expect(request).toHaveBeenCalledWith("secrets.clear", { plugin: "keeper", id: "githubToken" });
    expect(request.mock.calls.map(([method]) => method)).not.toContain("plugin.settings.set");
  });
});
