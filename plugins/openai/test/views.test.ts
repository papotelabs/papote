// The tab and the panel against a stand-in shell and backend: what they draw for each place the
// key may come from, a key OpenAI refused, the models with and without prices, the tiers, a model
// list that could not be read, a failed read, and Refresh's Detect.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler } from "./fakeShell.ts";
import "./loadViews.ts";

const NOW = Date.now();
/** Where an OpenAI account makes its API keys. */
const ACCOUNT = "https://platform.openai.com/api-keys";

const STATUS = {
  provider: "openai", label: "OpenAI", state: "available", detail: "Key from OPENAI_API_KEY · 3 models listed", problem: null, isDefault: false,
  key: { found: "env", variable: "OPENAI_API_KEY", secret: "apiKey" },
  models: [
    { id: "gpt-5.2", label: "GPT-5.2", price: { input: 0.5, output: 1.5 } },
    { id: "gpt-5.1", label: "GPT-5.1", price: { input: 0.4, output: 2 } },
    { id: "gpt-4.1", label: "gpt-4.1", price: null },
  ],
  modelsFrom: "api", listFailed: null,
  tiers: [
    { tier: "fast", model: null, saved: null, suggested: "gpt-5-mini", standsIn: "balanced" },
    { tier: "balanced", model: "gpt-5.1", saved: null, suggested: "gpt-5.1", standsIn: null },
    { tier: "best", model: "gpt-5.2", saved: "gpt-5.2", suggested: "gpt-5.2", standsIn: null },
  ],
  detectedAt: NOW - 120_000,
};
type Status = typeof STATUS;
const NO_KEY: Status = {
  ...STATUS, state: "not-configured", problem: "no-key" as unknown as null,
  detail: "No OpenAI API key: set OPENAI_API_KEY or the OpenAI plugin's API key", key: { ...STATUS.key, found: "none" },
  models: STATUS.models.slice(0, 2), modelsFrom: "built-in",
};
const BAD_KEY: Status = {
  ...STATUS, state: "not-configured", problem: "bad-key" as unknown as null,
  detail: "OPENAI_API_KEY is set, but OpenAI refused the key: authentication failed: Unauthorized",
  modelsFrom: "built-in",
};

function backend(status: unknown = STATUS, over: Record<string, Handler> = {}): Record<string, Handler> {
  return { "status.read": () => ({ status }), ...over };
}

let shell: FakeShell;

async function start(view: "openai" | "panel", handlers: Record<string, Handler>, context: Record<string, unknown> = {}) {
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

describe("the OpenAI tab", () => {
  it("draws the provider, the key's place, the models and the tiers", async () => {
    await start("openai", backend());
    const t = shell.text();
    expect(t).toContain("Available");
    expect(t).toContain("Not the default provider");
    expect(t).toContain("Key from OPENAI_API_KEY · 3 models listed");
    expect(t).toContain("Found in OPENAI_API_KEY");
    expect(sentence("The environment variable")).toEqual(["The environment variable ", "ui-code", " holds it; it comes before the key in ", "ui-link", "."]);
    expect(t).toContain("3 models, as OpenAI's API listed them at the last detection.");
    expect(t).toContain("GPT-5.2");
    expect(t).not.toContain("Papote knows no");
    expect(shell.textOf(shell.one("ui-page-meta"))).toMatch(/^Updated \d{1,2}:\d\d( [AP]M)?$/);
    expect(shell.all("ui-heading").map((h) => shell.textOf(h))).toEqual(["Provider", "API key", "Models", "Tiers", "Service status"]);
    // The models have the whole width: only the first and the last pair share a row.
    expect(shell.all("ui-grid").some((g) => [...shell.walk(g.id)].some((n) => n.tag === "ui-table" && n.props.label === "Models"))).toBe(false);
    expect(t).not.toMatch(/[{}]/);
  });

  it("lists each model with its price in US dollars per million tokens, Not known without one", async () => {
    await start("openai", backend());
    expect(shell.one("ui-table", { label: "Models" }).props.columns).toEqual([
      { label: "Model" }, { label: "Id" }, { label: "Input", align: "end" }, { label: "Output", align: "end" },
    ]);
    expect(rowsOf("Models")).toEqual([
      "GPT-5.2 gpt-5.2 $0.50 $1.50",
      "GPT-5.1 gpt-5.1 $0.40 $2.00",
      "gpt-4.1 gpt-4.1 Not known Not known",
    ]);
    expect(shell.text()).toContain("Prices in US dollars per million tokens, input and output");
  });

  it("shows no price for a model whose price is null", async () => {
    await start("openai", backend({ ...STATUS, models: STATUS.models.map((m) => ({ ...m, price: null })) }));
    expect(rowsOf("Models")[0]).toBe("GPT-5.2 gpt-5.2 Not known Not known");
    expect(shell.text()).not.toContain("$");
    expect(shell.text()).toContain("Papote knows no price for these models: its cost cap counts each at OpenAI's dearest price.");
    expect(shell.text()).not.toContain("Prices in US dollars");
  });

  it("says when no model is offered and no tier is mapped, with no table", async () => {
    await start("openai", backend({ ...STATUS, models: [], tiers: [] }));
    expect(shell.text()).toContain("0 models, as OpenAI's API listed them at the last detection.");
    expect(shell.text()).toContain("No model offered.");
    expect(shell.text()).toContain("No tier on this provider.");
    expect(shell.all("ui-table")).toHaveLength(0);
  });

  it("draws each tier: unmapped with the tier in its place, Papote's default, the person's choice", async () => {
    await start("openai", backend());
    const tiers = shell.one("ui-table", { label: "Tiers" });
    const rows = tiers.children.map((id) => shell.textOf(shell.nodes.get(id)!));
    expect(rows).toEqual([
      "Fast Not mapped: Balanced runs in its place Papote's default",
      "Balanced GPT-5.1 Papote's default",
      "Best GPT-5.2 You",
    ]);
  });

  it("says a choice no longer offered", async () => {
    const tiers = STATUS.tiers.map((r) => (r.tier === "best" ? { ...r, saved: "gpt-huge", model: "gpt-5.2" } : r));
    await start("openai", backend({ ...STATUS, tiers }));
    expect(shell.text()).toContain("Your choice gpt-huge is not offered");
  });

  it("says where to set a missing key: the variable or the plugin's settings", async () => {
    await start("openai", backend(NO_KEY));
    const t = shell.text();
    expect(shell.all("ui-status").map((n) => [shell.textOf(n), n.props.state])).toEqual([["No key found", "warning"], ["Not the default provider", "idle"]]);
    expect(shell.one("ui-empty").props).toEqual({ title: "No OpenAI API key yet", icon: "key-round", compact: true });
    // The one sentence ends with the page where a key is made.
    expect(sentence("Set ")).toEqual(["Set ", "ui-code", " before starting Papote, or type the key in ", "ui-link", ", then press Refresh. Get a key in ", "ui-link", "."]);
    expect([...shell.walk(shell.one("ui-empty").id)].filter((n) => n.tag === "ui-link").map((l) => l.props.href)).toEqual(["papote:settings/plugins/plugin/openai", ACCOUNT]);
    expect(t).toContain("2 models, from Papote's built-in list");
    expect(t).not.toMatch(/[{}]/);
  });

  it("says a key from the secret store, and a locked store", async () => {
    await start("openai", backend({ ...STATUS, key: { ...STATUS.key, found: "secret" } }));
    expect(shell.text()).toContain("Found in Papote's secret store");
    await start("openai", backend({ ...NO_KEY, key: { ...STATUS.key, found: "locked" } }));
    expect(shell.text()).toContain("Secret store locked");
    expect(shell.text()).toContain("Papote's secret store is locked");
  });

  it("says a key OpenAI refused apart from no key: where it was found and where to replace it", async () => {
    await start("openai", backend(BAD_KEY));
    const t = shell.text();
    expect(t).toContain("Not set up");
    expect(t).toContain("OPENAI_API_KEY is set, but OpenAI refused the key");
    expect(t).toContain("Refused by OpenAI: the key in OPENAI_API_KEY");
    expect(t).not.toContain("No key found");
    expect(t).not.toContain("Found in");
    expect(shell.find("ui-status", (n) => shell.textOf(n).startsWith("Refused")).props).toEqual({ state: "failed", icon: "key-round" });
    expect(sentence("OpenAI refused the key in")).toEqual([
      "OpenAI refused the key in ", "ui-code", ". Put a working key in ", "ui-code", ", then start Papote again; or remove ", "ui-code",
      " and type the key in ", "ui-link", ".",
    ]);
    expect(sentence("Make a new key")).toEqual(["Make a new key in ", "ui-link", "."]);
    expect(hrefs()).toEqual(expect.arrayContaining(["papote:settings/plugins/plugin/openai", ACCOUNT]));
    expect(t).not.toMatch(/[{}]/);
  });

  it("says a refused key from the secret store: replace it in the plugin's settings", async () => {
    await start("openai", backend({ ...BAD_KEY, key: { ...STATUS.key, found: "secret" } }));
    expect(shell.text()).toContain("Refused by OpenAI: the key in Papote's secret store");
    expect(sentence("OpenAI refused the key typed")).toEqual(["OpenAI refused the key typed in ", "ui-link", ". Type a working one there, then press Refresh."]);
  });

  it("says why the model list could not be read, the provider still available on the built-in list", async () => {
    await start("openai", backend({ ...STATUS, modelsFrom: "built-in", listFailed: "the request timed out" }));
    const t = shell.text();
    expect(t).toContain("Available");
    expect(t).toContain("Found in OPENAI_API_KEY");
    expect(t).toContain("3 models, from Papote's built-in list.");
    expect(t).not.toContain("OpenAI's API was not asked");
    expect(t).toContain("OpenAI's model list could not be read: the request timed out. Papote's built-in list is shown.");
    expect(rowsOf("Models")[0]).toBe("GPT-5.2 gpt-5.2 $0.50 $1.50");
  });

  it("links to OpenAI's status page and to Settings › Agents & models › Providers", async () => {
    await start("openai", backend());
    expect(shell.byText("ui-link", "status.openai.com").props.href).toBe("https://status.openai.com");
    expect(hrefs()).toContain("papote:settings/agents/providers");
    expect(shell.all("ui-frame")).toHaveLength(0);
  });

  it("detects again on Refresh, once while it runs, and enables it again after", async () => {
    await start("openai", backend());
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

  it("says a failed read, and keeps the status page's link", async () => {
    await start("openai", backend(STATUS, { "status.read": () => { throw new Error("Papote is stopping"); } }));
    expect(errors()).toBe("Could not read the OpenAI provider's state: Papote is stopping.");
    expect(hrefs()).toContain("https://status.openai.com");
  });

  it("refuses an answer that is not a status", async () => {
    await start("openai", backend({ provider: "openai" }));
    expect(errors()).toContain("the plugin's backend answered something else");
  });

  it("draws again when the locale changes, prices in the locale's way", async () => {
    await start("openai", backend());
    const before = shell.records.length;
    shell.init("shell.tab", {}, "regular", "fr-FR");
    await shell.settle();
    expect(shell.records.length).toBeGreaterThan(before);
    expect(shell.refused).toEqual([]);
    expect(shell.textOf(shell.one("ui-page-meta"))).toMatch(/^Updated \d\d:\d\d$/);
    expect(rowsOf("Models")[0]).toMatch(/0,50\s\$US/);
  });
});

describe("the OpenAI panel", () => {
  it("shows the state, the key's place, the model count and the default model", async () => {
    await start("panel", backend(), { columns: 2 });
    const t = shell.text();
    expect(t).toContain("Available");
    expect(t).toContain("Found in OPENAI_API_KEY");
    expect(shell.textOf(shell.one("ui-kv-item", { label: "Models" }))).toBe("3 models");
    expect(shell.textOf(shell.one("ui-kv-item", { label: "Default model" }))).toBe("GPT-5.1");
    expect(shell.one("ui-kv").props.layout).toBe("inline");
    expect(hrefs()).not.toContain("papote:openai");
  });

  it("says where to set a missing key, stacked at one column", async () => {
    await start("panel", backend(NO_KEY), { columns: 1 });
    expect(shell.all("ui-status").map((n) => [shell.textOf(n), n.props.state])).toEqual([["No key found", "warning"]]);
    expect(sentence("Set the key")).toEqual(["Set the key in ", "ui-link", "."]);
    expect(shell.one("ui-kv").props.layout).toBe("stacked");
  });

  it("says a refused key and where to replace it, apart from no key", async () => {
    await start("panel", backend(BAD_KEY), { columns: 1 });
    expect(shell.text()).toContain("Refused by OpenAI: the key in OPENAI_API_KEY");
    expect(shell.text()).not.toContain("Set the key");
    expect(sentence("Replace the refused key")).toEqual(["Replace the refused key in ", "ui-code", ", then start Papote again. New keys: ", "ui-link", "."]);
    await start("panel", backend({ ...BAD_KEY, key: { ...STATUS.key, found: "secret" } }), { columns: 1 });
    expect(sentence("Replace the refused key")).toEqual(["Replace the refused key in ", "ui-link", ". New keys: ", "ui-link", "."]);
    expect(hrefs()).toEqual(expect.arrayContaining(["papote:settings/plugins/plugin/openai", ACCOUNT]));
  });

  it("says nothing of the key when it was found and not refused, nor any price", async () => {
    await start("panel", backend({ ...STATUS, modelsFrom: "built-in", listFailed: "OpenAI answered HTTP 503" }), { columns: 1 });
    expect(shell.text()).not.toMatch(/Set the key|Replace the refused key|\$/);
    expect(shell.text()).toContain("Available");
  });

  it("says None when no tier is mapped, and a failed read", async () => {
    await start("panel", backend({ ...STATUS, tiers: [] }), { columns: 1 });
    expect(shell.textOf(shell.one("ui-kv-item", { label: "Default model" }))).toBe("None");
    await start("panel", backend(STATUS, { "status.read": () => { throw new Error("timed out"); } }), { columns: 1 });
    expect(errors()).toBe("Could not read the OpenAI provider's state: timed out.");
    expect(hrefs()).not.toContain("papote:openai");
  });

  it("draws again when the locale changes, the time in the locale's way", async () => {
    await start("panel", backend(), { columns: 2 });
    expect(shell.text()).toMatch(/Updated \d{1,2}:\d\d( [AP]M)?( |$)/);
    shell.init("dashboard.panel", { columns: 2 }, "regular", "fr-FR");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.text()).toMatch(/Updated \d\d:\d\d( |$)/);
    expect(shell.all("ui-kv")).toHaveLength(1);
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
