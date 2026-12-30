// The tab and the panel against a stand-in shell and backend: what they draw for each place the
// key may come from, a key Mistral refused, the models with and without prices, the tiers, a model
// list that could not be read, a failed read, and Refresh's Detect.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler } from "./fakeShell.ts";
import "./loadViews.ts";

const NOW = Date.now();
/** Where a Mistral account makes its API keys. */
const ACCOUNT = "https://console.mistral.ai/api-keys";

const STATUS = {
  provider: "mistral", label: "Mistral", state: "available", detail: "Key from MISTRAL_API_KEY · 3 models listed", problem: null, isDefault: false,
  key: { found: "env", variable: "MISTRAL_API_KEY", secret: "apiKey" },
  models: [
    { id: "mistral-large-latest", label: "Mistral Large", price: { input: 0.5, output: 1.5 } },
    { id: "mistral-medium-latest", label: "Mistral Medium", price: { input: 0.4, output: 2 } },
    { id: "codestral-latest", label: "codestral-latest", price: null },
  ],
  modelsFrom: "api", listFailed: null,
  tiers: [
    { tier: "fast", model: null, saved: null, suggested: "mistral-small-latest", standsIn: "balanced" },
    { tier: "balanced", model: "mistral-medium-latest", saved: null, suggested: "mistral-medium-latest", standsIn: null },
    { tier: "best", model: "mistral-large-latest", saved: "mistral-large-latest", suggested: "mistral-large-latest", standsIn: null },
  ],
  detectedAt: NOW - 120_000,
};
type Status = typeof STATUS;
const NO_KEY: Status = {
  ...STATUS, state: "not-configured", problem: "no-key" as unknown as null,
  detail: "No Mistral API key: set MISTRAL_API_KEY or the Mistral plugin's API key", key: { ...STATUS.key, found: "none" },
  models: STATUS.models.slice(0, 2), modelsFrom: "built-in",
};
const BAD_KEY: Status = {
  ...STATUS, state: "not-configured", problem: "bad-key" as unknown as null,
  detail: "MISTRAL_API_KEY is set, but Mistral refused the key: authentication failed: Unauthorized",
  modelsFrom: "built-in",
};

function backend(status: unknown = STATUS, over: Record<string, Handler> = {}): Record<string, Handler> {
  return { "status.read": () => ({ status }), ...over };
}

let shell: FakeShell;

async function start(view: "mistral" | "panel", handlers: Record<string, Handler>, context: Record<string, unknown> = {}) {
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

describe("the Mistral tab", () => {
  it("draws the provider, the key's place, the models and the tiers", async () => {
    await start("mistral", backend());
    const t = shell.text();
    expect(t).toContain("Available");
    expect(t).toContain("Not the default provider");
    expect(t).toContain("Key from MISTRAL_API_KEY · 3 models listed");
    expect(t).toContain("Found in MISTRAL_API_KEY");
    expect(sentence("The environment variable")).toEqual(["The environment variable ", "ui-code", " holds it; it comes before the key in ", "ui-link", "."]);
    expect(t).toContain("3 models, as Mistral's API listed them at the last detection.");
    expect(t).toContain("Mistral Large");
    expect(t).not.toContain("Papote knows no");
    expect(shell.textOf(shell.one("ui-page-meta"))).toMatch(/^Updated \d{1,2}:\d\d( [AP]M)?$/);
    expect(shell.all("ui-heading").map((h) => shell.textOf(h))).toEqual(["Provider", "API key", "Models", "Tiers", "Service status"]);
    // The models have the whole width: only the first and the last pair share a row.
    expect(shell.all("ui-grid").some((g) => [...shell.walk(g.id)].some((n) => n.tag === "ui-table" && n.props.label === "Models"))).toBe(false);
    expect(t).not.toMatch(/[{}]/);
  });

  it("lists each model with its price in US dollars per million tokens, Not known without one", async () => {
    await start("mistral", backend());
    expect(shell.one("ui-table", { label: "Models" }).props.columns).toEqual([
      { label: "Model" }, { label: "Id" }, { label: "Input", align: "end" }, { label: "Output", align: "end" },
    ]);
    expect(rowsOf("Models")).toEqual([
      "Mistral Large mistral-large-latest $0.50 $1.50",
      "Mistral Medium mistral-medium-latest $0.40 $2.00",
      "codestral-latest codestral-latest Not known Not known",
    ]);
    expect(shell.text()).toContain("Prices in US dollars per million tokens, input and output");
  });

  it("shows no price for a model whose price is null", async () => {
    await start("mistral", backend({ ...STATUS, models: STATUS.models.map((m) => ({ ...m, price: null })) }));
    expect(rowsOf("Models")[0]).toBe("Mistral Large mistral-large-latest Not known Not known");
    expect(shell.text()).not.toContain("$");
  });

  it("draws each tier: unmapped with the tier in its place, Papote's default, the person's choice", async () => {
    await start("mistral", backend());
    const tiers = shell.one("ui-table", { label: "Tiers" });
    const rows = tiers.children.map((id) => shell.textOf(shell.nodes.get(id)!));
    expect(rows).toEqual([
      "Fast Not mapped: Balanced runs in its place Papote's default",
      "Balanced Mistral Medium Papote's default",
      "Best Mistral Large You",
    ]);
  });

  it("says a choice no longer offered", async () => {
    const tiers = STATUS.tiers.map((r) => (r.tier === "best" ? { ...r, saved: "mistral-huge", model: "mistral-large-latest" } : r));
    await start("mistral", backend({ ...STATUS, tiers }));
    expect(shell.text()).toContain("Your choice mistral-huge is not offered");
  });

  it("says where to set a missing key: the variable or the plugin's settings", async () => {
    await start("mistral", backend(NO_KEY));
    const t = shell.text();
    // One fact, one badge: "No key found" on the provider, never in the danger tone, and the backend's sentence left out.
    expect(shell.all("ui-status").map((n) => [shell.textOf(n), n.props.state])).toEqual([["No key found", "warning"], ["Not the default provider", "idle"]]);
    expect(t).not.toContain("No Mistral API key: set");
    expect(shell.one("ui-empty").props).toEqual({ title: "No Mistral API key yet", icon: "key-round", compact: true });
    // The one sentence ends with the page where a key is made.
    expect(sentence("Set ")).toEqual(["Set ", "ui-code", " before starting Papote, or type the key in ", "ui-link", ", then press Refresh. Get a key in ", "ui-link", "."]);
    expect(shell.all("ui-text", { tone: "danger" })).toEqual([]);
    expect([...shell.walk(shell.one("ui-empty").id)].filter((n) => n.tag === "ui-link").map((l) => l.props.href)).toEqual(["papote:settings/plugins/plugin/mistral", ACCOUNT]);
    expect(t).toContain("2 models, from Papote's built-in list");
    expect(t).not.toMatch(/[{}]/);
  });

  it("says a key from the secret store, and a locked store", async () => {
    await start("mistral", backend({ ...STATUS, key: { ...STATUS.key, found: "secret" } }));
    expect(shell.text()).toContain("Found in Papote's secret store");
    await start("mistral", backend({ ...NO_KEY, key: { ...STATUS.key, found: "locked" } }));
    expect(shell.text()).toContain("Secret store locked");
    expect(shell.text()).toContain("Papote's secret store is locked");
  });

  it("says a key Mistral refused apart from no key: where it was found and where to replace it", async () => {
    await start("mistral", backend(BAD_KEY));
    const t = shell.text();
    expect(t).toContain("Not set up");
    expect(t).toContain("MISTRAL_API_KEY is set, but Mistral refused the key: authentication failed: Unauthorized.");
    expect(t).toContain("Refused by Mistral: the key in MISTRAL_API_KEY");
    expect(t).not.toContain("No key found");
    expect(t).not.toContain("Found in");
    expect(shell.find("ui-status", (n) => shell.textOf(n).startsWith("Refused")).props).toEqual({ state: "failed", icon: "key-round" });
    expect(sentence("Mistral refused the key in")).toEqual([
      "Mistral refused the key in ", "ui-code", ". Put a working key in ", "ui-code", ", then start Papote again; or remove ", "ui-code",
      " and type the key in ", "ui-link", ".",
    ]);
    expect(sentence("Make a new key")).toEqual(["Make a new key in ", "ui-link", "."]);
    expect(hrefs()).toEqual(expect.arrayContaining(["papote:settings/plugins/plugin/mistral", ACCOUNT]));
    expect(t).not.toMatch(/[{}]/);
  });

  it("says a refused key from the secret store: replace it in the plugin's settings", async () => {
    await start("mistral", backend({ ...BAD_KEY, key: { ...STATUS.key, found: "secret" } }));
    expect(shell.text()).toContain("Refused by Mistral: the key in Papote's secret store");
    expect(sentence("Mistral refused the key typed")).toEqual(["Mistral refused the key typed in ", "ui-link", ". Type a working one there, then press Refresh."]);
  });

  it("says why the model list could not be read, the provider still available on the built-in list", async () => {
    await start("mistral", backend({ ...STATUS, modelsFrom: "built-in", listFailed: "the request timed out" }));
    const t = shell.text();
    expect(t).toContain("Available");
    expect(t).toContain("Found in MISTRAL_API_KEY");
    expect(t).toContain("3 models, from Papote's built-in list.");
    expect(t).not.toContain("Mistral's API was not asked");
    expect(t).toContain("Mistral's model list could not be read: the request timed out. Papote's built-in list is shown.");
    expect(rowsOf("Models")[0]).toBe("Mistral Large mistral-large-latest $0.50 $1.50");
  });

  it("links to Mistral's status page and to Settings › Agents & models › Providers", async () => {
    await start("mistral", backend());
    expect(shell.byText("ui-link", "status.mistral.ai").props.href).toBe("https://status.mistral.ai");
    expect(shell.all("ui-link").filter((l) => shell.textOf(l) === "Settings › Agents & models › Providers").map((l) => l.props.href))
      .toEqual(["papote:settings/agents/providers", "papote:settings/agents/providers"]);
    expect(shell.all("ui-frame")).toHaveLength(0);
  });

  it("detects again on Refresh, once while it runs, and enables it again after", async () => {
    await start("mistral", backend());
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
    await start("mistral", backend(STATUS, { "status.read": () => { throw new Error("Papote is stopping"); } }));
    expect(errors()).toBe("Could not read the Mistral provider's state: Papote is stopping.");
    expect(hrefs()).toContain("https://status.mistral.ai");
  });

  it("says where to allow a host the sandbox refused, with no toast until the person asks again", async () => {
    let refusal = "refused by the Papote sandbox: https://api.mistral.ai:443 is not in the plugin's network grant";
    await start("mistral", backend(STATUS, { "status.read": () => { throw new Error(refusal); } }));
    expect(errors()).toBe("");
    expect(sentence("Mistral is not allowed")).toEqual(["Mistral is not allowed to reach api.mistral.ai. To allow it, press Grant again beside it under What it may touch in ", "ui-link", "."]);
    expect(shell.byText("ui-link", "Settings › Plugins › Mistral")).toBeTruthy();
    expect(hrefs()).toContain("papote:settings/plugins/plugin/mistral#plugin-grants");
    shell.event(shell.byText("ui-button", "Retry"), "press");
    await shell.settle();
    expect(errors()).toContain("is not in the plugin's network grant");
    refusal = "refused by the Papote sandbox: blocked by the person: network:https://api.mistral.ai";
    shell.event(shell.byText("ui-button", "Retry"), "press");
    await shell.settle();
    expect(shell.text()).toContain("Mistral is blocked from reaching api.mistral.ai. To allow it, press Unblock beside it, then Grant again");
  });

  it("refuses an answer that is not a status", async () => {
    await start("mistral", backend({ provider: "mistral" }));
    expect(errors()).toContain("the plugin's backend answered something else");
  });

  it("draws again when the locale changes, prices in the locale's way", async () => {
    await start("mistral", backend());
    const before = shell.records.length;
    shell.init("shell.tab", {}, "regular", "fr-FR");
    await shell.settle();
    expect(shell.records.length).toBeGreaterThan(before);
    expect(shell.refused).toEqual([]);
    expect(shell.textOf(shell.one("ui-page-meta"))).toMatch(/^Updated \d\d:\d\d$/);
    expect(rowsOf("Models")[0]).toMatch(/0,50\s\$US/);
  });
});

describe("the Mistral panel", () => {
  it("shows the state, the key's place, the model count and the default model", async () => {
    await start("panel", backend(), { columns: 2 });
    const t = shell.text();
    expect(t).toContain("Available");
    expect(t).toContain("Found in MISTRAL_API_KEY");
    expect(shell.textOf(shell.one("ui-kv-item", { label: "Models" }))).toBe("3 models");
    expect(shell.textOf(shell.one("ui-kv-item", { label: "Default model" }))).toBe("Mistral Medium");
    expect(shell.one("ui-kv").props.layout).toBe("inline");
    expect(hrefs()).not.toContain("papote:mistral");
  });

  it("says where to set a missing key, stacked at one column", async () => {
    await start("panel", backend(NO_KEY), { columns: 1 });
    expect(shell.all("ui-status").map((n) => [shell.textOf(n), n.props.state])).toEqual([["No key found", "warning"]]);
    expect(sentence("Set the key")).toEqual(["Set the key in ", "ui-link", "."]);
    expect(shell.one("ui-kv").props.layout).toBe("stacked");
  });

  it("says a refused key and where to replace it, apart from no key", async () => {
    await start("panel", backend(BAD_KEY), { columns: 1 });
    expect(shell.text()).toContain("Refused by Mistral: the key in MISTRAL_API_KEY");
    expect(shell.text()).not.toContain("Set the key");
    expect(sentence("Replace the refused key")).toEqual(["Replace the refused key in ", "ui-code", ", then start Papote again. New keys: ", "ui-link", "."]);
    await start("panel", backend({ ...BAD_KEY, key: { ...STATUS.key, found: "secret" } }), { columns: 1 });
    expect(sentence("Replace the refused key")).toEqual(["Replace the refused key in ", "ui-link", ". New keys: ", "ui-link", "."]);
    expect(hrefs()).toEqual(expect.arrayContaining(["papote:settings/plugins/plugin/mistral", ACCOUNT]));
  });

  it("says nothing of the key when it was found and not refused, nor any price", async () => {
    await start("panel", backend({ ...STATUS, modelsFrom: "built-in", listFailed: "Mistral answered HTTP 503" }), { columns: 1 });
    expect(shell.text()).not.toMatch(/Set the key|Replace the refused key|\$/);
    expect(shell.text()).toContain("Available");
  });

  it("says None when no tier is mapped, and a failed read", async () => {
    await start("panel", backend({ ...STATUS, tiers: [] }), { columns: 1 });
    expect(shell.textOf(shell.one("ui-kv-item", { label: "Default model" }))).toBe("None");
    await start("panel", backend(STATUS, { "status.read": () => { throw new Error("timed out"); } }), { columns: 1 });
    expect(errors()).toBe("Could not read the Mistral provider's state: timed out.");
    expect(hrefs()).not.toContain("papote:mistral");
  });

  it("says where to allow a host the sandbox refused, muted and with no toast", async () => {
    const refusal = "refused by the Papote sandbox: https://api.mistral.ai:443 is not in the plugin's network grant";
    await start("panel", backend(STATUS, { "status.read": () => { throw new Error(refusal); } }), { columns: 1 });
    expect(errors()).toBe("");
    expect(shell.find("ui-text", (n) => shell.textOf(n).startsWith("Mistral is not allowed")).props).toEqual({ emphasis: "low", size: "small" });
    expect(hrefs()).toContain("papote:settings/plugins/plugin/mistral#plugin-grants");
    expect(shell.byText("ui-button", "Retry")).toBeTruthy();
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
