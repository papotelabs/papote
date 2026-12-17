// The tab and the panel against a stand-in shell and backend: what they draw in each state, the
// provider's part when Papote lists no OpenAI provider, and a failed source leaving the other drawn.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler } from "./fakeShell.ts";

const NOW = Date.now();

const ROW = {
  id: "openai", label: "OpenAI", state: "available", detail: "Key from OPENAI_API_KEY", problem: null,
  models: [{ id: "gpt-5.2", label: "GPT-5.2" }, { id: "gpt-5-mini", label: "gpt-5-mini" }],
  key: { variable: "OPENAI_API_KEY", variableSet: true, saved: null },
};
const SERVED = { provider: ROW };
const ABSENT = { provider: null };
const STATUS = (components: { name: string; status: string }[], indicator = "none", description = "All Systems Operational") => ({
  readAt: NOW, status: { indicator, description, url: "https://status.openai.com", updatedAt: new Date(NOW).toISOString(), components,
    incidents: indicator === "none" ? [] : [{ name: "Elevated errors on Responses", status: "identified", impact: "minor", url: "https://status.openai.com/incidents/x", updatedAt: null, latestUpdate: "A fix is going out." }] },
});
const ALL_OK = STATUS([{ name: "APIs", status: "operational" }, { name: "ChatGPT", status: "operational" }]);
const DEGRADED = STATUS([{ name: "APIs", status: "operational" }, { name: "ChatGPT", status: "degraded_performance" }], "minor", "Partially Degraded Service");

function backend(over: Record<string, Handler> = {}): Record<string, Handler> {
  return {
    "provider.inspect": () => SERVED,
    "status.read": () => ALL_OK,
    "settings.read": () => ({ refreshMinutes: 5 }),
    ...over,
  };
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

/** The titles of the error states drawn, one per line. */
const errors = (): string => shell.all("ui-error-state").map((n) => String(n.props.title)).join("\n");
const failing = (message: string): Handler => () => { throw new Error(message); };
const kv = (label: string) => shell.textOf(shell.one("ui-kv-item", { label }));

/** The pieces of the `ui-text` whose text starts with `start`: its texts, and its elements by tag. */
function sentence(start: string): string[] {
  const text = shell.find("ui-text", (n) => shell.textOf(n).startsWith(start));
  return text.children.map((id) => shell.nodes.get(id)!).map((n) => (n.kind === "text" ? n.data : n.tag));
}

afterEach(() => vi.clearAllTimers());

describe("the OpenAI tab", () => {
  it("draws the provider, where its key comes from and its models", async () => {
    await start("openai", backend());
    expect(shell.text()).not.toContain("Not available yet");
    expect(shell.text()).toContain("Available");
    expect(kv("API key")).toBe("Set, from the environment variable OPENAI_API_KEY");
    expect(kv("Found")).toBe("Key from OPENAI_API_KEY");
    expect(shell.text()).toContain("GPT-5.2");
    expect(shell.all("ui-code").map((c) => shell.textOf(c))).toEqual(["gpt-5.2"]);
    expect(shell.all("ui-empty")).toHaveLength(0);
  });

  it("says what to do with no key, or a locked store", async () => {
    const noKey = { ...ROW, state: "not-configured", problem: "no-key", models: [], key: { variable: "OPENAI_API_KEY", variableSet: false, saved: false } };
    await start("openai", backend({ "provider.inspect": () => ({ provider: noKey }) }));
    expect(shell.text()).toContain("No API key");
    expect(kv("API key")).toBe("Not set");
    expect(sentence("Set the environment variable")).toEqual(["Set the environment variable ", "ui-code", ", or save a key in ", "ui-link", ", then look again."]);
    expect(shell.all("ui-code").map((c) => shell.textOf(c))).toEqual(["OPENAI_API_KEY"]);
    expect(shell.text()).toContain("The provider offers no model yet.");

    const locked = { ...noKey, problem: "key-locked", key: { ...noKey.key, saved: null } };
    await start("openai", backend({ "provider.inspect": () => ({ provider: locked }) }));
    expect(kv("API key")).toBe("Unknown: the secret store is locked");
    expect(shell.text()).toContain("Unlock the secret store");
  });

  it("says when Papote lists no OpenAI provider, with no empty models part", async () => {
    await start("openai", backend({ "provider.inspect": () => ABSENT }));
    const t = shell.text();
    expect(t).toContain("Not listed");
    expect(t).toContain("Papote lists no OpenAI provider, so there is no key or model to show.");
    expect(shell.all("ui-link").some((l) => l.props.href === "papote:settings/providers")).toBe(true);
    expect(t).toContain("The provider offers no model yet.");
    expect(t).not.toMatch(/[{}]/);
    expect(t).toContain("APIs Operational");
  });

  it("keeps the service status when the provider fails, and the provider when the status page fails", async () => {
    await start("openai", backend({ "provider.inspect": failing("Papote is stopping") }));
    expect(errors()).toContain("Could not read the OpenAI provider's state: Papote is stopping");
    expect(shell.text()).toContain("ChatGPT Operational");

    await start("openai", backend({ "provider.inspect": () => SERVED, "status.read": failing("refused by the Papote sandbox: status.openai.com") }));
    expect(errors()).toBe("Could not read OpenAI's status: refused by the Papote sandbox: status.openai.com.");
    expect(shell.text()).toContain("GPT-5.2");
  });

  it("looks again through Papote, then enables Look again", async () => {
    await start("openai", backend({ "provider.inspect": () => ABSENT }));
    const look = shell.all("ui-button").find((b) => shell.textOf(b) === "Look again")!;
    shell.event(look, "press");
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "provider.inspect").map((c) => c.args)).toEqual([{}, { refresh: true }]);
    expect(look.props.disabled).toBeNull();
  });

  it("heads the page and asks the status page fresh on Refresh", async () => {
    await start("openai", backend());
    expect(shell.one("ui-page-header").props).toMatchObject({ title: "OpenAI", icon: "hexagon" });
    expect(shell.textOf(shell.one("ui-page-meta"))).toMatch(/^Status read at /);
    expect(shell.all("ui-heading").map((h) => shell.textOf(h))).toEqual(["OpenAI provider", "Models", "Service status"]);
    shell.event(shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "status.read").map((c) => c.args)).toEqual([{}, { fresh: true }]);
  });

  it("lists the open incidents and shows the interval the settings notice gives", async () => {
    await start("openai", backend({ "status.read": () => DEGRADED }));
    const t = shell.text();
    expect(t).toContain("Partially Degraded Service");
    expect(t).toContain("ChatGPT Degraded performance");
    expect(t).toContain("Identified · minor impact");
    expect(t).toContain("A fix is going out.");
    shell.viewEvent("settings", { refreshMinutes: 10 });
    await shell.settle();
    expect(shell.text()).toContain("asked every 10 minutes");
  });

  it("draws again when the locale changes", async () => {
    await start("openai", backend({ "provider.inspect": () => SERVED }));
    const before = shell.records.length;
    shell.init("shell.tab", {}, "regular", "fr-FR");
    await shell.settle();
    expect(shell.records.length).toBeGreaterThan(before);
    expect(shell.refused).toEqual([]);
  });
});

describe("the Status panel", () => {
  it("at one column: the overall line and the provider's badge", async () => {
    await start("panel", backend({ "status.read": () => DEGRADED }), { columns: 1 });
    const t = shell.text();
    expect(t).toContain("Partially Degraded Service");
    expect(t).not.toContain("ChatGPT");
    expect(t).toContain("Available");
    expect(t).not.toContain("API key");
    expect(shell.all("ui-grid")).toHaveLength(0);
    expect(shell.all("ui-link").some((l) => l.props.href === "papote:openai")).toBe(true);
  });

  it("at two columns: only the services that are not operational, and the key's source", async () => {
    await start("panel", backend({ "status.read": () => DEGRADED, "provider.inspect": () => SERVED }), { columns: 2 });
    const t = shell.text();
    expect(t).toContain("ChatGPT Degraded performance");
    expect(t).not.toContain("APIs Operational");
    expect(t).toContain("Elevated errors on Responses");
    expect(t).toContain("API key: Set, from the environment variable OPENAI_API_KEY");
    expect(shell.one("ui-grid").props).toMatchObject({ columns: 2, fold: false });
  });

  it("says all systems operational, and keeps each part when the other fails", async () => {
    await start("panel", backend({ "provider.inspect": failing("stopping") }), { columns: 2 });
    expect(shell.text()).toContain("All systems operational");
    expect(errors()).toContain("Could not read the OpenAI provider's state: stopping");
    await start("panel", backend({ "status.read": failing("timed out"), "provider.inspect": () => SERVED }), { columns: 2 });
    expect(errors()).toBe("Could not read OpenAI's status: timed out.");
    expect(shell.text()).toContain("Available");
  });

  it("redraws when the dashboard gives it another width", async () => {
    await start("panel", backend({ "status.read": () => DEGRADED }), { columns: 1 });
    shell.context({ columns: 2 });
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.text()).toContain("ChatGPT Degraded performance");
  });
});
