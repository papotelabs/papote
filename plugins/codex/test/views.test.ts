// The tab and the panel against a stand-in shell and backend: what they draw in each state, and
// a failed source (the status page, or the run of codex) leaving the other drawn.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler } from "./fakeShell.ts";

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

/** The pieces of the `ui-text` whose text starts with `start`: its texts, and its elements by tag. */
function sentence(start: string): string[] {
  const text = shell.find("ui-text", (n) => shell.textOf(n).startsWith(start));
  return text.children.map((id) => shell.nodes.get(id)!).map((n) => (n.kind === "text" ? n.data : n.tag));
}

const errors = (): string => shell.all("ui-error-state").map((n) => String(n.props.title)).join("\n");
const failing = (message: string): Handler => () => { throw new Error(message); };
const facts = () => shell.all("ui-kv-item").map((n) => `${String(n.props.label)}: ${shell.textOf(n)}`);

afterEach(() => vi.clearAllTimers());

describe("the Codex tab", () => {
  it("draws the CLI, the usage limits' note and every service", async () => {
    await start("codex", backend());
    const t = shell.text();
    expect(t).toContain("Found");
    expect(facts()).toEqual([
      "Version: 0.98.0", "Signed in with: Not read by this plugin", "Plan: Not reported by the Codex CLI", "Checked: 1 min. ago",
    ]);
    expect(sentence("This plugin cannot read")).toEqual([
      "This plugin cannot read how Codex is signed in yet: Papote's Codex provider checks it, in ", "ui-link", ".",
    ]);
    expect(shell.all("ui-link").some((l) => l.props.href === "papote:settings/providers")).toBe(true);
    expect(sentence("The Codex CLI does not report")).toEqual([
      "The Codex CLI does not report your plan or its usage limits to other programs: ", "ui-code", " says only how it is signed in, so Papote has none to show.",
    ]);
    expect(shell.all("ui-meter")).toHaveLength(0);
    expect(t).toContain("All systems operational");
    expect(t).toContain("Login Operational");
    expect(t).toContain("asked every 5 minutes. No open incident.");
    expect(t).not.toMatch(/[{}]/);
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
    expect(sentence("Run ")).toEqual(["Run ", "ui-code", " in a terminal, then press Detect in ", "ui-link", "."]);
    expect(shell.all("ui-code").some((c) => shell.textOf(c) === "codex login")).toBe(true);
    expect(facts().some((f) => f.startsWith("Signed in with"))).toBe(false);
  });

  it("says the CLI is not found, and why when the runner said", async () => {
    await start("codex", backend({ "cli.inspect": () => ({ cli: { found: false, version: null, problem: "codex is not among the programs granted to the Codex plugin: press Grant again under What it may touch in Codex's settings (Settings › Plugins › Codex)", detectedAt: NOW } }) }));
    const t = shell.text();
    expect(t).toContain("Not found");
    expect(t).toContain("No codex program was found for this plugin.");
    expect(t).toContain("not among the programs granted");
    expect(shell.all("ui-kv-item")).toHaveLength(0);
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
    expect(errors()).toContain("Could not read the Codex CLI's state: Papote is stopping");
    expect(shell.text()).toContain("Responses Operational");
  });

  it("says another answer is not one", async () => {
    await start("codex", backend({ "cli.inspect": () => ({ cli: { version: 1 } }) }));
    expect(errors()).toContain("the plugin's backend answered something else");
  });

  it("looks again by running codex --version again", async () => {
    await start("codex", backend());
    const look = shell.all("ui-button").find((b) => shell.textOf(b) === "Look again")!;
    shell.event(look, "press");
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "cli.inspect").map((c) => c.args)).toEqual([{}, { refresh: true }]);
    expect(look.props.disabled).toBeNull();
  });

  it("heads the page with its title, what it shows, when the status was read, and Refresh", async () => {
    await start("codex", backend());
    expect(shell.one("ui-page-header").props).toMatchObject({ title: "Codex", icon: "square-terminal", meta: expect.stringContaining("OpenAI Codex CLI") });
    expect(shell.textOf(shell.one("ui-page-meta"))).toMatch(/^Status read at /);
    expect(shell.one("ui-page-toolbar").props.items).toEqual([{ key: "refresh", label: "Refresh", icon: "refresh-cw" }]);
    expect(shell.all("ui-heading").map((h) => `${String(h.props.level)} ${shell.textOf(h)}`)).toEqual(["3 Codex CLI", "3 Usage limits", "3 Service status"]);
  });

  it("asks the status page fresh on Refresh, once while it runs", async () => {
    await start("codex", backend());
    const bar = shell.one("ui-page-toolbar");
    shell.event(bar, "press", { key: "refresh" });
    shell.event(bar, "press", { key: "refresh" });
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "status.read").map((c) => c.args)).toEqual([{}, { fresh: true }]);
    expect(shell.calls.filter((c) => c.handler === "cli.inspect").map((c) => c.args)).toEqual([{}, {}]);
    expect(bar.props.items).toEqual([{ key: "refresh", label: "Refresh", icon: "refresh-cw" }]);
  });

  it("links to the status page the backend names", async () => {
    await start("codex", backend());
    expect(shell.all("ui-link").some((l) => l.props.href === "https://status.openai.com/" && shell.textOf(l) === "status.openai.com")).toBe(true);
  });

  it("shows the interval the settings notice gives", async () => {
    await start("codex", backend());
    shell.viewEvent("settings", { refreshMinutes: 10 });
    await shell.settle();
    expect(shell.text()).toContain("asked every 10 minutes");
  });

  it("draws again when the locale changes", async () => {
    await start("codex", backend());
    const before = shell.records.length;
    shell.init("shell.tab", {}, "regular", "fr-FR");
    await shell.settle();
    expect(shell.records.length).toBeGreaterThan(before);
    expect(shell.refused).toEqual([]);
    expect(shell.text()).toMatch(/il y a 1\smin/);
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
    expect(shell.all("ui-link").some((l) => l.props.href === "papote:codex")).toBe(true);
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

  it("at two columns: Open the Codex tab under the services", async () => {
    await start("panel", backend(), { columns: 2 });
    const open = shell.byText("ui-link", "Open the Codex tab");
    const [left, right] = shell.one("ui-grid").children;
    const under = (id: string | undefined) => [...shell.walk(id ?? "")].includes(open);
    expect(under(left)).toBe(true);
    expect(under(right)).toBe(false);
    expect(shell.text()).toContain("All systems operational");
  });

  it("says the CLI is not found, or not signed in, in the CLI's place", async () => {
    await start("panel", backend({ "cli.inspect": () => ({ cli: { found: false, version: null, problem: null } }) }), { columns: 1 });
    expect(shell.text()).toContain("The Codex CLI is not found.");
    // No reason from the backend: the sentence alone.
    expect(shell.all("ui-text", { size: "small", emphasis: "low" })).toHaveLength(0);
    await start("panel", backend({ "cli.inspect": () => ({ cli: { ...CLI, signedIn: false } }) }), { columns: 2 });
    expect(shell.text()).toContain("The Codex CLI is not signed in");
  });

  it("says why the CLI is not found when the backend said, on a small quiet line under the sentence, at every width", async () => {
    const problem = "codex is not among the programs granted to the Codex plugin: press Grant again under What it may touch in Codex's settings (Settings › Plugins › Codex)";
    for (const columns of [1, 2, 4]) {
      await start("panel", backend({ "cli.inspect": () => ({ cli: { found: false, version: null, problem, detectedAt: NOW } }) }), { columns });
      const sentence = shell.byText("ui-text", "The Codex CLI is not found.");
      const why = shell.byText("ui-text", problem);
      expect(why.props).toEqual({ size: "small", emphasis: "low" });
      const stack = shell.find("ui-stack", (n) => n.children.includes(sentence.id));
      expect(stack.children).toEqual([sentence.id, why.id]);
    }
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
    expect(errors()).toContain("Could not read the Codex CLI's state: stopping");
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
