// Settings › Providers & models: the page's state through its four calls (stale answers, busy,
// failures, the chip's options listed again, a key saved or removed) and the readings of a
// `ProvidersView`.

import type { ProviderStatus } from "@bindings/ProviderStatus";
import type { ProvidersView } from "@bindings/ProvidersView";
import { describe, expect, it } from "vitest";
import {
  actionErrorLine, choiceLine, listErrorLine, createProvidersPage, detectedLine, forcedLine, keyErrorLine, keySourceLine, kindLabel,
  modelNames, modelsText, offersAutomatic, offersKeyField, offersMakeDefault, reasonLine, stateLabel, unavailableDefaultLine, type ProvidersDeps,
} from "../src/state/providers";
import { pt } from "../src/state/providerStrings";

const model = (label: string) => ({ id: label.toLowerCase(), label, takesEffort: true, takesImages: true });
const claude: ProviderStatus = {
  id: "claude-code", label: "Claude Code", kind: "outside-agent", state: "available",
  detail: "claude 2.1.319 at C:\\Users\\me\\.local\\bin\\claude.exe, signed in (claude.ai)",
  models: [model("Default"), model("Opus"), model("Sonnet")], detectedModels: [],
  isDefault: true, defaultReason: "claude 2.1.319 at C:\\…\\claude.exe, signed in (claude.ai)", problem: null, key: null,
};
const anthropic: ProviderStatus = {
  id: "anthropic", label: "Anthropic API", kind: "api", state: "not-configured", detail: "ANTHROPIC_API_KEY is not set and no key is saved",
  models: [], detectedModels: [], isDefault: false, defaultReason: null, problem: "no-key",
  key: { variable: "ANTHROPIC_API_KEY", variableSet: false, saved: false },
};
const openai: ProviderStatus = {
  id: "openai", label: "OpenAI API", kind: "api", state: "not-configured", detail: "OPENAI_API_KEY is not set and no key is saved",
  models: [], detectedModels: [], isDefault: false, defaultReason: null, problem: "no-key",
  key: { variable: "OPENAI_API_KEY", variableSet: false, saved: false },
};
const ollama: ProviderStatus = {
  id: "ollama", label: "Ollama", kind: "api", state: "not-supported-yet", detail: "127.0.0.1:11434 answered",
  models: [], detectedModels: ["ministral-3:latest", "qwen3:4b"], isDefault: false, defaultReason: null, problem: null, key: null,
};
const demo: ProviderStatus = {
  id: "demo", label: "Demo", kind: "demo", state: "available", detail: "offered in a debug build",
  models: [model("Demo")], detectedModels: [], isDefault: false, defaultReason: null, problem: null, key: null,
};
const view = (over: Partial<ProvidersView> = {}): ProvidersView => ({
  providers: [claude, anthropic, openai, ollama, demo], detectedAt: 1_763_474_520_000, forcedBy: null, savedDefault: null, ...over,
});

/** A call the test answers when it chooses. */
function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}
const settle = () => new Promise((r) => setTimeout(r, 0));

function fakeDeps() {
  const calls: {
    list: ReturnType<typeof deferred<ProvidersView>>[];
    detect: ReturnType<typeof deferred<ProvidersView>>[];
    setDefault: (string | null)[];
    setKey: { provider: string; key: string | null; answer: ReturnType<typeof deferred<ProvidersView>> }[];
  } = { list: [], detect: [], setDefault: [], setKey: [] };
  const answers: ReturnType<typeof deferred<ProvidersView>>[] = [];
  let changed = 0;
  const deps: ProvidersDeps = {
    list: () => { const d = deferred<ProvidersView>(); calls.list.push(d); return d.promise; },
    detect: () => { const d = deferred<ProvidersView>(); calls.detect.push(d); return d.promise; },
    setDefault: (provider) => { calls.setDefault.push(provider); const d = deferred<ProvidersView>(); answers.push(d); return d.promise; },
    setKey: (provider, key) => { const answer = deferred<ProvidersView>(); calls.setKey.push({ provider, key, answer }); return answer.promise; },
    changed: () => { changed += 1; },
    messageOf: (e) => (e instanceof Error ? e.message : String(e)),
  };
  return { deps, calls, answers, changed: () => changed };
}

describe("the page's state", () => {
  it("lists on load, and says why when the list fails", async () => {
    const f = fakeDeps();
    const page = createProvidersPage(f.deps);
    page.load();
    expect(page.state.status).toBe("loading");
    f.calls.list[0]?.reject(new Error("Not connected"));
    await settle();
    expect(page.state).toMatchObject({ status: "error", error: "Not connected", view: null });
    page.load();
    f.calls.list[1]?.resolve(view());
    await settle();
    expect(page.state.status).toBe("ready");
    expect(page.state.view?.providers[0]?.id).toBe("claude-code");
    expect(f.changed()).toBe(0);
  });

  it("is busy while Detect runs, refuses a second action meanwhile, then lists the chip's options again", async () => {
    const f = fakeDeps();
    const page = createProvidersPage(f.deps);
    page.detect();
    expect(page.state.busy).toEqual({ kind: "detect" });
    page.detect();
    page.setDefault("demo");
    expect(f.calls.detect).toHaveLength(1);
    expect(f.calls.setDefault).toEqual([]);
    f.calls.detect[0]?.resolve(view({ detectedAt: 5 }));
    await settle();
    expect(page.state.busy).toBeNull();
    expect(page.state.view?.detectedAt).toBe(5);
    expect(f.changed()).toBe(1);
  });

  it("sends the provider, or null for Automatic, and keeps the list when the change is refused", async () => {
    const f = fakeDeps();
    const page = createProvidersPage(f.deps);
    page.load();
    f.calls.list[0]?.resolve(view());
    await settle();
    page.setDefault("demo");
    expect(page.state.busy).toEqual({ kind: "default", provider: "demo" });
    f.answers[0]?.reject(new Error("forced by PAPOTE_PROVIDER"));
    await settle();
    expect(page.state.busy).toBeNull();
    expect(page.state.actionError).toEqual({ kind: "default", message: "forced by PAPOTE_PROVIDER" });
    expect(page.state.view?.savedDefault).toBeNull();
    expect(f.changed()).toBe(0);
    page.setDefault(null);
    expect(page.state.actionError).toBeNull();
    f.answers[1]?.resolve(view());
    await settle();
    expect(f.calls.setDefault).toEqual(["demo", null]);
    expect(f.changed()).toBe(1);
  });

  it("never lets an older answer overwrite a newer one", async () => {
    const f = fakeDeps();
    const page = createProvidersPage(f.deps);
    page.load();
    page.detect();
    f.calls.detect[0]?.resolve(view({ detectedAt: 2 }));
    await settle();
    f.calls.list[0]?.resolve(view({ detectedAt: 1 }));
    await settle();
    expect(page.state.view?.detectedAt).toBe(2);
    expect(page.state.status).toBe("ready");
  });
});

describe("a provider's API key", () => {
  const saved = view({ providers: [claude, anthropic, { ...openai, state: "available", key: { variable: "OPENAI_API_KEY", variableSet: false, saved: true } }] });

  it("sends the key, takes the new view, notes it on the row, and lists the chip's options again", async () => {
    const f = fakeDeps();
    const page = createProvidersPage(f.deps);
    const done = page.setKey("openai", "sk-proj-1");
    expect(page.state.busy).toEqual({ kind: "key", provider: "openai", remove: false });
    expect(f.calls.setKey.map((c) => [c.provider, c.key])).toEqual([["openai", "sk-proj-1"]]);
    f.calls.setKey[0]?.answer.resolve(saved);
    expect(await done).toBe(true);
    expect(page.state.busy).toBeNull();
    expect(page.state.keyDone).toEqual({ provider: "openai", remove: false });
    expect(page.state.view?.providers.find((p) => p.id === "openai")?.key?.saved).toBe(true);
    expect(f.changed()).toBe(1);
    // The key is passed on, never kept in the page's state.
    expect(JSON.stringify(page.state)).not.toContain("sk-proj-1");
  });

  it("removes with null, and says a refusal on the row, not above the list", async () => {
    const f = fakeDeps();
    const page = createProvidersPage(f.deps);
    const done = page.setKey("anthropic", null);
    expect(page.state.busy).toEqual({ kind: "key", provider: "anthropic", remove: true });
    f.calls.setKey[0]?.answer.reject(new Error("the secret store is locked."));
    expect(await done).toBe(false);
    expect(page.state.keyError).toEqual({ provider: "anthropic", remove: true, message: "the secret store is locked." });
    expect(page.state.actionError).toBeNull();
    expect(page.state.keyDone).toBeNull();
    expect(f.changed()).toBe(0);
    expect(keyErrorLine({ provider: "anthropic", remove: true, message: "the secret store is locked." })).toBe("The key could not be removed: the secret store is locked.");
    expect(keyErrorLine({ provider: "openai", remove: false, message: "the key is empty" })).toBe("The key could not be saved: the key is empty.");
  });

  it("refuses a key while another action runs, and clears the last key's note and error at the next action", async () => {
    const f = fakeDeps();
    const page = createProvidersPage(f.deps);
    page.detect();
    expect(await page.setKey("openai", "sk-1")).toBe(false);
    expect(f.calls.setKey).toEqual([]);
    f.calls.detect[0]?.resolve(view());
    await settle();
    const first = page.setKey("openai", "sk-1");
    f.calls.setKey[0]?.answer.resolve(saved);
    await first;
    expect(page.state.keyDone).not.toBeNull();
    page.detect();
    expect(page.state.keyDone).toBeNull();
    expect(page.state.keyError).toBeNull();
  });

  it("keeps each row the same row when a new view only changes its words", async () => {
    const f = fakeDeps();
    const page = createProvidersPage(f.deps);
    page.load();
    f.calls.list[0]?.resolve(view());
    await settle();
    const before = page.state.view?.providers.find((p) => p.id === "openai");
    const done = page.setKey("openai", "sk-1");
    f.calls.setKey[0]?.answer.resolve(view({ providers: [claude, anthropic, { ...openai, detail: "a key is saved in Papote (not checked)" }, ollama, demo] }));
    await done;
    const after = page.state.view?.providers.find((p) => p.id === "openai");
    expect(after).toBe(before);
    expect(after?.detail).toBe("a key is saved in Papote (not checked)");
    // The answers given are never written into.
    expect(openai.detail).toBe("OPENAI_API_KEY is not set and no key is saved");
  });
});

describe("a list overlapping an action", () => {
  it("lets the list answer when Detect fails meanwhile, rather than staying on loading", async () => {
    const f = fakeDeps();
    const page = createProvidersPage(f.deps);
    page.load();
    page.detect();
    f.calls.detect[0]?.reject(new Error("boom"));
    await settle();
    expect(page.state.actionError).toEqual({ kind: "detect", message: "boom" });
    f.calls.list[0]?.resolve(view({ detectedAt: 1 }));
    await settle();
    expect(page.state.status).toBe("ready");
    expect(page.state.view?.detectedAt).toBe(1);
  });

  it("keeps the view and Detect usable while a reconnection lists again, and after that list fails", async () => {
    const f = fakeDeps();
    const page = createProvidersPage(f.deps);
    page.load();
    f.calls.list[0]?.resolve(view({ detectedAt: 1 }));
    await settle();
    page.load();
    expect(page.state.status).toBe("ready");
    expect(page.state.view?.detectedAt).toBe(1);
    page.detect();
    f.calls.detect[0]?.reject(new Error("boom"));
    f.calls.list[1]?.reject(new Error("Not connected"));
    await settle();
    expect(page.state.status).toBe("ready");
    expect(page.state.view?.detectedAt).toBe(1);
    expect(page.state.error).toBe("Not connected");
  });

  it("drops a list asked before an action's view, but not its readiness", async () => {
    const f = fakeDeps();
    const page = createProvidersPage(f.deps);
    page.load();
    page.setDefault("demo");
    f.answers[0]?.resolve(view({ savedDefault: "demo" }));
    await settle();
    f.calls.list[0]?.resolve(view());
    await settle();
    expect(page.state.view?.savedDefault).toBe("demo");
    expect(page.state.status).toBe("ready");
  });
});

describe("the readings of a view", () => {
  it("names states and kinds in the person's words", () => {
    expect(stateLabel("available")).toBe("available");
    expect(stateLabel("not-configured")).toBe("not configured");
    expect(stateLabel("not-supported-yet")).toBe("detected, not supported yet");
    expect(kindLabel("outside-agent")).toBe("outside agent");
    expect(kindLabel("api")).toBe("API");
  });

  it("lists the chip's models, or the names an unsupported provider reported", () => {
    expect(modelNames(claude)).toEqual(["Default", "Opus", "Sonnet"]);
    expect(modelNames(ollama)).toEqual(["ministral-3:latest", "qwen3:4b"]);
    expect(modelsText(ollama, "en-US")).toBe("ministral-3:latest, qwen3:4b");
    expect(modelsText(anthropic)).toBeNull();
  });

  it("gives the default's reason only when it adds to how it was found", () => {
    expect(reasonLine(claude)).toBe(claude.defaultReason);
    expect(reasonLine({ ...claude, defaultReason: claude.detail })).toBeNull();
    expect(reasonLine({ ...demo, defaultReason: "no ANTHROPIC_API_KEY" })).toBeNull();
    expect(reasonLine({ ...demo, isDefault: true, defaultReason: "no ANTHROPIC_API_KEY" })).toBe("no ANTHROPIC_API_KEY");
  });

  it("offers Make default on an available row that is not the saved default, and Automatic while one is saved", () => {
    expect(offersMakeDefault(view(), claude)).toBe(true);
    expect(offersMakeDefault(view(), demo)).toBe(true);
    expect(offersMakeDefault(view(), anthropic)).toBe(false);
    expect(offersMakeDefault(view(), ollama)).toBe(false);
    expect(offersMakeDefault(view({ savedDefault: "claude-code" }), claude)).toBe(false);
    expect(offersAutomatic(view())).toBe(false);
    expect(offersAutomatic(view({ savedDefault: "demo" }))).toBe(true);
  });

  it("says what the default is, and why it cannot be chosen while forced", () => {
    expect(choiceLine(view())).toBe(pt("choice.automatic"));
    expect(choiceLine(view({ savedDefault: "claude-code" }))).toBe("Default for new conversations: Claude Code, your choice.");
    expect(choiceLine(view({ forcedBy: "PAPOTE_PROVIDER", savedDefault: "demo" }))).toBe("Default for new conversations: Claude Code.");
    expect(forcedLine(null)).toBeNull();
    expect(forcedLine("PAPOTE_PROVIDER")).toBe("Set by PAPOTE_PROVIDER; unset it and start Papote again to choose here.");
    expect(forcedLine("--provider")).toContain("--provider");
  });

  it("says when the saved default is not available and which one is used", () => {
    expect(unavailableDefaultLine(view({ savedDefault: "anthropic" }))).toBe("Your default, Anthropic API, is not available now; Claude Code is used.");
    expect(unavailableDefaultLine(view({ savedDefault: "openai" }))).toBe("Your default, OpenAI API, is not available now; Claude Code is used.");
    expect(unavailableDefaultLine(view({ savedDefault: "mistral" }))).toBe("Your default, mistral, is not available now; Claude Code is used.");
    expect(unavailableDefaultLine(view({ savedDefault: "claude-code" }))).toBeNull();
    expect(unavailableDefaultLine(view())).toBeNull();
    expect(unavailableDefaultLine(view({ savedDefault: "anthropic", forcedBy: "--provider" }))).toBeNull();
  });

  it("says when Detect last ran, and which action failed", () => {
    expect(detectedLine(null)).toBe("Not detected yet");
    const at = new Date(2026, 10, 18, 14, 2).getTime();
    expect(detectedLine(at, at + 60_000, "en-GB")).toBe("Last detected 14:02 · from the environment Papote started with");
    // In the past: three weeks ago reads as a date, not as a weekday of this week.
    expect(detectedLine(at, at + 21 * 86_400_000, "en-GB")).toBe("Last detected 18 Nov, 14:02 · from the environment Papote started with");
    expect(detectedLine(at, at + 2 * 86_400_000, "en-GB")).toBe("Last detected Wed 14:02 · from the environment Papote started with");
    expect(detectedLine(at, new Date(2027, 0, 5).getTime(), "en-GB")).toBe("Last detected 18 Nov 2026, 14:02 · from the environment Papote started with");
    expect(actionErrorLine({ kind: "detect", message: "boom" })).toBe("Detect failed: boom.");
    expect(actionErrorLine({ kind: "default", message: "boom" })).toBe("The default could not be changed: boom.");
    expect(actionErrorLine({ kind: "detect", message: "Not connected. Try again once it is back." })).toBe("Detect failed: Not connected. Try again once it is back.");
    expect(listErrorLine("Not connected.")).toBe("The providers could not be listed: Not connected.");
  });

  it("says where a key comes from, the variable first, and never offers the field while the store is locked", () => {
    const key = (variableSet: boolean, saved: boolean | null) => ({ variable: "OPENAI_API_KEY", variableSet, saved });
    expect(keySourceLine(key(true, false))).toBe("Key: from OPENAI_API_KEY, in the environment Papote started with.");
    expect(keySourceLine(key(true, null))).toBe("Key: from OPENAI_API_KEY, in the environment Papote started with.");
    expect(keySourceLine(key(true, true))).toContain("The key saved in Papote is kept, unused while it is set.");
    expect(keySourceLine(key(false, true))).toBe("Key: saved in Papote.");
    expect(keySourceLine(key(false, false))).toBe("Key: none. Save one here, or set OPENAI_API_KEY and start Papote again.");
    expect(keySourceLine(key(false, null))).toContain("the secret store is locked");
    expect(offersKeyField(key(false, false))).toBe(true);
    expect(offersKeyField(key(true, true))).toBe(true);
    expect(offersKeyField(key(false, null))).toBe(false);
  });

  it("names OpenAI before the demo in the automatic order", () => {
    expect(pt("choice.automatic")).toBe("Default for new conversations: automatic. Papote picks the first available of the Anthropic API, Claude Code, the OpenAI API, then the demo.");
  });
});
