// Settings › General › Auto title: what the model select offers (the tiers, the offered providers'
// models, a saved model no longer offered), and the settings' store: read at start and after a
// reconnect, each setter sending its own field of `general.set` alone, a refused set leaving what
// is saved with the server's words, `general.changed` followed, an older read never over a set.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { GeneralSettingsView } from "@bindings/GeneralSettingsView";
import type { ModelOption } from "@bindings/ModelOption";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";

const fake = vi.hoisted(() => {
  const calls: { method: string; params: unknown }[] = [];
  const handlers = new Map<string, (params: unknown) => Promise<unknown>>();
  const changed = new Set<(view: unknown) => void>();
  const ready = new Set<() => void>();
  return {
    calls,
    handlers,
    changed,
    ready,
    connection: {
      request: (method: string, params: unknown) => {
        calls.push({ method, params });
        const h = handlers.get(method);
        return h ? h(params) : Promise.reject(new Error(`no answer for ${method}`));
      },
      onGeneralChanged: (h: (view: unknown) => void) => { changed.add(h); return () => changed.delete(h); },
      onReady: (h: () => void) => { ready.add(h); return () => ready.delete(h); },
    },
  };
});

vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), connection: fake.connection }));

const { DEFAULT_AUTO_TITLE_TIER, autoTitleModelOptions, modelKey, modelOfKey, saveAutoTitle } = await import("../src/state/autoTitle");
const general = await import("../src/state/generalSettings");
const { autoTitle, autoTitleModel, generalLoad, generalView, loadGeneral, setAutoTitle, setAutoTitleModel, setNewWorkspacesFolder, startGeneral } = general;

const DEFAULTS: GeneralSettingsView = {
  newWorkspacesFolder: null,
  defaultNewWorkspacesFolder: "/h/Papote",
  autoTitle: true,
  autoTitleModel: { kind: "tier", tier: "fast" },
  automationConcurrency: 2,
  automationRunsKept: 5,
};
const flush = () => new Promise((r) => setTimeout(r, 0));

const model = (id: string, label: string): ModelOption => ({ id, label, takesEffort: true, takesImages: true, defaultEffort: null });
const OPTIONS: ChoiceOptions = {
  agents: [],
  providers: [
    { id: "anthropic", label: "Anthropic", kind: "api", reason: null, defaultModel: "claude-sonnet-5-5", models: [model("claude-sonnet-5-5", "Sonnet 5.5"), model("claude-haiku-4-5", "Haiku 4.5")] },
    { id: "ollama", label: "Ollama", kind: "api", reason: null, defaultModel: "qwen:7b", models: [model("qwen:7b", "qwen:7b")] },
  ],
};

beforeEach(() => {
  fake.calls.length = 0;
  fake.handlers.clear();
});

describe("the model select", () => {
  it("gives every model its own value, whatever its ids hold", () => {
    expect(modelKey({ kind: "tier", tier: "fast" })).toBe("tier:fast");
    expect(modelKey({ kind: "exact", provider: "a", model: "b/c" })).not.toBe(modelKey({ kind: "exact", provider: "a/b", model: "c" }));
    expect(modelKey({ kind: "exact", provider: "tier", model: "fast" })).not.toBe(modelKey({ kind: "tier", tier: "fast" }));
  });

  it("offers the three tiers alone, Fast the default, until the providers are known", () => {
    const options = autoTitleModelOptions(null, { kind: "tier", tier: "fast" });
    expect(options.map((o) => o.key)).toEqual(["tier:fast", "tier:balanced", "tier:best"]);
    expect(options.filter((o) => o.kind === "tier" && o.isDefault).map((o) => o.key)).toEqual([`tier:${DEFAULT_AUTO_TITLE_TIER}`]);
  });

  it("lists each offered provider's models after the tiers, by their display names", () => {
    const options = autoTitleModelOptions(OPTIONS, { kind: "tier", tier: "best" });
    expect(options.slice(3)).toEqual([
      { key: modelKey({ kind: "exact", provider: "anthropic", model: "claude-sonnet-5-5" }), model: { kind: "exact", provider: "anthropic", model: "claude-sonnet-5-5" }, kind: "exact", provider: "Anthropic", label: "Sonnet 5.5", offered: true },
      { key: modelKey({ kind: "exact", provider: "anthropic", model: "claude-haiku-4-5" }), model: { kind: "exact", provider: "anthropic", model: "claude-haiku-4-5" }, kind: "exact", provider: "Anthropic", label: "Haiku 4.5", offered: true },
      { key: modelKey({ kind: "exact", provider: "ollama", model: "qwen:7b" }), model: { kind: "exact", provider: "ollama", model: "qwen:7b" }, kind: "exact", provider: "Ollama", label: "qwen:7b", offered: true },
    ]);
  });

  it("keeps the saved exact model in the list, marked, while no provider offers it", () => {
    const gone = { kind: "exact", provider: "mistral", model: "mistral-tiny" } as const;
    const options = autoTitleModelOptions(OPTIONS, gone);
    expect(options.at(-1)).toEqual({ key: modelKey(gone), model: gone, kind: "exact", provider: "Mistral", label: "mistral-tiny", offered: false });
    expect(autoTitleModelOptions(null, gone).filter((o) => o.kind === "exact")).toHaveLength(1);
    const offered = { kind: "exact", provider: "ollama", model: "qwen:7b" } as const;
    expect(autoTitleModelOptions(OPTIONS, offered).filter((o) => o.kind === "exact" && !o.offered)).toEqual([]);
  });

  it("finds the model of the value the select answers, and none for another", () => {
    const options = autoTitleModelOptions(OPTIONS, null);
    expect(modelOfKey(options, "tier:balanced")).toEqual({ kind: "tier", tier: "balanced" });
    expect(modelOfKey(options, modelKey({ kind: "exact", provider: "ollama", model: "qwen:7b" }))).toEqual({ kind: "exact", provider: "ollama", model: "qwen:7b" });
    expect(modelOfKey(options, "tier:tiny")).toBeNull();
    expect(modelOfKey(options, "")).toBeNull();
  });
});

describe("the settings' store", () => {
  it("knows neither setting until they are read, then reads them at start and after a reconnect", async () => {
    expect(autoTitle()).toBeNull();
    expect(autoTitleModel()).toBeNull();
    fake.handlers.set("general.get", () => Promise.resolve({ ...DEFAULTS, autoTitle: false }));
    startGeneral();
    await flush();
    expect(fake.calls).toEqual([{ method: "general.get", params: {} }]);
    expect(autoTitle()).toBe(false);
    expect(autoTitleModel()).toEqual({ kind: "tier", tier: "fast" });
    fake.handlers.set("general.get", () => Promise.resolve(DEFAULTS));
    for (const h of fake.ready) h();
    await flush();
    expect(fake.calls.map((c) => c.method)).toEqual(["general.get", "general.get"]);
    expect(autoTitle()).toBe(true);
  });

  it("sends the switch alone and keeps what the server answers", async () => {
    fake.handlers.set("general.set", () => Promise.resolve({ ...DEFAULTS, autoTitle: false }));
    await setAutoTitle(false);
    expect(fake.calls).toEqual([{ method: "general.set", params: { autoTitle: false } }]);
    expect(autoTitle()).toBe(false);
  });

  it("sends the model alone: a tier, an exact model, or null for the default", async () => {
    const exact = { kind: "exact", provider: "anthropic", model: "claude-haiku-4-5" } as const;
    fake.handlers.set("general.set", (params) => Promise.resolve({ ...DEFAULTS, autoTitleModel: (params as { autoTitleModel: unknown }).autoTitleModel ?? DEFAULTS.autoTitleModel }));
    await setAutoTitleModel({ kind: "tier", tier: "best" });
    expect(autoTitleModel()).toEqual({ kind: "tier", tier: "best" });
    await setAutoTitleModel(exact);
    expect(autoTitleModel()).toEqual(exact);
    await setAutoTitleModel(null);
    expect(autoTitleModel()).toEqual({ kind: "tier", tier: "fast" });
    expect(fake.calls.map((c) => c.params)).toEqual([
      { autoTitleModel: { kind: "tier", tier: "best" } },
      { autoTitleModel: exact },
      { autoTitleModel: null },
    ]);
  });

  it("still sends the folder alone, the auto title untouched", async () => {
    fake.handlers.set("general.set", () => Promise.resolve({ ...DEFAULTS, newWorkspacesFolder: "D:\\ws" }));
    await setNewWorkspacesFolder("D:\\ws");
    expect(fake.calls).toEqual([{ method: "general.set", params: { newWorkspacesFolder: "D:\\ws" } }]);
  });

  it("leaves what is saved when a set is refused, and keeps the server's words", async () => {
    fake.handlers.set("general.set", () => Promise.resolve(DEFAULTS));
    await setAutoTitleModel(null);
    const refusal = new RpcFailure({ code: codes.invalidParams, message: "No provider offers mistral/mistral-tiny now." });
    fake.handlers.set("general.set", () => Promise.reject(refusal));
    const outcome = await saveAutoTitle(() => setAutoTitleModel({ kind: "exact", provider: "mistral", model: "mistral-tiny" }));
    expect(outcome).toEqual({ kind: "failed", message: "No provider offers mistral/mistral-tiny now." });
    expect(generalView()).toEqual(DEFAULTS);
    expect(generalLoad().status).toBe("ready");
  });

  it("says a change that went through", async () => {
    fake.handlers.set("general.set", () => Promise.resolve({ ...DEFAULTS, autoTitle: false }));
    expect(await saveAutoTitle(() => setAutoTitle(false))).toEqual({ kind: "saved" });
  });

  it("follows general.changed", () => {
    const view: GeneralSettingsView = { ...DEFAULTS, autoTitle: false, autoTitleModel: { kind: "tier", tier: "balanced" } };
    for (const h of fake.changed) h(view);
    expect(autoTitle()).toBe(false);
    expect(autoTitleModel()).toEqual({ kind: "tier", tier: "balanced" });
  });

  it("never lets an older read replace a set's answer", async () => {
    let first: (v: unknown) => void = () => {};
    fake.handlers.set("general.get", () => new Promise((r) => { first = r; }));
    const older = loadGeneral();
    fake.handlers.set("general.set", () => Promise.resolve({ ...DEFAULTS, autoTitle: false }));
    await setAutoTitle(false);
    first({ ...DEFAULTS, autoTitle: true });
    await older;
    expect(autoTitle()).toBe(false);
  });
});
