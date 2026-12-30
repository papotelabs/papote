// The tab and the panel against a stand-in shell and backend: what they draw for each place the
// key may come from, a key Mammouth refused, the models with and without prices, the tiers, a model
// list that could not be read, a failed read, and Refresh's Detect.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler } from "./fakeShell.ts";
import "./loadViews.ts";

const NOW = Date.now();

const STATUS = {
  provider: "mammouth", label: "Mammouth", state: "available", detail: "Key from MAMMOUTH_API_KEY · 3 models listed", problem: null, isDefault: false,
  key: { found: "env", variable: "MAMMOUTH_API_KEY", secret: "apiKey" },
  models: [
    { id: "claude-opus-5-5", label: "Claude Opus 5.5", price: { input: 4, output: 20 } },
    { id: "mistral-large-4", label: "Mistral Large 4", price: { input: 1.36, output: 4.18 } },
    { id: "gemini-4-hydrogen", label: "Gemini 4 Hydrogen", price: null },
  ],
  modelsFrom: "api", listFailed: null,
  tiers: [
    { tier: "fast", model: null, saved: null, suggested: "claude-haiku-5-5", standsIn: "balanced" },
    { tier: "balanced", model: "claude-sonnet-5-5", saved: null, suggested: "claude-sonnet-5-5", standsIn: null },
    { tier: "best", model: "claude-opus-5-5", saved: "claude-opus-5-5", suggested: "claude-opus-5-5", standsIn: null },
  ],
  detectedAt: NOW - 120_000,
};
type Status = typeof STATUS;
const NO_KEY: Status = {
  ...STATUS, state: "not-configured", problem: "no-key" as unknown as null,
  detail: "No Mammouth API key: set MAMMOUTH_API_KEY or the Mammouth plugin's API key", key: { ...STATUS.key, found: "none" },
  models: STATUS.models.slice(0, 2), modelsFrom: "built-in",
};
const BAD_KEY: Status = {
  ...STATUS, state: "not-configured", problem: "bad-key" as unknown as null,
  detail: "MAMMOUTH_API_KEY is set, but Mammouth refused the key: authentication failed: invalid API key",
  modelsFrom: "built-in",
};
const ACCOUNT = "https://mammouth.ai/app/account/settings/api";

function backend(status: unknown = STATUS, over: Record<string, Handler> = {}): Record<string, Handler> {
  return { "status.read": () => ({ status }), ...over };
}

let shell: FakeShell;

async function start(view: "mammouth" | "panel", handlers: Record<string, Handler>, context: Record<string, unknown> = {}) {
  shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import(`../views/${view}.ts`);
  shell.init(view === "panel" ? "dashboard.panel" : "shell.tab", context);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The pieces of the `ui-text` whose text starts with `start`: its texts, and its elements by tag. */
function sentence(start: string): string[] {
  const text = shell.find("ui-text", (n) => shell.textOf(n).startsWith(start));
  return text.children.map((id) => shell.nodes.get(id)!).map((n) => (n.kind === "text" ? n.data : n.tag));
}

const errors = (): string => [...shell.all("ui-error-state").map((n) => String(n.props.title)), ...shell.sent("toast").filter((m) => m.tone === "danger").map((m) => String(m.text))].join("\n");
const hrefs = (): string[] => shell.all("ui-link").map((l) => String(l.props.href));
const rowsOf = (label: string): string[] => shell.one("ui-table", { label }).children.map((id) => shell.textOf(shell.nodes.get(id)!));

afterEach(() => vi.clearAllTimers());

describe("the Mammouth tab", () => {
  it("draws the provider, the key's place, the models and the tiers", async () => {
    await start("mammouth", backend());
    const t = shell.text();
    expect(t).toContain("Available");
    expect(t).toContain("Not the default provider");
    expect(t).toContain("Key from MAMMOUTH_API_KEY · 3 models listed");
    expect(t).toContain("Found in MAMMOUTH_API_KEY");
    expect(sentence("The environment variable")).toEqual(["The environment variable ", "ui-code", " holds it; it comes before the key in ", "ui-link", "."]);
    expect(t).toContain("3 models, as Mammouth's API listed them at the last detection.");
    expect(shell.textOf(shell.one("ui-page-meta"))).toMatch(/^Updated \d{1,2}:\d\d( [AP]M)?$/);
    expect(shell.all("ui-heading").map((h) => shell.textOf(h))).toEqual(["Provider", "API key", "Models", "Tiers", "Documentation"]);
    expect(t).not.toMatch(/[{}]/);
  });

  it("lists each model with its price in US dollars per million tokens, Not known without one", async () => {
    await start("mammouth", backend());
    expect(shell.one("ui-table", { label: "Models" }).props.columns).toEqual([
      { label: "Model" }, { label: "Id" }, { label: "Input", align: "end" }, { label: "Output", align: "end" },
    ]);
    expect(rowsOf("Models")).toEqual([
      "Claude Opus 5.5 claude-opus-5-5 $4.00 $20.00",
      "Mistral Large 4 mistral-large-4 $1.36 $4.18",
      "Gemini 4 Hydrogen gemini-4-hydrogen Not known Not known",
    ]);
    expect(shell.text()).toContain("Prices in US dollars per million tokens");
  });

  it("says when no model has a price", async () => {
    await start("mammouth", backend({ ...STATUS, models: STATUS.models.map((m) => ({ ...m, price: null })) }));
    expect(shell.text()).toContain("Papote knows no price for these models");
    expect(shell.text()).not.toContain("$");
  });

  it("draws each tier: unmapped with the tier in its place, Papote's default, the person's choice", async () => {
    await start("mammouth", backend());
    expect(rowsOf("Tiers")).toEqual([
      "Fast Not mapped: Balanced runs in its place Papote's default",
      "Balanced claude-sonnet-5-5 Papote's default",
      "Best Claude Opus 5.5 You",
    ]);
  });

  it("says a choice no longer offered", async () => {
    const tiers = STATUS.tiers.map((r) => (r.tier === "best" ? { ...r, saved: "claude-opus-4", model: "claude-opus-5-5" } : r));
    await start("mammouth", backend({ ...STATUS, tiers }));
    expect(shell.text()).toContain("Your choice claude-opus-4 is not offered");
  });

  it("says once where to set a missing key and where to get one, as a state and no failure", async () => {
    await start("mammouth", backend(NO_KEY));
    const t = shell.text();
    expect(shell.all("ui-status").map((n) => [shell.textOf(n), n.props.state])).toEqual([["No key found", "warning"], ["Not the default provider", "idle"]]);
    expect(shell.one("ui-empty").props).toEqual({ title: "No Mammouth API key yet", icon: "key-round", compact: true });
    // One sentence in the empty state, the page where a key is made a link in it.
    expect(sentence("Set ")).toEqual([
      "Set ", "ui-code", " before starting Papote, or type the key in ", "ui-link", ", then press Refresh. Get a key in ", "ui-link",
      ". API credits are separate from the Mammouth chat subscription.",
    ]);
    expect([...shell.walk(shell.one("ui-empty").id)].filter((n) => n.tag === "ui-link").map((l) => l.props.href)).toEqual(["papote:settings/plugins/plugin/mammouth", ACCOUNT]);
    expect(shell.all("ui-text", { tone: "danger" })).toEqual([]);
    expect(t).toContain("2 models, from Papote's built-in list");
    expect(t).not.toMatch(/[{}]/);
  });

  it("says a key from the secret store, and a locked store, never the key", async () => {
    await start("mammouth", backend({ ...STATUS, key: { ...STATUS.key, found: "secret" } }));
    expect(shell.text()).toContain("Found in Papote's secret store");
    expect(hrefs()).not.toContain("https://mammouth.ai/app/account/settings/api");
    await start("mammouth", backend({ ...NO_KEY, key: { ...STATUS.key, found: "locked" } }));
    expect(shell.text()).toContain("Secret store locked");
    expect(shell.text()).toContain("Papote's secret store is locked");
  });

  it("says a key Mammouth refused apart from no key: where it was found, where to replace it and to make one", async () => {
    await start("mammouth", backend(BAD_KEY));
    const t = shell.text();
    expect(t).toContain("Not set up");
    expect(t).toContain("MAMMOUTH_API_KEY is set, but Mammouth refused the key");
    expect(shell.all("ui-empty")).toEqual([]);
    expect(t).toContain("Refused by Mammouth: the key in MAMMOUTH_API_KEY");
    expect(t).not.toContain("No key found");
    expect(t).not.toContain("Found in");
    expect(t).not.toContain("Get a key");
    expect(shell.find("ui-status", (n) => shell.textOf(n).startsWith("Refused")).props).toEqual({ state: "failed", icon: "key-round" });
    expect(sentence("Mammouth refused the key in")).toEqual([
      "Mammouth refused the key in ", "ui-code", ". Put a working key in ", "ui-code", ", then start Papote again; or remove ", "ui-code",
      " and type the key in ", "ui-link", ".",
    ]);
    expect(sentence("Make a new key")).toEqual(["Make a new key in ", "ui-link", ", and check that the account has API credits."]);
    expect(hrefs()).toContain("papote:settings/plugins/plugin/mammouth");
    expect(hrefs()).toContain(ACCOUNT);
    expect(t).not.toMatch(/[{}]/);
  });

  it("says a refused key from the secret store: replace it in the plugin's settings", async () => {
    await start("mammouth", backend({ ...BAD_KEY, key: { ...STATUS.key, found: "secret" } }));
    expect(shell.text()).toContain("Refused by Mammouth: the key in Papote's secret store");
    expect(sentence("Mammouth refused the key typed")).toEqual(["Mammouth refused the key typed in ", "ui-link", ". Type a working one there, then press Refresh."]);
    expect(hrefs()).toContain(ACCOUNT);
  });

  it("says why the model list could not be read, the provider still available on the built-in list", async () => {
    await start("mammouth", backend({ ...STATUS, modelsFrom: "built-in", listFailed: "Mammouth answered HTTP 503" }));
    const t = shell.text();
    expect(t).toContain("Available");
    expect(t).toContain("Found in MAMMOUTH_API_KEY");
    expect(t).toContain("3 models, from Papote's built-in list.");
    expect(t).not.toContain("Mammouth's API was not asked");
    expect(t).toContain("Mammouth's model list could not be read: Mammouth answered HTTP 503. Papote's built-in list is shown.");
    expect(rowsOf("Models")[0]).toBe("Claude Opus 5.5 claude-opus-5-5 $4.00 $20.00");
  });

  it("links to Mammouth's API docs and to Settings › Agents & models › Providers, and to no status page", async () => {
    await start("mammouth", backend());
    expect(shell.byText("ui-link", "Mammouth API quick start").props.href).toBe("https://info.mammouth.ai/docs/api-quick-start/");
    expect(hrefs()).toContain("papote:settings/agents/providers");
    expect(hrefs().some((h) => h.includes("status."))).toBe(false);
    expect(shell.all("ui-frame")).toHaveLength(0);
  });

  it("detects again on Refresh, once while it runs, and enables it again after", async () => {
    await start("mammouth", backend());
    const bar = shell.one("ui-page-toolbar");
    expect(bar.props.items).toEqual([{ key: "refresh", label: "Refresh", icon: "refresh-cw" }]);
    shell.event(bar, "press", { key: "refresh" });
    shell.event(bar, "press", { key: "refresh" });
    await shell.settle();
    expect(shell.calls.map((c) => c.args)).toEqual([{}, { refresh: true }]);
    const disabled = (v: unknown) => Array.isArray(v) && (v[0] as { disabled?: boolean }).disabled === true;
    expect(shell.records.some((r) => r.op === "prop" && r.id === bar.id && r.name === "items" && disabled(r.value))).toBe(true);
    expect(bar.props.items).toEqual([{ key: "refresh", label: "Refresh", icon: "refresh-cw" }]);
  });

  it("says a failed read, and keeps the docs' link", async () => {
    await start("mammouth", backend(STATUS, { "status.read": () => { throw new Error("Papote is stopping"); } }));
    expect(errors()).toBe("Could not read the Mammouth provider's state: Papote is stopping.");
    expect(hrefs()).toContain("https://info.mammouth.ai/docs/api-quick-start/");
  });

  it("refuses an answer that is not a status", async () => {
    await start("mammouth", backend({ provider: "mammouth" }));
    expect(errors()).toContain("the plugin's backend answered something else");
  });

  it("draws again when the locale changes, prices in the locale's way", async () => {
    await start("mammouth", backend());
    const before = shell.records.length;
    shell.init("shell.tab", {}, "regular", "fr-FR");
    await shell.settle();
    expect(shell.records.length).toBeGreaterThan(before);
    expect(shell.refused).toEqual([]);
    expect(shell.textOf(shell.one("ui-page-meta"))).toMatch(/^Updated \d\d:\d\d$/);
    expect(rowsOf("Models")[1]).toMatch(/1,36\s\$US/);
  });
});

describe("the Mammouth panel", () => {
  it("shows the state, the key's place, the model count and the default model", async () => {
    await start("panel", backend({ ...STATUS, models: [...STATUS.models, { id: "claude-sonnet-5-5", label: "Claude Sonnet 5.5", price: null }] }), { columns: 2 });
    const t = shell.text();
    expect(t).toContain("Available");
    expect(t).toContain("Found in MAMMOUTH_API_KEY");
    expect(shell.textOf(shell.one("ui-kv-item", { label: "Models" }))).toBe("4 models");
    expect(shell.textOf(shell.one("ui-kv-item", { label: "Default model" }))).toBe("Claude Sonnet 5.5");
    expect(shell.one("ui-kv").props.layout).toBe("inline");
    expect(hrefs()).not.toContain("papote:mammouth");
    expect(t).not.toContain("$");
  });

  it("says where to set a missing key, stacked at one column", async () => {
    await start("panel", backend(NO_KEY), { columns: 1 });
    expect(shell.all("ui-status").map((n) => [shell.textOf(n), n.props.state])).toEqual([["No key found", "warning"]]);
    expect(sentence("Set the key")).toEqual(["Set the key in ", "ui-link", "."]);
    expect(shell.one("ui-kv").props.layout).toBe("stacked");
  });

  it("says a refused key, where to replace it and where to make one, apart from no key", async () => {
    await start("panel", backend(BAD_KEY), { columns: 1 });
    expect(shell.text()).toContain("Refused by Mammouth: the key in MAMMOUTH_API_KEY");
    expect(shell.text()).not.toContain("Set the key");
    expect(sentence("Replace the refused key")).toEqual(["Replace the refused key in ", "ui-code", ", then start Papote again. New keys: ", "ui-link", "."]);
    expect(hrefs()).toContain(ACCOUNT);
    await start("panel", backend({ ...BAD_KEY, key: { ...STATUS.key, found: "secret" } }), { columns: 1 });
    expect(sentence("Replace the refused key")).toEqual(["Replace the refused key in ", "ui-link", ". New keys: ", "ui-link", "."]);
    expect(hrefs()).toContain("papote:settings/plugins/plugin/mammouth");
  });

  it("says nothing of the key when it was found and not refused", async () => {
    await start("panel", backend({ ...STATUS, modelsFrom: "built-in", listFailed: "timed out" }), { columns: 1 });
    expect(shell.text()).not.toMatch(/Set the key|Replace the refused key/);
    expect(shell.text()).toContain("Available");
  });

  it("says None when no tier is mapped, and a failed read", async () => {
    await start("panel", backend({ ...STATUS, tiers: [] }), { columns: 1 });
    expect(shell.textOf(shell.one("ui-kv-item", { label: "Default model" }))).toBe("None");
    await start("panel", backend(STATUS, { "status.read": () => { throw new Error("timed out"); } }), { columns: 1 });
    expect(errors()).toBe("Could not read the Mammouth provider's state: timed out.");
    expect(hrefs()).not.toContain("papote:mammouth");
  });

  it("never asks for a Detect, and redraws at another width", async () => {
    await start("panel", backend(), { columns: 1 });
    shell.context({ columns: 3 });
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.one("ui-kv").props.layout).toBe("inline");
    expect(shell.calls.every((c) => Object.keys(c.args).length === 0)).toBe(true);
  });
});
