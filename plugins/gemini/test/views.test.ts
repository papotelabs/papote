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

/** The plugin's page at What it may touch, where Grant again, Detect again and Unblock are. */
const GRANTS = "papote:settings/plugins/plugin/gemini#plugin-grants";
const errors = (): string => [...shell.all("ui-error-state").map((n) => String(n.props.title)), ...shell.sent("toast").filter((m) => m.tone === "danger").map((m) => String(m.text))].join("\n");
const failing = (message: string): Handler => () => { throw new Error(message); };
/** A node's text as it reads: no space before the punctuation that follows an element. */
const plain = (n: Parameters<FakeShell["textOf"]>[0]): string => shell.textOf(n).replace(/\s+/g, " ").replace(/ ([),.])/g, "$1");
const facts = () => shell.all("ui-kv-item").map((n) => `${String(n.props.label)}: ${shell.textOf(n).replace(/\s+/g, " ")}`);

afterEach(() => vi.clearAllTimers());

describe("the Gemini tab", () => {
  it("draws the CLI, the sign-in, no quota and both services, with one Refresh and one time", async () => {
    await start("gemini", backend());
    const t = shell.text();
    expect(t).toContain("Found");
    expect(facts()).toEqual([
      "Version: 0.21.0",
      "Program: The path Papote recorded, in Settings › Plugins › Gemini",
      "Method: Google account",
      "Chosen in: ~/.gemini/settings.json",
      "Google account: me@example.com",
      "Set in ~/.gemini/.env: No such file",
    ]);
    expect(t).toContain("Signed in");
    expect(t).toContain("None reported");
    expect(t).toContain("No open incident");
    expect(t).toContain("Gemini Code Assist Operational");
    expect(shell.all("ui-link").map((l) => `${shell.textOf(l)} ${String(l.props.href)}`)).toEqual(expect.arrayContaining([
      `Settings › Plugins › Gemini ${GRANTS}`, "Settings › Agents & models › Providers papote:settings/agents/providers",
    ]));
    expect(shell.all("ui-heading").map((h) => shell.textOf(h))).toEqual(["Gemini CLI", "Sign-in", "Quota", "Service status"]);
    expect(shell.all("ui-button")).toHaveLength(0);
    expect(shell.textOf(shell.one("ui-page-meta"))).toMatch(/^Updated \d{1,2}:\d\d( [AP]M)?$/);
    expect(t).not.toMatch(/asked every|Look again|Detected|[{}]/);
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

  it("says the CLI is not set up, with the one remedy of its state and no failure", async () => {
    const absent = (state?: string) => backend({
      "cli.inspect": () => ({ cli: { found: false, ...(state ? { state } : {}), version: null, problem: null, detectedAt: NOW } }),
      "auth.read": () => ({ auth: { ...AUTH, selected: null, googleSignIn: false, account: null } }),
    });
    // Not granted, as an older backend's answer is taken for: Grant again, or Detect again, on the plugin's page.
    for (const state of ["notGranted", undefined]) {
      await start("gemini", absent(state));
      const empty = shell.one("ui-empty");
      expect(empty.props).toMatchObject({ title: "No Gemini CLI yet", icon: "brain" });
      expect(plain(empty)).toBe("Install the Gemini CLI with npm install -g @google/gemini-cli (see github.com/google-gemini/gemini-cli), then press Grant again beside program:gemini, under What it may touch in Settings › Plugins › Gemini, and Refresh here.");
      expect([...shell.walk(empty.id)].filter((n) => n.tag === "ui-link").map((l) => l.props.href)).toEqual(["https://github.com/google-gemini/gemini-cli", GRANTS]);
      expect(shell.all("ui-code").map((c) => shell.textOf(c))).toEqual(["npm install -g @google/gemini-cli", "program:gemini"]);
      // No badge, no fact, nothing in red; the sign-in waits for the CLI instead of saying what to run.
      expect(shell.all("ui-kv-item")).toHaveLength(0);
      expect(shell.all("ui-status").filter((b) => b.props.state !== "succeeded" && b.props.state !== "idle")).toHaveLength(0);
      expect(shell.all("ui-text", { tone: "danger" })).toHaveLength(0);
      expect(shell.text()).toContain("Shows once the Gemini CLI is found.");
      expect(shell.text()).not.toMatch(/Not found|No method chosen|not among the programs/);
    }
    await start("gemini", absent("missing"));
    // Detect again is on the plugin's settings page, under What it may touch: the sentence says so.
    expect(plain(shell.one("ui-empty"))).toContain("then press Detect again, under What it may touch in Settings › Plugins › Gemini, and Refresh here.");
    expect(shell.text()).not.toContain("Detect again in");
    // Blocked: Unblock, with no word of installing it.
    await start("gemini", absent("blocked"));
    expect(shell.one("ui-empty").props).toMatchObject({ title: "The gemini program is blocked", icon: "brain" });
    expect(plain(shell.one("ui-empty"))).toContain("press Unblock beside program:gemini, then Grant again, under What it may touch in Settings › Plugins › Gemini, and Refresh here.");
    expect(shell.text()).not.toContain("Install");
  });

  it("keeps a sign-in the files show while the CLI is not set up", async () => {
    await start("gemini", backend({ "cli.inspect": () => ({ cli: { found: false, state: "notGranted", version: null, problem: null, detectedAt: NOW } }) }));
    expect(facts()).toContain("Method: Google account");
    expect(shell.text()).not.toContain("Shows once the Gemini CLI is found.");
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

  it("runs a fresh gemini --version on Refresh, then reads the sign-in again", async () => {
    await start("gemini", backend());
    shell.event(shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "cli.inspect").map((c) => c.args)).toEqual([{}, { refresh: true }]);
    // On start, beside the detection, and once the CLI is known again.
    expect(shell.calls.filter((c) => c.handler === "auth.read")).toHaveLength(3);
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
    const before = shell.records.length;
    shell.init("shell.tab", {}, "regular", "fr-FR");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.records.length).toBeGreaterThan(before);
    expect(shell.textOf(shell.one("ui-page-meta"))).toMatch(/^Updated \d\d:\d\d$/);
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
    // The tab is hidden until the person shows it: the panel links to no tab.
    expect(shell.all("ui-link").map((l) => l.props.href)).toEqual([]);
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

  it("says the CLI is not set up in short, by its state, and what to run when it is not signed in", async () => {
    const texts = {
      notGranted: "Install the Gemini CLI, then press Grant again beside program:gemini, under What it may touch in Settings › Plugins › Gemini.",
      missing: "Install the Gemini CLI, then press Detect again, under What it may touch in Settings › Plugins › Gemini.",
      blocked: "Press Unblock beside program:gemini, then Grant again, under What it may touch in Settings › Plugins › Gemini.",
    };
    // The runner's own sentence is never shown: the panel says the remedy in its words.
    const problem = "gemini is not among the programs granted to the Gemini plugin: press Grant again under What it may touch in Gemini's settings (Settings › Plugins › Gemini)";
    for (const [state, text] of Object.entries(texts)) {
      for (const columns of [1, 2]) {
        await start("panel", backend({ "cli.inspect": () => ({ cli: { found: false, state, version: null, problem, detectedAt: NOW } }) }), { columns });
        expect(shell.byText("ui-status", "Not set up").props.state).toBe("warning");
        const remedy = shell.find("ui-text", (n) => plain(n) === text);
        expect(remedy.props).toEqual({ size: "small" });
        expect(shell.byText("ui-link", "Settings › Plugins › Gemini").props.href).toBe(GRANTS);
        // The quota's line stands last, after the remedy, whatever the CLI's state.
        const quota = shell.byText("ui-text", "Quota: none reported by the CLI.");
        const column = shell.find("ui-stack", (n) => n.children.includes(quota.id));
        expect(column.children.at(-1)).toBe(quota.id);
        expect([...shell.walk(column.id)]).toContain(remedy);
        // Not a failure, and no sign-in asked of a CLI that is not there.
        expect(shell.all("ui-text", { tone: "danger" })).toHaveLength(0);
        expect(shell.text()).not.toMatch(/not found|Signed in|not among the programs/i);
      }
    }
    await start("panel", backend({ "auth.read": () => ({ auth: { ...AUTH, googleSignIn: false } }) }), { columns: 1 });
    expect(shell.text()).toContain("no sign-in is cached");
  });

  it("keeps the quota's line when the CLI's read fails", async () => {
    await start("panel", backend({ "cli.inspect": failing("stopping") }), { columns: 2 });
    expect(errors()).toContain("Could not read the Gemini CLI's state: stopping.");
    expect(shell.text()).toContain("Quota: none reported by the CLI.");
    // In its place, muted, what is missing and Retry: never the error state.
    expect(shell.byText("ui-text", "Gemini CLI state not loaded").props).toEqual({ emphasis: "low", size: "small" });
    expect(shell.all("ui-error-state")).toEqual([]);
  });

  it("says a sign-in that could not be read in its place, muted, with Retry", async () => {
    await start("panel", backend({ "auth.read": failing("~/.gemini cannot be read") }), { columns: 2 });
    expect(errors()).toContain("Could not read the sign-in: ~/.gemini cannot be read.");
    expect(shell.byText("ui-text", "Sign-in not loaded").props).toEqual({ emphasis: "low", size: "small" });
    expect(shell.text()).toContain("Gemini CLI 0.21.0");
    shell.event(shell.byText("ui-button", "Retry"), "press");
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "auth.read").length).toBeGreaterThan(1);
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
