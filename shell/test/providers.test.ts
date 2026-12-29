// Settings › Providers & models: the page's state through its three calls (stale answers, busy,
// failures, the chip's options listed again) and the readings of a `ProvidersView`.

import type { ProviderStatus } from "@bindings/ProviderStatus";
import type { ProvidersView } from "@bindings/ProvidersView";
import { describe, expect, it } from "vitest";
import {
  actionErrorLine, addedPlugins, adviceLine, choiceLine, listErrorLine, createProvidersPage, detailLine, detectAfterUnlock, detectedLine, forcedLine, kindLabel, modelNames, modelsText,
  offersAutomatic, offersMakeDefault, problemLine, reasonLine, rowFix, stateLabel, unavailableDefaultLine, type ProvidersDeps,
} from "../src/state/providers";
import { pt } from "../src/state/providerStrings";

const model = (label: string) => ({ id: label.toLowerCase(), label, takesEffort: true, takesImages: true, defaultEffort: null });
const claude: ProviderStatus = {
  id: "claude-code", label: "Claude Code", kind: "outside-agent", state: "available",
  detail: "claude 2.1.319 at C:\\Users\\me\\.local\\bin\\claude.exe, signed in (claude.ai)",
  models: [model("Default"), model("Opus"), model("Sonnet")], detectedModels: [],
  isDefault: true, defaultReason: "claude 2.1.319 at C:\\…\\claude.exe, signed in (claude.ai)", problem: null,
};
const anthropic: ProviderStatus = {
  id: "anthropic", label: "Anthropic API", kind: "api", state: "not-configured", detail: "ANTHROPIC_API_KEY is not set",
  models: [], detectedModels: [], isDefault: false, defaultReason: null, problem: "no-key",
};
const ollama: ProviderStatus = {
  id: "ollama", label: "Ollama", kind: "api", state: "available", detail: "127.0.0.1:11434 answered; 2 models pulled",
  models: [model("ministral-3:latest"), model("qwen3:4b")], detectedModels: [], isDefault: false, defaultReason: null, problem: null,
};
const ollamaDown: ProviderStatus = {
  ...ollama, state: "not-configured", detail: "Ollama is not running: nothing answered at 127.0.0.1:11434", models: [], problem: "not-found",
};
const unsupported: ProviderStatus = {
  ...ollama, id: "llamafile", label: "Llamafile", state: "not-supported-yet", models: [], detectedModels: ["tiny"],
};
const demo: ProviderStatus = {
  id: "demo", label: "Demo", kind: "demo", state: "available", detail: "offered in a debug build",
  models: [model("Demo")], detectedModels: [], isDefault: false, defaultReason: null, problem: null,
};
const view = (over: Partial<ProvidersView> = {}): ProvidersView => ({
  providers: [claude, anthropic, ollama, demo], detectedAt: 1_763_474_520_000, forcedBy: null, savedDefault: null, ...over,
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
  const calls: { list: ReturnType<typeof deferred<ProvidersView>>[]; detect: ReturnType<typeof deferred<ProvidersView>>[]; setDefault: (string | null)[] } = {
    list: [], detect: [], setDefault: [],
  };
  const answers: ReturnType<typeof deferred<ProvidersView>>[] = [];
  let changed = 0;
  const deps: ProvidersDeps = {
    list: () => { const d = deferred<ProvidersView>(); calls.list.push(d); return d.promise; },
    detect: () => { const d = deferred<ProvidersView>(); calls.detect.push(d); return d.promise; },
    setDefault: (provider) => { calls.setDefault.push(provider); const d = deferred<ProvidersView>(); answers.push(d); return d.promise; },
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
    expect(stateLabel("available")).toBe("Available");
    expect(stateLabel("not-configured")).toBe("Not configured");
    expect(stateLabel("not-supported-yet")).toBe("Detected, not supported yet");
    expect(kindLabel("outside-agent")).toBe("Outside agent");
    expect(kindLabel("api")).toBe("API");
  });

  it("says why a row is not configured in a sentence of ours, chosen on its problem and kind", () => {
    const cli = (problem: ProviderStatus["problem"]): ProviderStatus => ({ ...claude, state: "not-configured", detail: "claude was not found on PATH", problem });
    expect(problemLine(anthropic)).toBe("Papote found no API key for Anthropic API.");
    expect(problemLine({ ...anthropic, problem: "bad-key" })).toBe("Anthropic API refused the API key Papote has.");
    expect(problemLine(cli("not-found"))).toBe("Claude Code is not installed, or Papote cannot find it.");
    // Ollama not answering is not running, the detail saying where it was looked for.
    expect([problemLine(ollamaDown), detailLine(ollamaDown)]).toEqual(["Ollama is not running on this computer, or Papote cannot reach it.", ollamaDown.detail]);
    // Answering with no model: `no-model`, or an older core's `not-found` with that detail; the sentence says it all.
    const noModel: ProviderStatus = { ...ollamaDown, detail: "127.0.0.1:11434 answered, but no model is pulled yet", problem: "no-model" };
    for (const row of [noModel, { ...noModel, problem: "not-found" as const }]) {
      expect([problemLine(row), detailLine(row)]).toEqual(["Ollama runs, but has no model yet.", null]);
      expect(adviceLine(row)).toContain("ollama pull");
      expect(rowFix(row)).toEqual({ kind: "detect" });
    }
    // A locked secret store: whether a key is saved is not known, so "no API key" is not claimed; the sentence says why.
    const locked = { ...anthropic, problem: "locked" as const, detail: "the secret store is locked and ANTHROPIC_API_KEY is not set" };
    expect([problemLine(locked), detailLine(locked), adviceLine(locked)]).toEqual(["The secret store is locked, so Papote cannot read the API key for Anthropic API.", null, null]);
    // `no-key` is read from the problem alone, whatever the detail's words: no guess from the English.
    for (const detail of ["no API key saved in Papote and ANTHROPIC_API_KEY is not set", "MISTRAL_API_KEY is not set, nor the Mistral plugin's API key", "MISTRAL_API_KEY is not set and the secret store is locked", ""]) {
      expect([problemLine({ ...anthropic, detail }), detailLine({ ...anthropic, detail })]).toEqual(["Papote found no API key for Anthropic API.", null]);
    }
    expect(problemLine(cli("too-old"))).toBe("This version of Claude Code is too old for Papote.");
    expect(problemLine(cli("not-signed-in"))).toBe("Claude Code is installed, but not signed in.");
    expect(problemLine(cli("check-failed"))).toBe("Papote could not run Claude Code.");
    expect(problemLine(claude)).toBeNull();
    // What to do, short, for a program the person installs, updates or signs in to elsewhere.
    expect(adviceLine(cli("not-found"))).toBe("Install it, then detect again.");
    expect(adviceLine(cli("too-old"))).toBe("Update it, then detect again.");
    expect(adviceLine(cli("not-signed-in"))).toBe("Sign in with it in a terminal, then detect again.");
    expect(adviceLine(cli("check-failed"))).toBe("Check that it starts in a terminal, then detect again.");
    expect(adviceLine({ ...cli("check-failed"), kind: "api" })).toBeNull();
  });

  it("keeps the server's detail as a second line only where it tells more than the sentence", () => {
    expect(detailLine(claude)).toBe(claude.detail);
    expect(detailLine(anthropic)).toBeNull();
    expect(detailLine({ ...claude, problem: "not-found", detail: "claude was not found on PATH" })).toBeNull();
    expect(detailLine({ ...claude, problem: "not-signed-in" })).toBeNull();
    expect(detailLine({ ...claude, problem: "too-old", detail: "claude 1.0.0, needs 2.0" })).toBe("claude 1.0.0, needs 2.0");
    expect(detailLine({ ...anthropic, problem: "bad-key", detail: "refused: 401" })).toBe("refused: 401");
  });

  it("detects again when the store is unlocked while a row's key was hidden by it, and only then", () => {
    const shown = (problem: ProviderStatus["problem"]) => view({ providers: [claude, { ...anthropic, problem }] });
    expect(detectAfterUnlock(true, false, shown("locked"))).toBe(true);
    expect(detectAfterUnlock(true, false, shown("no-key"))).toBe(false);
    expect(detectAfterUnlock(undefined, false, shown("locked"))).toBe(false);
    expect(detectAfterUnlock(false, true, shown("locked"))).toBe(false);
    expect(detectAfterUnlock(true, false, null)).toBe(false);
  });

  it("knows the plugins added once listed, waits while they load, and says so when they could not be listed", () => {
    expect(addedPlugins("loading", undefined)).toBeNull();
    expect(addedPlugins("error", undefined)).toBe("unknown");
    expect(addedPlugins("error", ["openai"])).toEqual(new Set(["openai"]));
  });

  it("offers one fix per problem: where the key is set, Unlock, or Detect again", () => {
    expect(rowFix(anthropic)).toEqual({ kind: "key", plugin: "anthropic" });
    expect(rowFix({ ...anthropic, id: "mistral", problem: "locked" })).toEqual({ kind: "unlock", secret: "secret:mistral/apiKey" });
    expect(rowFix({ ...anthropic, id: "mistral", problem: "bad-key" })).toEqual({ kind: "key", plugin: "mistral" });
    expect(rowFix(ollamaDown)).toEqual({ kind: "detect" });
    expect(rowFix({ ...claude, problem: "not-signed-in" })).toEqual({ kind: "detect" });
    expect(rowFix(claude)).toBeNull();
  });

  it("lists the chip's models, or the names an unsupported provider reported", () => {
    expect(modelNames(claude)).toEqual(["Default", "Opus", "Sonnet"]);
    expect(modelNames(ollama)).toEqual(["ministral-3:latest", "qwen3:4b"]);
    expect(modelsText(ollama, "en-US")).toBe("ministral-3:latest, qwen3:4b");
    expect(modelNames(unsupported)).toEqual(["tiny"]);
    expect(modelsText(ollamaDown)).toBeNull();
    expect(modelsText(anthropic)).toBeNull();
  });

  it("gives the default's reason only when it adds to how it was found", () => {
    expect(reasonLine(claude)).toBe(claude.defaultReason);
    expect(reasonLine({ ...claude, defaultReason: claude.detail })).toBeNull();
    expect(reasonLine({ ...demo, defaultReason: "no ANTHROPIC_API_KEY" })).toBeNull();
    expect(reasonLine({ ...demo, isDefault: true, defaultReason: "no ANTHROPIC_API_KEY" })).toBe("no ANTHROPIC_API_KEY");
  });

  it("advises replacing a refused key, in its variable or its plugin's settings, and nothing for the other problems", () => {
    const mistral: ProviderStatus = {
      id: "mistral", label: "Mistral", kind: "api", state: "not-configured",
      detail: "MISTRAL_API_KEY is set, but Mistral refused the key: authentication failed: 401",
      models: [], detectedModels: [], isDefault: false, defaultReason: null, problem: "bad-key",
    };
    expect(adviceLine(mistral)).toBe(
      "Replace the refused key with a working one: in MISTRAL_API_KEY, then start Papote again; or, if MISTRAL_API_KEY is not set, in the Mistral plugin's settings, then press Detect.",
    );
    expect(adviceLine({ ...mistral, id: "mammouth", label: "Mammouth" })).toContain("in MAMMOUTH_API_KEY, then start Papote again");
    expect(adviceLine({ ...mistral, id: "openai", label: "OpenAI" })).toBe(
      "Replace the refused key with a working one: in OPENAI_API_KEY, then start Papote again; or, if OPENAI_API_KEY is not set, in the OpenAI plugin's settings, then press Detect.",
    );
    expect(adviceLine({ ...mistral, id: "someday", label: "Someday" })).toBe(
      "Replace the refused key with a working one: in its environment variable, then start Papote again; or in the Someday plugin's settings, then press Detect.",
    );
    expect(adviceLine({ ...mistral, problem: "no-key" })).toBeNull();
    expect(adviceLine(anthropic)).toBeNull();
    expect(adviceLine(claude)).toBeNull();
  });

  it("tells the person to start Ollama when it is not running, and asks for no key", () => {
    expect(adviceLine(ollamaDown)).toContain("then detect again.");
    expect(adviceLine(ollamaDown)).toContain("Start it");
    expect(adviceLine(ollamaDown)).not.toContain("pull");
    expect(adviceLine(ollamaDown)).not.toMatch(/API_KEY/);
    expect(adviceLine({ ...ollamaDown, id: "other", label: "Other" })).toBeNull();
    expect(adviceLine(ollama)).toBeNull();
    expect(offersMakeDefault(view(), ollama)).toBe(true);
    expect(offersMakeDefault(view(), ollamaDown)).toBe(false);
  });

  it("offers Make default on an available row that is not the saved default, and Automatic while one is saved", () => {
    expect(offersMakeDefault(view(), claude)).toBe(true);
    expect(offersMakeDefault(view(), demo)).toBe(true);
    expect(offersMakeDefault(view(), anthropic)).toBe(false);
    expect(offersMakeDefault(view(), unsupported)).toBe(false);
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
    expect(unavailableDefaultLine(view({ savedDefault: "openai" }))).toBe("Your default, openai, is not available now; Claude Code is used.");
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
});
