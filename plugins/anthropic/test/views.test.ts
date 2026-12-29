// The tab and the panel against a stand-in shell and backend: what they draw for each state of the
// key, a failed source leaving the other drawn, and the key's value never drawn.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler } from "./fakeShell.ts";

const NOW = Date.now();
const RESET = new Date(NOW + 12_000).toISOString();

const LIMITS = [
  { kind: "requests", limit: 4000, remaining: 3999, reset: RESET },
  { kind: "input-tokens", limit: 2_000_000, remaining: 100_000, reset: RESET },
  { kind: "output-tokens", limit: null, remaining: null, reset: null },
];
const OK = {
  apiKey: "stored", state: "configured", httpStatus: 200, problem: null,
  models: [{ id: "claude-opus-5-5", name: "Claude Opus 5.5", createdAt: null }, { id: "claude-haiku-5", name: "Claude Haiku 5", createdAt: null }],
  modelsMore: true, limits: LIMITS, readAt: NOW,
};
const MISSING = { ...OK, apiKey: "missing", state: "notConfigured", httpStatus: null, models: null, modelsMore: false, limits: [] };
const REJECTED = { ...OK, state: "rejected", httpStatus: 401, problem: "invalid x-api-key", models: null, modelsMore: false, limits: [] };
const LOCKED = { ...MISSING, apiKey: "locked", state: "locked" };
const ENV = { ...MISSING, apiKey: "env", state: "environment" };
const UNKNOWN = { ...MISSING, apiKey: "unknown" };

const STATUS = (api: { name: string; status: string }[], indicator = "none") => ({
  readAt: NOW,
  status: { indicator, description: indicator === "none" ? "All Systems Operational" : "Partially Degraded Service", url: "https://status.claude.com", updatedAt: null, api,
    incidents: indicator === "none" ? [] : [{ name: "Elevated API errors", status: "identified", impact: "minor", url: "https://stspg.io/x", updatedAt: null, latestUpdate: "A fix is going out." }] },
});
const ALL_OK = STATUS([{ name: "Claude API (api.anthropic.com)", status: "operational" }]);
const DEGRADED = STATUS([{ name: "Claude API (api.anthropic.com)", status: "degraded_performance" }], "minor");

function backend(over: Record<string, Handler> = {}): Record<string, Handler> {
  return { "api.read": () => OK, "status.read": () => ALL_OK, ...over };
}

let shell: FakeShell;

/** Starts a view and leaves its reads under way. */
async function begin(view: "anthropic" | "panel", handlers: Record<string, Handler>, context: Record<string, unknown> = {}) {
  shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import(`../views/${view}.ts`);
  shell.init(view === "panel" ? "dashboard.panel" : "shell.tab", context);
}

async function start(view: "anthropic" | "panel", handlers: Record<string, Handler>, context: Record<string, unknown> = {}) {
  await begin(view, handlers, context);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** What a view says it is reading while its two reads are held, then lets them answer. */
async function readingOf(view: "anthropic" | "panel"): Promise<unknown[]> {
  let answer: () => void = () => undefined;
  const gate = new Promise<void>((done) => { answer = done; });
  await begin(view, backend({ "api.read": () => gate.then(() => OK), "status.read": () => gate.then(() => ALL_OK) }), { columns: 1 });
  const titles = await vi.waitFor(() => { const all = shell.all("ui-spinner").map((n) => n.props.label); expect(all).not.toEqual([]); return all; });
  answer();
  await shell.settle();
  expect(shell.all("ui-spinner")).toEqual([]);
  return titles;
}

// Loads the views once before any test's time limit starts: the first import also compiles every
// module a view imports, which on a loaded Windows runner took long enough to time the first test out.
{
  const warm = new FakeShell(backend());
  warm.install();
  await Promise.all([import("../views/anthropic.ts"), import("../views/panel.ts")]);
  await warm.settle();
}

const errors = (): string => [...shell.all("ui-error-state").map((n) => String(n.props.title)), ...shell.sent("toast").filter((m) => m.tone === "danger").map((m) => String(m.text))].join("\n");
const failing = (message: string): Handler => () => { throw new Error(message); };

afterEach(() => vi.clearAllTimers());

describe("the Anthropic API tab", () => {
  it("draws the state, the key's place, the limits, the models and the API's status", async () => {
    await start("anthropic", backend());
    const t = shell.text();
    expect(t).toContain("Configured");
    expect(shell.textOf(shell.one("ui-kv-item", { label: "Key used" }))).toBe("Saved in Papote");
    expect(shell.all("ui-meter").map((m) => `${String(m.props.label)} ${String(m.props.text)}`)).toEqual([
      "Requests per minute 3,999 of 4,000 left",
      "Input tokens per minute 100,000 of 2,000,000 left",
    ]);
    expect(shell.one("ui-meter", { label: "Input tokens per minute" }).props.tone).toBe("danger");
    expect(t).toContain("Output tokens per minute");
    expect(shell.textOf(shell.one("ui-kv-item", { label: "Claude Opus 5.5" }))).toBe("claude-opus-5-5");
    expect(t).toContain("The API has more models than are listed here.");
    expect(t).toContain("All systems operational");
    expect(t).toContain("No open incident on the API.");
    expect(shell.all("ui-heading").map((h) => shell.textOf(h))).toEqual(["Provider", "Rate limits", "Models", "Service status"]);
  });

  it("heads the page with one Refresh and one time, \"Updated\" with no seconds", async () => {
    await start("anthropic", backend());
    expect(shell.one("ui-page-toolbar").props.items).toEqual([{ key: "refresh", label: "Refresh", icon: "refresh-cw" }]);
    expect(shell.textOf(shell.one("ui-page-meta"))).toMatch(/^Updated \d{1,2}:\d{2}( [AP]M)?$/);
  });

  it("names what is read while each card loads", async () => {
    const api = "Reading the Anthropic API…";
    expect(await readingOf("anthropic")).toEqual([api, api, api, "Reading the API's status…"]);
  });

  it("says a key from ANTHROPIC_API_KEY is there, and that the models and limits need it saved", async () => {
    await start("anthropic", backend({ "api.read": () => ENV }));
    const t = shell.text();
    expect(t).toContain("Key from ANTHROPIC_API_KEY");
    expect(t).not.toContain("Not set up");
    expect(shell.textOf(shell.one("ui-kv-item", { label: "Key used" }))).toBe("ANTHROPIC_API_KEY");
    expect(t).toContain("The models and rate limits need the key saved in Papote's secret store");
    expect(t).toContain("Shown only for a key saved in Papote's secret store: this plugin cannot send the key from ANTHROPIC_API_KEY.");
    expect(errors()).toBe("");
    expect(shell.all("ui-meter")).toHaveLength(0);
    expect(shell.all("ui-link").some((l) => l.props.href === "papote:settings/plugins/anthropic")).toBe(true);
    expect(t).not.toMatch(/[{}]/);
  });

  it("says when the core could not tell where the key is", async () => {
    await start("anthropic", backend({ "api.read": () => UNKNOWN }));
    expect(shell.all("ui-kv-item", { label: "Key used" })).toHaveLength(0);
    expect(shell.text()).toContain("Papote could not say where its key is");
  });

  it("says no key is found, in the one pill every key-based provider shows, links to where it goes, and draws no limit nor model", async () => {
    await start("anthropic", backend({ "api.read": () => MISSING }));
    const t = shell.text();
    expect(shell.byText("ui-status", "No key found").props).toEqual({ state: "warning", icon: "key-round" });
    // One fact, one badge: no "Key used: None" beside it.
    expect(shell.all("ui-kv-item", { label: "Key used" })).toHaveLength(0);
    expect(t).toContain("ANTHROPIC_API_KEY is not set");
    expect(shell.all("ui-link").map((l) => l.props.href)).toEqual(expect.arrayContaining(["papote:settings/plugins/anthropic", "papote:settings/agents/providers"]));
    expect(shell.all("ui-meter")).toHaveLength(0);
    expect(t).toContain("Shown once a key saved in Papote is accepted.");
    expect(t).not.toMatch(/[{}]/);
  });

  it("says the key was refused, in danger, with the API's words, and a locked store", async () => {
    await start("anthropic", backend({ "api.read": () => REJECTED }));
    expect(shell.byText("ui-status", "Key refused").props.state).toBe("failed");
    expect(shell.byText("ui-status", "Saved in Papote").props.state).toBe("failed");
    expect(shell.text()).toContain("The API refused the key saved in Papote: invalid x-api-key.");
    await start("anthropic", backend({ "api.read": () => LOCKED }));
    expect(shell.text()).toContain("Secret store locked");
    expect(shell.all("ui-kv-item", { label: "Key used" })).toHaveLength(0);
    expect(shell.all("ui-link").some((l) => l.props.href === "papote:settings/security/secrets")).toBe(true);
  });

  it("says once that the API failed, keeps the API's status, and keeps the API when the status page fails", async () => {
    await start("anthropic", backend({ "api.read": failing("refused by the Papote sandbox: api.anthropic.com") }));
    expect(errors()).toBe("Could not reach the Anthropic API: refused by the Papote sandbox: api.anthropic.com.");
    // The cards that need the read say when they show, in a muted line each.
    expect(shell.all("ui-text", { size: "small", emphasis: "low" }).filter((n) => shell.textOf(n) === "Shown once the Anthropic API can be reached.")).toHaveLength(2);
    expect(shell.text()).toContain("All systems operational");
    await start("anthropic", backend({ "status.read": failing("timed out") }));
    expect(errors()).toBe("Could not read the API's status: timed out.");
    expect(shell.text()).toContain("Configured");
  });

  it("lists the API's incidents", async () => {
    await start("anthropic", backend({ "status.read": () => DEGRADED }));
    const t = shell.text();
    expect(t).toContain("Degraded performance");
    expect(t).toContain("Elevated API errors");
    expect(t).toContain("A fix is going out.");
  });

  it("reads both again, fresh, on Refresh, and the API at once when the key changes", async () => {
    await start("anthropic", backend());
    shell.event(shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "api.read").map((c) => c.args)).toEqual([{}, { fresh: true }]);
    expect(shell.calls.filter((c) => c.handler === "status.read").map((c) => c.args)).toEqual([{}, { fresh: true }]);
    shell.viewEvent("key", { set: false });
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "api.read")).toHaveLength(3);
  });

  it("never draws a key's value", async () => {
    const leaky = { ...OK, key: { value: "sk-ant-leak" }, problem: "sk-ant-leak?" };
    await start("anthropic", backend({ "api.read": () => ({ ...leaky, state: "configured" }) }));
    expect(shell.text()).not.toContain("sk-ant");
  });
});

describe("the Anthropic API panel", () => {
  it("at one column: the state, the key, the API's status and the limits left", async () => {
    await start("panel", backend({ "status.read": () => DEGRADED }), { columns: 1 });
    const t = shell.text();
    expect(t).toContain("Configured");
    expect(t).toContain("Key: Saved in Papote");
    expect(t).toContain("Degraded performance");
    expect(shell.all("ui-meter")).toHaveLength(2);
    expect(shell.all("ui-grid")).toHaveLength(0);
    // The tab is hidden until the person turns it on: the panel links to none, only to the status page, and its details stay there.
    expect(shell.all("ui-link").map((l) => shell.textOf(l))).toEqual(["status.claude.com"]);
    expect(t).not.toContain("claude-opus-5-5");
  });

  it("at two columns: the limits beside the state", async () => {
    await start("panel", backend(), { columns: 2 });
    expect(shell.one("ui-grid").props).toMatchObject({ columns: 2, fold: false });
  });

  it("heads the API's status as every provider panel heads its services: the heading, the pill, the status page linked", async () => {
    await start("panel", backend({ "api.read": () => MISSING, "status.read": () => DEGRADED }), { columns: 1 });
    // The default level: the Dashboard's slot puts it under the panel's h3 title.
    expect(shell.all("ui-heading").map((h) => `${String(h.props.level ?? "default")} ${shell.textOf(h)}`)).toEqual(["default API status"]);
    const badge = shell.byText("ui-status", "Degraded performance");
    const column = shell.find("ui-stack", (n) => n.children.includes(shell.byText("ui-heading", "API status").id));
    expect([...shell.walk(column.id)]).toContain(badge);
    expect(shell.byText("ui-link", "status.claude.com").props).toEqual({ href: expect.stringMatching(/^https:\/\/status\.claude\.com/) });
  });

  it("says the API's status not loaded, muted with Retry, and no error state", async () => {
    await start("panel", backend({ "status.read": failing("timed out") }), { columns: 1 });
    expect(errors()).toBe("Could not read the API's status: timed out.");
    expect(shell.byText("ui-text", "API status not loaded").props).toEqual({ emphasis: "low", size: "small" });
    expect(shell.all("ui-error-state")).toEqual([]);
  });

  it("names the rate limits in the sentence that stands in their place, at any width", async () => {
    for (const columns of [1, 2]) {
      await start("panel", backend({ "api.read": () => MISSING }), { columns });
      expect(shell.text()).toContain("Rate limits show once the API accepts a key saved in Papote.");
      expect(shell.text()).not.toContain("Shown once");
      await start("panel", backend({ "api.read": () => ENV }), { columns });
      expect(shell.text()).toContain("Rate limits show only for a key saved in Papote's secret store: this plugin cannot send the key from ANTHROPIC_API_KEY.");
      expect(shell.text()).not.toContain("Shown only");
    }
    await start("panel", backend({ "api.read": () => REJECTED }), { columns: 1 });
    expect(shell.text()).toContain("Rate limits show once the API accepts a key saved in Papote.");
  });

  it("says where to set the key when none is found, as a warning, and not when one is", async () => {
    const pointer = () => shell.all("ui-text").filter((n) => shell.textOf(n).startsWith("Set the key in"));
    for (const read of [MISSING, UNKNOWN]) {
      await start("panel", backend({ "api.read": () => read }), { columns: 1 });
      expect(shell.byText("ui-status", "No key found").props).toEqual({ state: "warning", icon: "key-round" });
      const [line] = pointer();
      expect(pointer()).toHaveLength(1);
      expect(line?.props).toEqual({ size: "small" });
      expect(line?.children.map((id) => shell.nodes.get(id)!).map((n) => (n.kind === "text" ? n.data : n.tag))).toEqual(["Set the key in ", "ui-link", "."]);
      const link = shell.byText("ui-link", "the Anthropic API plugin's settings");
      expect(line?.children).toContain(link.id);
      expect(link.props.href).toBe("papote:settings/plugins/anthropic");
    }
    for (const read of [OK, ENV, LOCKED, REJECTED]) {
      await start("panel", backend({ "api.read": () => read }), { columns: 2 });
      expect(pointer()).toHaveLength(0);
    }
  });

  it("says where the key is only when it is somewhere, and keeps the status when the API fails", async () => {
    for (const read of [MISSING, UNKNOWN, LOCKED]) {
      await start("panel", backend({ "api.read": () => read }), { columns: 1 });
      expect(shell.text()).not.toContain("Key:");
    }
    await start("panel", backend({ "api.read": () => ENV }), { columns: 1 });
    expect(shell.text()).toContain("Key from ANTHROPIC_API_KEY");
    expect(shell.text()).toContain("Key: ANTHROPIC_API_KEY");
    expect(errors()).toBe("");
    await start("panel", backend({ "api.read": failing("offline") }), { columns: 1 });
    expect(errors()).toContain("Could not reach the Anthropic API: offline");
    expect(shell.text()).toContain("All systems operational");
    expect(shell.byText("ui-text", "Provider state not loaded").props).toEqual({ emphasis: "low", size: "small" });
    expect(shell.all("ui-error-state")).toEqual([]);
  });

  it("names what is read while it loads, once", async () => {
    expect(await readingOf("panel")).toEqual(["Reading the Anthropic API…"]);
  });

  it("redraws when the dashboard gives it another width", async () => {
    await start("panel", backend(), { columns: 1 });
    shell.context({ columns: 2 });
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.all("ui-grid")).toHaveLength(1);
  });
});
