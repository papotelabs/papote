// The tab and the panel against a stand-in shell and backend: what they draw in each state, and
// a failed source (the status page, or the run of codex) leaving the other drawn.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler } from "./fakeShell.ts";
import "./loadViews.ts";

const NOW = Date.now();

const CLI = { found: true, version: "0.98.0", problem: null, detectedAt: NOW - 60_000 };
const STATUS = (components: { name: string; status: string }[], indicator = "none", description = "All Systems Operational") => ({
  readAt: NOW, status: { indicator, description, url: "https://status.openai.com/", updatedAt: new Date(NOW).toISOString(), components,
    incidents: indicator === "none" ? [] : [{ name: "Elevated errors on Codex", status: "identified", impact: "minor", url: "https://status.openai.com/incidents/1", updatedAt: null, latestUpdate: "A fix is going out." }] },
});
const ALL_OK = STATUS([{ name: "Responses", status: "operational" }, { name: "Login", status: "operational" }, { name: "Codex in ChatGPT Desktop", status: "operational" }]);
const DEGRADED = STATUS([{ name: "Responses", status: "operational" }, { name: "Codex", status: "degraded_performance" }], "minor", "Partially Degraded Service");

function backend(over: Record<string, Handler> = {}): Record<string, Handler> {
  return {
    "cli.inspect": () => ({ cli: CLI }),
    "status.read": () => ALL_OK,
    "settings.read": () => ({ refreshMinutes: 5 }),
    ...over,
  };
}

let shell: FakeShell;

async function start(view: "codex" | "panel", handlers: Record<string, Handler>, context: Record<string, unknown> = {}, holdCalls = false) {
  shell = new FakeShell(handlers);
  shell.install();
  if (holdCalls) shell.holdCalls();
  vi.resetModules();
  await import(`../views/${view}.ts`);
  shell.init(view === "panel" ? "dashboard.panel" : "shell.tab", context);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** A node's text as it reads: no space before the punctuation that follows an element. */
const plain = (n: Parameters<FakeShell["textOf"]>[0]): string => shell.textOf(n).replace(/\s+/g, " ").replace(/ ([),.])/g, "$1");
/** The `ui-text` whose text starts with `start`, as it reads. */
const sentence = (start: string): string => plain(shell.find("ui-text", (n) => shell.textOf(n).startsWith(start)));

const errors = (): string => [...shell.all("ui-error-state").map((n) => String(n.props.title)), ...shell.sent("toast").filter((m) => m.tone === "danger").map((m) => String(m.text))].join("\n");
const failing = (message: string): Handler => () => { throw new Error(message); };
const facts = () => shell.all("ui-kv-item").map((n) => `${String(n.props.label)}: ${shell.textOf(n)}`);
/** The plugin's page at What it may touch, where Grant again, Detect again and Unblock are. */
const GRANTS = "papote:settings/plugins/plugin/codex#plugin-grants";
const absent = (state?: string) => ({ cli: { found: false, ...(state ? { state } : {}), version: null, problem: null, detectedAt: NOW } });

afterEach(() => vi.clearAllTimers());

describe("the Codex tab", () => {
  it("draws the CLI, the sign-in it cannot read, the usage limits' note and every service", async () => {
    await start("codex", backend());
    const t = shell.text();
    expect(t).toContain("Found");
    expect(facts()).toEqual(["Version: 0.98.0"]);
    expect(shell.byText("ui-status", "Not read").props.state).toBe("idle");
    expect(sentence("This plugin cannot read")).toBe("This plugin cannot read how Codex is signed in yet: Papote's Codex provider checks it, in Settings › Agents & models › Providers. To sign in, run codex login in a terminal.");
    expect(shell.all("ui-link").filter((l) => l.props.href === "papote:settings/agents/providers")).toHaveLength(2);
    expect(sentence("The Codex CLI does not report")).toBe("The Codex CLI does not report your plan or its usage limits to other programs: codex login status says only how it is signed in, so Papote has none to show.");
    expect(shell.all("ui-meter")).toHaveLength(0);
    expect(t).toContain("All systems operational");
    expect(t).toContain("Login Operational");
    expect(shell.all("ui-button")).toHaveLength(0);
    expect(t).not.toMatch(/asked every|Look again|Checked|[{}]/);
  });

  it("draws a sign-in when the backend says it", async () => {
    await start("codex", backend({ "cli.inspect": () => ({ cli: { ...CLI, path: "C:\\x\\codex.exe", signedIn: true, signInMethod: "ChatGPT" } }) }));
    expect(shell.text()).toContain("Signed in");
    expect(facts()).toContain("Signed in with: ChatGPT");
    expect(facts()).toContain("Program: C:\\x\\codex.exe");
    expect(shell.text()).not.toContain("This plugin cannot read");
  });

  it("says what to do when the backend says it is not signed in", async () => {
    await start("codex", backend({ "cli.inspect": () => ({ cli: { ...CLI, signedIn: false } }) }));
    expect(shell.text()).toContain("Not signed in");
    expect(sentence("Run ")).toBe("Run codex login in a terminal, then press Detect in Settings › Agents & models › Providers.");
    expect(shell.all("ui-code").some((c) => shell.textOf(c) === "codex login")).toBe(true);
    expect(facts().some((f) => f.startsWith("Signed in with"))).toBe(false);
  });

  it("says the CLI is not set up, with the one remedy of its state and no failure", async () => {
    // Not granted, as an older backend's answer is taken for: Grant again, or Detect again, on the plugin's page.
    for (const state of ["notGranted", undefined]) {
      await start("codex", backend({ "cli.inspect": () => absent(state) }));
      const empty = shell.one("ui-empty");
      expect(empty.props).toMatchObject({ title: "No Codex CLI yet", icon: "square-terminal" });
      expect(plain(empty)).toBe("Install the Codex CLI with npm install -g @openai/codex (see github.com/openai/codex), then press Grant again beside program:codex, under What it may touch in Settings › Plugins › Codex, and Refresh here.");
      expect([...shell.walk(empty.id)].filter((n) => n.tag === "ui-link").map((l) => l.props.href)).toEqual(["https://github.com/openai/codex", GRANTS]);
      // No badge, no fact, nothing in red; the sign-in waits for the CLI instead of saying what to run.
      expect(shell.all("ui-kv-item")).toHaveLength(0);
      expect(shell.all("ui-status").filter((b) => b.props.state !== "succeeded")).toHaveLength(0);
      expect(shell.all("ui-text", { tone: "danger" })).toHaveLength(0);
      expect(shell.text()).toContain("Shows once the Codex CLI is found.");
      expect(shell.text()).not.toMatch(/Not found|Not read|not among the programs|This plugin cannot read/);
    }
    await start("codex", backend({ "cli.inspect": () => absent("missing") }));
    expect(plain(shell.one("ui-empty"))).toContain("then press Detect again, under What it may touch in Settings › Plugins › Codex, and Refresh here.");
    // Blocked: Unblock, with no word of installing it.
    await start("codex", backend({ "cli.inspect": () => absent("blocked") }));
    expect(shell.one("ui-empty").props).toMatchObject({ title: "The codex program is blocked", icon: "square-terminal" });
    expect(plain(shell.one("ui-empty"))).toMatch(/^This plugin may not run codex ?: press Unblock beside program:codex, then Grant again, under What it may touch in Settings › Plugins › Codex, and Refresh here\.$/);
    expect(shell.text()).not.toContain("Install");
  });

  it("never shows the runner's own sentence for a CLI that is not set up, in the tab or the panel", async () => {
    const problem = "codex is not among the programs granted to the Codex plugin: press Grant again under What it may touch in Codex's settings (Settings › Plugins › Codex)";
    const inspect = () => ({ cli: { found: false, state: "notGranted", version: null, problem, detectedAt: NOW } });
    await start("codex", backend({ "cli.inspect": inspect }));
    expect(shell.text()).not.toContain("not among the programs granted");
    await start("panel", backend({ "cli.inspect": inspect }), { columns: 2 });
    expect(shell.text()).not.toContain("not among the programs granted");
  });

  it("says why the version could not be read", async () => {
    await start("codex", backend({ "cli.inspect": () => ({ cli: { ...CLI, version: null, problem: "codex --version did not answer within 10 s" } }) }));
    expect(shell.text()).toContain("Cannot be used");
    expect(shell.text()).toContain("The Codex CLI cannot be used: codex --version did not answer within 10 s.");
  });

  it("keeps the CLI when the status page fails, and the status when the CLI's read fails", async () => {
    await start("codex", backend({ "status.read": failing("refused by the Papote sandbox: status.openai.com") }));
    expect(errors()).toContain("Could not read OpenAI's status: refused by the Papote sandbox: status.openai.com.");
    expect(shell.text()).toContain("0.98.0");
    await start("codex", backend({ "cli.inspect": failing("Papote is stopping") }));
    expect(errors()).toContain("Could not read the Codex CLI's state: Papote is stopping.");
    expect(shell.text()).toContain("Responses Operational");
  });

  it("says another answer is not one", async () => {
    await start("codex", backend({ "cli.inspect": () => ({ cli: { version: 1 } }) }));
    expect(errors()).toContain("the plugin's backend answered something else");
  });

  it("names what it reads while it reads", async () => {
    const never = (): Promise<unknown> => new Promise(() => undefined);
    await start("codex", backend({ "cli.inspect": never, "status.read": never }), {}, true);
    expect(shell.all("ui-spinner").map((n) => n.props.label)).toEqual(["Reading the Codex CLI…", "Reading OpenAI's status…"]);
    await start("panel", backend({ "cli.inspect": never, "status.read": never }), { columns: 2 }, true);
    expect(shell.all("ui-spinner").map((n) => n.props.label).sort()).toEqual(["Reading OpenAI's status…", "Reading the Codex CLI…"]);
  });

  it("heads the page with its title, what it shows, when the status was read, and Refresh", async () => {
    await start("codex", backend());
    expect(shell.one("ui-page-header").props).toMatchObject({ title: "Codex", icon: "square-terminal", meta: expect.stringContaining("OpenAI Codex CLI") });
    expect(shell.textOf(shell.one("ui-page-meta"))).toMatch(/^Updated \d{1,2}:\d\d( [AP]M)?$/);
    expect(shell.one("ui-page-toolbar").props.items).toEqual([{ key: "refresh", label: "Refresh", icon: "refresh-cw" }]);
    expect(shell.all("ui-heading").map((h) => `${String(h.props.level)} ${shell.textOf(h)}`)).toEqual(["3 Codex CLI", "3 Sign-in", "3 Usage limits", "3 Service status"]);
  });

  it("detects codex again and asks the status page fresh on Refresh, once while it runs", async () => {
    await start("codex", backend());
    const bar = shell.one("ui-page-toolbar");
    shell.event(bar, "press", { key: "refresh" });
    shell.event(bar, "press", { key: "refresh" });
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "status.read").map((c) => c.args)).toEqual([{}, { fresh: true }]);
    expect(shell.calls.filter((c) => c.handler === "cli.inspect").map((c) => c.args)).toEqual([{}, { refresh: true }]);
    expect(bar.props.items).toEqual([{ key: "refresh", label: "Refresh", icon: "refresh-cw" }]);
  });

  it("links to the status page the backend names", async () => {
    await start("codex", backend());
    expect(shell.all("ui-link").some((l) => l.props.href === "https://status.openai.com/" && shell.textOf(l) === "status.openai.com")).toBe(true);
  });

  it("draws again when the locale changes", async () => {
    await start("codex", backend());
    const before = shell.records.length;
    shell.init("shell.tab", {}, "regular", "fr-FR");
    await shell.settle();
    expect(shell.records.length).toBeGreaterThan(before);
    expect(shell.refused).toEqual([]);
    expect(shell.textOf(shell.one("ui-page-meta"))).toMatch(/^Updated \d\d:\d\d$/);
  });

  it("lists the open incidents with their latest update", async () => {
    await start("codex", backend({ "status.read": () => DEGRADED }));
    const t = shell.text();
    expect(t).toContain("Partially Degraded Service");
    expect(t).toContain("Codex Degraded performance");
    expect(t).toContain("Identified · minor impact");
    expect(t).toContain("A fix is going out.");
  });
});

describe("the Codex panel", () => {
  it("at one column: one service line and the CLI's line, no list", async () => {
    await start("panel", backend({ "status.read": () => DEGRADED }), { columns: 1 });
    const t = shell.text();
    expect(t).toContain("Partially Degraded Service");
    expect(t).not.toContain("Codex Degraded");
    expect(t).toContain("Codex CLI 0.98.0");
    expect(shell.all("ui-grid")).toHaveLength(0);
    // The tab is hidden until the person shows it: the panel links to no tab.
    expect(shell.all("ui-link").map((l) => l.props.href)).toEqual([]);
  });

  it("at two columns: only the services that are not operational, the incidents and the limits' line", async () => {
    await start("panel", backend({ "status.read": () => DEGRADED }), { columns: 2 });
    const t = shell.text();
    expect(t).toContain("Codex Degraded performance");
    expect(t).not.toContain("Responses Operational");
    expect(t).toContain("Elevated errors on Codex");
    expect(t).toContain("Usage limits: not reported by the Codex CLI.");
    expect(shell.one("ui-grid").props).toMatchObject({ columns: 2, fold: false });
  });

  it("says the CLI is not set up in short, by its state and at every width, or not signed in", async () => {
    const texts = {
      notGranted: "Install the Codex CLI, then press Grant again beside program:codex, under What it may touch in Settings › Plugins › Codex.",
      missing: "Install the Codex CLI, then press Detect again, under What it may touch in Settings › Plugins › Codex.",
      blocked: "Press Unblock beside program:codex, then Grant again, under What it may touch in Settings › Plugins › Codex.",
    };
    for (const [state, text] of Object.entries(texts)) {
      for (const columns of [1, 2, 4]) {
        await start("panel", backend({ "cli.inspect": () => absent(state) }), { columns });
        expect(shell.byText("ui-status", "Not set up").props.state).toBe("warning");
        expect(shell.find("ui-text", (n) => plain(n) === text).props).toEqual({ size: "small" });
        expect(shell.byText("ui-link", "Settings › Plugins › Codex").props.href).toBe(GRANTS);
        // Not a failure.
        expect(shell.all("ui-text", { tone: "danger" })).toHaveLength(0);
        expect(shell.text()).not.toMatch(/not found/i);
      }
    }
    await start("panel", backend({ "cli.inspect": () => ({ cli: { ...CLI, signedIn: false } }) }), { columns: 2 });
    expect(shell.text()).toContain("The Codex CLI is not signed in");
  });

  it("heads its parts at the default level, which the Dashboard's slot puts under the panel's h3 title", async () => {
    await start("panel", backend(), { columns: 2 });
    // The panel sends no level: the Dashboard's `headingOffset` of 2 makes these h4. Sorted: each part is drawn as its answer comes.
    expect(shell.all("ui-heading").map((h) => `${String(h.props.level ?? "default")} ${shell.textOf(h)}`).sort()).toEqual(["default Codex CLI", "default Services"]);
    await start("panel", backend(), { columns: 1 });
    expect(shell.all("ui-heading")).toHaveLength(0);
  });

  it("shows each source when the other fails", async () => {
    await start("panel", backend({ "status.read": failing("timed out") }), { columns: 1 });
    expect(errors()).toContain("Could not read OpenAI's status: timed out.");
    expect(shell.text()).toContain("Codex CLI 0.98.0");
    await start("panel", backend({ "cli.inspect": failing("stopping") }), { columns: 1 });
    expect(shell.text()).toContain("All systems operational");
    expect(errors()).toContain("Could not read the Codex CLI's state: stopping.");
    // In its place, muted, what is missing and Retry: never the error state.
    expect(shell.byText("ui-text", "Codex CLI state not loaded").props).toEqual({ emphasis: "low", size: "small" });
    expect(shell.all("ui-error-state")).toEqual([]);
    expect(shell.byText("ui-button", "Retry")).toBeTruthy();
  });

  it("says a CLI read the sandbox refused muted, with where to allow it and no toast", async () => {
    await start("panel", backend({ "cli.inspect": failing("refused by the Papote sandbox: https://api.openai.com:443 is not in the plugin's network grant") }), { columns: 2 });
    expect(errors()).toBe("");
    expect(shell.text()).toContain("Codex is not allowed to reach api.openai.com.");
    expect(shell.all("ui-link").map((l) => l.props.href)).toContain(GRANTS);
  });

  it("draws each answer in its own place, and redraws for another width", async () => {
    await start("panel", backend({ "status.read": () => DEGRADED }), { columns: 1 });
    expect(shell.records.filter((r) => r.op === "remove" && r.parent === "~")).toEqual([]);
    shell.context({ columns: 2 });
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.text()).toContain("Codex Degraded performance");
  });
});

describe("reads that overlap", () => {
  it("keep the fresher status when an older read answers last", async () => {
    let releaseFirst: (v: unknown) => void = () => undefined;
    let reads = 0;
    await start("codex", backend({
      "status.read": () => {
        reads += 1;
        return reads === 1 ? new Promise((r) => { releaseFirst = r; }) : DEGRADED;
      },
    }), {}, true);
    shell.event(shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    for (let i = 0; i < 10; i += 1) await new Promise((r) => setTimeout(r, 0));
    expect(shell.text()).toContain("Partially Degraded Service");
    releaseFirst(ALL_OK);
    for (let i = 0; i < 10; i += 1) await new Promise((r) => setTimeout(r, 0));
    expect(shell.text()).not.toContain("All systems operational");
  });
});
