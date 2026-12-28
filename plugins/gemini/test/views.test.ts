// The tab and the panel against a stand-in shell and backend: what they draw in each state, no
// secret and no account where it must not be, and a failed source leaving the others drawn.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler } from "./fakeShell.ts";

const NOW = Date.now();

const CLI = { found: true, version: "0.21.0", problem: null, detectedAt: NOW - 60_000 };
const AUTH = { settingsFile: true, selected: "oauth-personal", settingsProblem: null, googleSignIn: true, account: "me@example.com", envFile: null };
const STATUS = (outage: boolean) => ({
  readAt: NOW,
  status: {
    indicator: outage ? "major" : "none",
    url: "https://status.cloud.google.com",
    components: [{ name: "Gemini Code Assist", status: outage ? "outage" : "operational" }, { name: "Vertex Gemini API", status: "operational" }],
    incidents: outage
      ? [{ name: "Elevated errors", status: "outage", impact: "high", url: "https://status.cloud.google.com/incidents/a",
          updatedAt: new Date(NOW).toISOString(), latestUpdate: "A fix is going out.", services: ["Gemini Code Assist"] }]
      : [],
  },
});

function backend(over: Record<string, Handler> = {}): Record<string, Handler> {
  return {
    "cli.inspect": () => ({ cli: CLI }),
    "auth.read": () => ({ auth: AUTH }),
    "status.read": () => STATUS(false),
    "settings.read": () => ({ refreshMinutes: 5 }),
    ...over,
  };
}

let shell: FakeShell;

async function start(view: "gemini" | "panel", handlers: Record<string, Handler>, context: Record<string, unknown> = {}, holdCalls = false) {
  shell = new FakeShell(handlers);
  shell.install();
  if (holdCalls) shell.holdCalls();
  vi.resetModules();
  await import(`../views/${view}.ts`);
  shell.init(view === "panel" ? "dashboard.panel" : "shell.tab", context);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

// Loads the views once before any test's time limit starts: the first import also compiles every
// module a view imports, which on a loaded Windows runner took long enough to time the first test out.
{
  const warm = new FakeShell(backend());
  warm.install();
  await Promise.all([import("../views/gemini.ts"), import("../views/panel.ts")]);
  await warm.settle();
}

const errors = (): string => shell.all("ui-error-state").map((n) => String(n.props.title)).join("\n");
const failing = (message: string): Handler => () => { throw new Error(message); };
const facts = () => shell.all("ui-kv-item").map((n) => `${String(n.props.label)}: ${shell.textOf(n).replace(/\s+/g, " ")}`);

afterEach(() => vi.clearAllTimers());

describe("the Gemini tab", () => {
  it("draws the CLI, the sign-in, no quota and both services", async () => {
    await start("gemini", backend());
    const t = shell.text();
    expect(t).toContain("Found");
    expect(facts()).toEqual([
      "Version: 0.21.0",
      "Program: The path Papote recorded, in this plugin's permissions",
      "Detected: 1 min. ago",
      "Method: Google account",
      "Chosen in: ~/.gemini/settings.json",
      "Google account: me@example.com",
      "Set in ~/.gemini/.env: No such file",
    ]);
    expect(t).toContain("Signed in");
    expect(t).toContain("None reported");
    expect(t).toContain("No open incident");
    expect(t).toContain("Gemini Code Assist Operational");
    expect(t).toContain("asked every 5 minutes");
    expect(shell.all("ui-link").some((l) => l.props.href === "papote:settings/plugins/gemini")).toBe(true);
    expect(shell.all("ui-heading").map((h) => shell.textOf(h))).toEqual(["Gemini CLI", "Sign-in", "Quota", "Service status"]);
    expect(t).not.toMatch(/[{}]/);
  });

  it("names the variables of ~/.gemini/.env and says what it cannot see", async () => {
    await start("gemini", backend({ "auth.read": () => ({ auth: { ...AUTH, selected: "gemini-api-key", account: null, envFile: ["GEMINI_API_KEY", "GOOGLE_CLOUD_PROJECT"] } }) }));
    expect(facts()).toContain("Set in ~/.gemini/.env: GEMINI_API_KEY and GOOGLE_CLOUD_PROJECT");
    expect(facts()).toContain("Method: Gemini API key");
    expect(shell.text()).toContain("environment variables and a project's .env are not visible to this plugin");
  });

  it("says a key it cannot see is not checked, and what to run when nothing is chosen", async () => {
    await start("gemini", backend({ "auth.read": () => ({ auth: { ...AUTH, selected: "vertex-ai", account: null } }) }));
    expect(shell.text()).toContain("Not checked");
    await start("gemini", backend({ "auth.read": () => ({ auth: { ...AUTH, selected: null, googleSignIn: false, account: null } }) }));
    expect(shell.text()).toContain("No method chosen");
    expect(shell.all("ui-code").some((c) => shell.textOf(c) === "gemini")).toBe(true);
  });

  it("says a Google account is not signed in, and shows no account then", async () => {
    await start("gemini", backend({ "auth.read": () => ({ auth: { ...AUTH, googleSignIn: false } }) }));
    expect(shell.text()).toContain("Not signed in");
    expect(shell.text()).toContain("no sign-in is cached");
  });

  it("says the CLI is not found, with how to install it", async () => {
    await start("gemini", backend({ "cli.inspect": () => ({ cli: { found: false, version: null, problem: null, detectedAt: NOW } }) }));
    expect(shell.text()).toContain("Not found");
    expect(shell.all("ui-code").some((c) => shell.textOf(c) === "npm install -g @google/gemini-cli")).toBe(true);
    expect(facts().some((f) => f.startsWith("Version"))).toBe(false);
    // Detect again is on the plugin's settings page, under What it may touch: the sentence says so.
    expect(shell.text()).toContain("then press Detect again, under What it may touch in");
    expect(shell.text()).not.toContain("Detect again in");
    expect(shell.byText("ui-link", "this plugin's permissions").props.href).toBe("papote:settings/plugins/gemini");
  });

  it("says why the version could not be read", async () => {
    await start("gemini", backend({ "cli.inspect": () => ({ cli: { ...CLI, version: null, problem: "gemini --version ended with exit code 1" } }) }));
    expect(shell.text()).toContain("Version not read");
    expect(shell.text()).toContain("The version could not be read: gemini --version ended with exit code 1.");
  });

  it("keeps the others when one source fails", async () => {
    await start("gemini", backend({ "status.read": failing("refused by the Papote sandbox") }));
    expect(errors()).toContain("Could not read Google's status: refused by the Papote sandbox.");
    expect(shell.text()).toContain("0.21.0");
    await start("gemini", backend({ "auth.read": failing("~/.gemini/settings.json cannot be read"), "cli.inspect": failing("stopping") }));
    expect(errors()).toContain("Could not read the sign-in: ~/.gemini/settings.json cannot be read");
    expect(errors()).toContain("Could not read the Gemini CLI's state: stopping");
    expect(shell.text()).toContain("No open incident");
  });

  it("lists the open incidents with their services and latest update", async () => {
    await start("gemini", backend({ "status.read": () => STATUS(true) }));
    const t = shell.text();
    expect(t).toContain("Service outage");
    expect(t).toContain("Gemini Code Assist Outage");
    expect(t).toContain("Outage · high severity");
    expect(t).toContain("Affects Gemini Code Assist");
    expect(t).toContain("A fix is going out.");
  });

  it("looks again with a fresh gemini --version, then reads the sign-in again", async () => {
    await start("gemini", backend());
    const look = shell.all("ui-button").find((b) => shell.textOf(b) === "Look again")!;
    shell.event(look, "press");
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "cli.inspect").map((c) => c.args)).toEqual([{}, { refresh: true }]);
    expect(shell.calls.filter((c) => c.handler === "auth.read")).toHaveLength(2);
    expect(look.props.disabled).toBeNull();
  });

  it("asks the status fresh on Refresh, once while it runs", async () => {
    await start("gemini", backend());
    const bar = shell.one("ui-page-toolbar");
    shell.event(bar, "press", { key: "refresh" });
    shell.event(bar, "press", { key: "refresh" });
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "status.read").map((c) => c.args)).toEqual([{}, { fresh: true }]);
    expect(bar.props.items).toEqual([{ key: "refresh", label: "Refresh", icon: "refresh-cw" }]);
  });

  it("draws again when the locale changes", async () => {
    await start("gemini", backend());
    shell.init("shell.tab", {}, "regular", "fr-FR");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.text()).toMatch(/il y a 1\smin/);
  });
});

describe("the Gemini panel", () => {
  it("at one column: the overall line, the version and the sign-in, no account", async () => {
    await start("panel", backend({ "status.read": () => STATUS(true) }), { columns: 1 });
    const t = shell.text();
    expect(t).toContain("Service outage");
    expect(t).not.toContain("Vertex Gemini API");
    expect(t).toContain("Gemini CLI 0.21.0");
    expect(t).toContain("Signed in");
    expect(t).not.toContain("me@example.com");
    expect(shell.all("ui-grid")).toHaveLength(0);
    expect(shell.all("ui-link").some((l) => l.props.href === "papote:gemini")).toBe(true);
  });

  it("at two columns: only the services that are not operational, and the incidents", async () => {
    await start("panel", backend({ "status.read": () => STATUS(true) }), { columns: 2 });
    const t = shell.text();
    expect(t).toContain("Gemini Code Assist Outage");
    expect(t).not.toContain("Vertex Gemini API Operational");
    expect(t).toContain("Elevated errors");
    expect(t).toContain("Quota: none reported by the CLI");
    expect(shell.one("ui-grid").props).toMatchObject({ columns: 2, fold: false });
    expect(t).not.toContain("me@example.com");
  });

  it("says what to do when the CLI is missing or not signed in", async () => {
    await start("panel", backend({ "cli.inspect": () => ({ cli: { found: false, version: null, problem: null, detectedAt: NOW } }) }), { columns: 1 });
    // "Not found", as the tab's badge and the Codex panel say it: the plugin cannot tell "not installed".
    const sentence = shell.byText("ui-text", "The Gemini CLI is not found.");
    expect(shell.text()).not.toContain("not installed");
    // No reason from the backend: the sentence, then the link to the plugin's permissions.
    const permissions = shell.byText("ui-link", "this plugin's permissions");
    const quota = shell.byText("ui-text", "Quota: none reported by the CLI");
    expect(shell.find("ui-stack", (n) => n.children.includes(sentence.id)).children).toEqual([sentence.id, permissions.id, quota.id]);
    await start("panel", backend({ "auth.read": () => ({ auth: { ...AUTH, googleSignIn: false } }) }), { columns: 1 });
    expect(shell.text()).toContain("no sign-in is cached");
  });

  it("says why the CLI is not found when the backend said, small and quiet, before the link to the permissions", async () => {
    const problem = "gemini is not among the programs granted to the Gemini plugin: press Grant again under What it may touch in Gemini's settings (Settings › Plugins › Gemini)";
    for (const columns of [1, 2]) {
      await start("panel", backend({ "cli.inspect": () => ({ cli: { found: false, version: null, problem, detectedAt: NOW } }) }), { columns });
      const sentence = shell.byText("ui-text", "The Gemini CLI is not found.");
      const why = shell.byText("ui-text", problem);
      expect(why.props).toEqual({ size: "small", emphasis: "low" });
      const permissions = shell.byText("ui-link", "this plugin's permissions");
      expect(permissions.props.href).toBe("papote:settings/plugins/gemini");
      const stack = shell.find("ui-stack", (n) => n.children.includes(sentence.id));
      expect(stack.children.slice(-4, -1)).toEqual([sentence.id, why.id, permissions.id]);
      expect(shell.text()).toContain("Quota: none reported by the CLI");
    }
  });

  it("heads its parts at the default level, which the Dashboard's slot puts under the panel's h3 title", async () => {
    await start("panel", backend(), { columns: 2 });
    // The panel sends no level: the Dashboard's `headingOffset` of 2 makes these h4. Sorted: each part is drawn as its answer comes.
    expect(shell.all("ui-heading").map((h) => `${String(h.props.level ?? "default")} ${shell.textOf(h)}`).sort()).toEqual(["default Gemini CLI", "default Services"]);
    await start("panel", backend({ "cli.inspect": () => ({ cli: { found: false, version: null, problem: null, detectedAt: NOW } }) }), { columns: 2 });
    expect(shell.byText("ui-heading", "Gemini CLI").props.level).toBeUndefined();
  });

  it("keeps the CLI when the status fails, and redraws at another width", async () => {
    await start("panel", backend({ "status.read": failing("timed out") }), { columns: 1 });
    expect(errors()).toContain("Could not read Google's status: timed out.");
    expect(shell.text()).toContain("Gemini CLI 0.21.0");
    shell.context({ columns: 2 });
    await shell.settle();
    expect(shell.all("ui-grid")).toHaveLength(1);
  });
});

describe("reads that overlap", () => {
  it("keep the fresher status when an older read answers last", async () => {
    let releaseFirst: (v: unknown) => void = () => undefined;
    let reads = 0;
    await start("gemini", backend({
      "status.read": () => {
        reads += 1;
        return reads === 1 ? new Promise((r) => { releaseFirst = r; }) : STATUS(true);
      },
    }), {}, true);
    shell.event(shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    for (let i = 0; i < 10; i += 1) await new Promise((r) => setTimeout(r, 0));
    expect(shell.text()).toContain("Service outage");
    releaseFirst(STATUS(false));
    for (let i = 0; i < 10; i += 1) await new Promise((r) => setTimeout(r, 0));
    expect(shell.text()).toContain("Service outage");
  });
});
