// @vitest-environment jsdom
// Providers that are listed but not set up: the agent chip's Provider column counts them on one
// line whose tooltip and description give each reason, the composer's strip says a message would
// fail, and the readings behind both.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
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
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: "loading", data: undefined, error: null }),
}));

/** The secrets topic, as the strip reads it: `setSecrets` moves it. */
const secretsTopic = vi.hoisted(() => ({ target: null as ((value: unknown) => void) | null, set(value: unknown): void { this.target?.(value); } }));
vi.mock("../src/state/secrets", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/secrets")>();
  const { createSignal } = await import("solid-js");
  const [state, setState] = createSignal<unknown>({ status: "loading", error: null, errorCode: null, data: undefined });
  secretsTopic.target = setState;
  return { ...real, useSecrets: () => state };
});

import { setChoices } from "../src/state/choices";
import { loadProviderRows, providerRows, setProviderRows, unusableNotice, unusableRows, whyUnusable } from "../src/state/providerRows";
import { setLevelsState } from "../src/state/levels";
import { AgentPanel } from "../src/ui/dock/AgentPanel";
import { UnusableStrip } from "../src/ui/dock/ProviderNotes";

const row = (over: Partial<ProviderStatus> & Pick<ProviderStatus, "id" | "label">): ProviderStatus => ({
  kind: "api", state: "not-configured", detail: "", models: [], detectedModels: [], isDefault: false, defaultReason: null, problem: null, ...over,
});
const view: ProvidersView = {
  providers: [
    row({ id: "claude-code", label: "Claude Code", kind: "outside-agent", state: "available" }),
    row({ id: "anthropic", label: "Anthropic API", problem: "bad-key" }),
    row({ id: "gemini-cli", label: "Gemini CLI", kind: "outside-agent", problem: "not-found" }),
    row({ id: "mammouth", label: "Mammouth", problem: "no-key" }),
    row({ id: "ollama", label: "Ollama", problem: "not-found" }),
  ],
  detectedAt: null, forcedBy: null, savedDefault: null,
};
const options: ChoiceOptions = {
  agents: [{ name: "assistant", label: "Assistant" }],
  providers: [{
    id: "claude-code", label: "Claude Code", kind: "outside-agent", reason: null, defaultModel: "default",
    models: [{ id: "default", label: "Default", takesEffort: true, takesImages: true, defaultEffort: "high" }],
  }],
};

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  request.mockReset();
  setProviderRows({ view: null });
  setChoices({ status: "loading", error: null, options: null });
  setLevelsState({ status: "idle", workspace: null, levels: [], error: null });
});

function mount(component: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(component as () => Element, host);
  return host;
}

describe("the readings", () => {
  it("name why a provider cannot run, in a few words", () => {
    const why = (id: string) => whyUnusable(view.providers.find((p) => p.id === id) ?? row({ id, label: id }));
    expect(why("anthropic")).toBe("key refused");
    expect(why("mammouth")).toBe("no API key");
    expect(why("gemini-cli")).toBe("not found");
    expect(why("ollama")).toBe("not running");
    // Running with no model pulled: `no-model`, or an older core's `not-found` that says so in its detail.
    expect(whyUnusable(row({ id: "ollama", label: "Ollama", problem: "no-model" }))).toBe("no model");
    expect(whyUnusable(row({ id: "ollama", label: "Ollama", problem: "not-found", detail: "127.0.0.1:11434 answered, but no model is pulled yet" }))).toBe("no model");
    expect(whyUnusable(row({ id: "x", label: "X" }))).toBe("not set up");
    expect(whyUnusable(row({ id: "x", label: "X", problem: "not-signed-in" }))).toBe("not signed in");
  });

  it("list the rows not configured and not offered, and none before both are known", () => {
    expect(unusableRows(options, view).map((r) => r.id)).toEqual(["anthropic", "gemini-cli", "mammouth", "ollama"]);
    expect(unusableRows(null, view)).toEqual([]);
    expect(unusableRows(options, null)).toEqual([]);
  });

  it("say a provider's notice only while its row is not configured", () => {
    expect(unusableNotice(view, "anthropic")).toEqual({ label: "Anthropic API", why: "key refused" });
    expect(unusableNotice(view, "claude-code")).toBeNull();
    expect(unusableNotice(view, "unknown")).toBeNull();
    expect(unusableNotice(null, "anthropic")).toBeNull();
  });
});

describe("loading the rows", () => {
  it("asks providers.list and keeps the answer", async () => {
    request.mockResolvedValue(view);
    loadProviderRows();
    await vi.waitFor(() => { expect(providerRows.view?.providers).toHaveLength(5); });
    expect(request).toHaveBeenCalledWith("providers.list", {});
  });

  it("keeps the rows it had when a list fails", async () => {
    setProviderRows({ view });
    request.mockRejectedValue(new Error("offline"));
    loadProviderRows();
    await vi.waitFor(() => { expect(request).toHaveBeenCalled(); });
    expect(providerRows.view?.providers).toHaveLength(5);
  });
});

describe("the agent chip's Provider row", () => {
  const panel = () => mount(() => createComponent(AgentPanel, {
    id: "p", value: { agent: "assistant", provider: "claude-code", model: "default", effort: null }, workspace: "dev", hasMessages: false,
    onChoose: () => Promise.resolve(), onLeave: () => undefined,
  }));

  it("lists the providers set up as rows, then one line for the others, why each in its tooltip and description", () => {
    setChoices({ status: "ready", error: null, options });
    setProviderRows({ view });
    const host = panel();
    const rows = [...host.querySelectorAll('[data-pp-choices="provider"] [role="option"]')].map((o) => o.getAttribute("data-value"));
    expect(rows).toEqual(["claude-code"]);
    const line = host.querySelector<HTMLElement>('[data-pp="provider-unusable"]');
    expect(line?.querySelector("[title]")?.textContent).toBe("4 not set up");
    expect(line?.querySelector("[title]")?.getAttribute("title")).toContain("Anthropic API: not set up, key refused.");
    expect(host.querySelector('[data-unusable="anthropic"]')?.textContent).toBe("Anthropic API: not set up, key refused.");
    expect(host.querySelector('[data-unusable="mammouth"]')?.textContent).toBe("Mammouth: not set up, no API key.");
    const link = host.querySelector('[data-action="provider-setup"]');
    expect(link?.getAttribute("href")).toContain("agents/providers");
    // The link's description is the list of reasons, so a screen reader hears them on it.
    expect(document.getElementById(link?.getAttribute("aria-describedby") ?? "")?.textContent).toContain("Ollama: not set up, not running.");
  });

  it("adds nothing while every provider is usable", () => {
    setChoices({ status: "ready", error: null, options });
    setProviderRows({ view: { ...view, providers: view.providers.slice(0, 1) } });
    const host = panel();
    expect(host.querySelector('[data-pp="provider-unusable"]')).toBeNull();
    expect(host.querySelectorAll('[data-pp-choices="provider"] [role="option"]')).toHaveLength(1);
  });
});

describe("the composer's strip", () => {
  it("says the provider is not usable and why, and links its setup", async () => {
    request.mockResolvedValue(view);
    const host = mount(() => createComponent(UnusableStrip, { provider: "anthropic" }));
    await vi.waitFor(() => { expect(host.querySelector('[data-notice="unusable"]')).not.toBeNull(); });
    expect(host.textContent).toContain("Anthropic API is not usable: key refused.");
    expect(host.textContent).toContain("A message sent now would fail");
    expect(host.querySelector('[data-notice-link="providers"]')?.getAttribute("href")).toContain("agents/providers");
  });

  it("says nothing for a provider that can run", async () => {
    request.mockResolvedValue(view);
    const host = mount(() => createComponent(UnusableStrip, { provider: "claude-code" }));
    await vi.waitFor(() => { expect(request).toHaveBeenCalled(); });
    await vi.waitFor(() => { expect(providerRows.view).not.toBeNull(); });
    expect(host.querySelector('[data-notice="unusable"]')).toBeNull();
  });

  const topic = (locked: boolean, anthropic: string[] = []) => ({
    status: "ready", error: null, errorCode: null,
    data: { status: { mode: "password", locked, vaultAvailable: false, created: true }, set: anthropic.length > 0 ? { anthropic } : {} },
  });
  const lists = () => request.mock.calls.filter((c) => c[0] === "providers.list").length;

  it("reads the rows again when the store is unlocked, and drops the warning the key had caused", async () => {
    secretsTopic.set(topic(true));
    const nokey = { ...view, providers: view.providers.map((p) => (p.id === "anthropic" ? { ...p, problem: "no-key" as const } : p)) };
    const usable = { ...view, providers: view.providers.map((p) => (p.id === "anthropic" ? { ...p, state: "available" as const, problem: null } : p)) };
    request.mockResolvedValueOnce(nokey).mockResolvedValue(usable);
    const host = mount(() => createComponent(UnusableStrip, { provider: "anthropic" }));
    await vi.waitFor(() => { expect(host.textContent).toContain("no API key"); });
    expect(lists()).toBe(1);

    secretsTopic.set(topic(false, ["apiKey"]));
    await vi.waitFor(() => { expect(lists()).toBe(2); });
    await vi.waitFor(() => { expect(host.querySelector('[data-notice="unusable"]')).toBeNull(); });
  });

  it("does not read again for a patch of the topic that changes nothing it follows", async () => {
    secretsTopic.set(topic(false));
    request.mockResolvedValue(view);
    mount(() => createComponent(UnusableStrip, { provider: "anthropic" }));
    await vi.waitFor(() => { expect(lists()).toBe(1); });
    secretsTopic.set(topic(false));
    secretsTopic.set({ ...topic(false), data: { ...topic(false).data, set: { other: ["x"] } } });
    // A change that is followed, as the barrier: once it has read, the earlier patches were seen.
    secretsTopic.set(topic(true));
    await vi.waitFor(() => { expect(lists()).toBe(2); });
  });
});
