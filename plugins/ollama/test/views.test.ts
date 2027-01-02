// The tab and the panel against a stand-in shell and backend: what they draw when Ollama runs
// (started from this workspace or not), when it does not, when the sandbox refuses or something else
// answers, and when one list fails. The actions are in actions.test.ts, Add model in
// addModel.test.ts.

import { describe, expect, it } from "vitest";
import type { FakeShell } from "./fakeShell.ts";
import { DOWN, MODELS, RUNNING, UP, backend, errors, failing, nbsp, rows, start } from "./fixtures.ts";
import "./loadViews.ts";

let shell: FakeShell;
const text = () => nbsp(shell.text());
/** The props of a place's muted "… not loaded" line. */
const MUTED = { emphasis: "low", size: "small" };
const items = () => (shell.one("ui-page-toolbar").props.items as { key: string; disabled?: boolean; label: string }[]);

describe("the Ollama tab", () => {
  it("draws the models, each with its state, and says Ollama was not started from this workspace", async () => {
    shell = await start("ollama", backend(UP));
    const header = shell.one("ui-page-header").props;
    expect(header).toMatchObject({ title: "Ollama", icon: "cpu", badge: { label: "Running", tone: "success" } });
    expect(nbsp(String(header.meta))).toMatch(/^http:\/\/127\.0\.0\.1:11434 · version 0\.5\.7 · not started from this workspace · updated \d{1,2}:\d{2}( [AP]M)?$/);
    expect(items().map((i) => i.key)).toEqual(["refresh", "add"]);
    const [loaded, onDisk] = rows(shell, "The models on this computer");
    expect(loaded?.[0]).toBe("llama3.2:latest 3.2B · Q4_K_M");
    // The time is a `ui-time` after the words, drawn by the shell.
    expect(loaded?.[1]?.trimEnd()).toBe("Loaded 3.56 GB in memory · 100% GPU · unloads");
    expect(loaded?.slice(2)).toEqual(["1.88 GB", "3 days ago", "Unload"]);
    expect(onDisk).toEqual(["nomic-embed-text:latest 137M · F16", "On disk Not in memory", "262 MB", "last mo.", "Load"]);
    expect(shell.one("ui-time").props).toMatchObject({ mode: "relative", at: Date.parse(RUNNING[0]!.expiresAt) });
    expect(text()).toContain("2 models · 2.14 GB on disk");
    expect(text()).toContain("This Ollama was not started from this workspace: the Ollama app, a terminal or another workspace of Papote's may have started it, so it is not stopped from here.");
    expect(shell.all("ui-icon-button").map((b) => b.props.label)).toEqual(["More actions for llama3.2:latest", "More actions for nomic-embed-text:latest"]);
    expect(shell.calls.map((c) => c.handler)).toEqual(["state.read"]);
  });

  it("offers Stop for an Ollama this workspace started, and says when", async () => {
    const at = Date.parse("2027-01-02T09:12:00");
    shell = await start("ollama", backend({ ...UP, origin: "papote", startedAt: at }, { "server.stop": () => ({ stopped: true }) }));
    expect(String(shell.one("ui-page-header").props.meta)).toContain("started from this workspace at ");
    expect(items().map((i) => i.label)).toEqual(["Refresh", "Stop Ollama", "Add model"]);
    expect(text()).not.toContain("Not started from this workspace");
    shell.event(shell.one("ui-page-toolbar"), "press", { key: "stop" });
    await shell.settle();
    expect(shell.calls.map((c) => c.handler)).toEqual(["state.read", "server.stop", "state.read"]);
  });

  it("says Ollama is not running, with Start, the program it runs, and no list", async () => {
    shell = await start("ollama", backend(DOWN, { "server.start": () => ({ starting: true }) }));
    expect(shell.one("ui-page-header").props.badge).toEqual({ label: "Not running" });
    expect(nbsp(String(shell.one("ui-page-header").props.meta))).toMatch(/^Nothing answers at http:\/\/127\.0\.0\.1:11434 · updated /);
    expect(items().find((i) => i.key === "add")?.disabled).toBe(true);
    expect(shell.one("ui-empty").props).toMatchObject({ title: "Ollama is not running", icon: "cpu" });
    expect(shell.one("ui-empty").props.text).toContain("An Ollama started here stops when Papote closes.");
    expect(shell.all("ui-code").map((c) => shell.textOf(c))).toEqual(["ollama serve", "ollama"]);
    expect(shell.byText("ui-link", "ollama.com/download").props.href).toBe("https://ollama.com/download");
    expect(shell.all("ui-table")).toHaveLength(0);
    shell.event(shell.byText("ui-button", "Start Ollama"), "press");
    await shell.settle();
    expect(shell.calls.map((c) => c.handler)).toContain("server.start");
  });

  it("holds Start while Papote waits for Ollama to answer", async () => {
    shell = await start("ollama", backend({ ...DOWN, starting: true, origin: "papote" }));
    expect(shell.one("ui-page-header").props.badge).toEqual({ label: "Starting", tone: "primary" });
    expect(shell.byText("ui-button", "Starting…").props.disabled).toBe(true);
  });

  it("says no ollama program was found, with where to get it, and keeps Start for once it is installed", async () => {
    shell = await start("ollama", backend({ ...DOWN, programMissing: true }, { "server.start": () => ({ starting: true }) }));
    expect(text()).toContain("No ollama program was found on your PATH. Install Ollama from ollama.com/download, then press Start Ollama.");
    expect(shell.byText("ui-link", "ollama.com/download").props.href).toBe("https://ollama.com/download");
    shell.event(shell.byText("ui-button", "Start Ollama"), "press");
    await shell.settle();
    expect(shell.calls.map((c) => c.handler)).toContain("server.start");
  });

  it("tells a sandbox refusal and another server apart from Ollama not running", async () => {
    shell = await start("ollama", backend({ ...DOWN, server: "refused", reason: "refused by the Papote sandbox: not granted" }));
    expect(text()).toContain("Papote's sandbox refused to reach http://127.0.0.1:11434: refused by the Papote sandbox: not granted.");
    expect(shell.one("ui-page-header").props.badge).toEqual({ label: "Blocked", tone: "danger" });
    expect(text()).not.toContain("Ollama is not running");
    shell = await start("ollama", backend({ ...DOWN, server: "error", reason: "HTTP 404" }));
    expect(shell.one("ui-page-header").props.badge).toEqual({ label: "Not Ollama", tone: "warning" });
    expect(text()).toContain("Something answered at http://127.0.0.1:11434, but not as Ollama does: HTTP 404");
  });

  it("keeps the models when the loaded ones could not be read, and says when neither could", async () => {
    shell = await start("ollama", backend({ ...UP, models: null, modelsError: "Ollama's /api/tags answered HTTP 500" }));
    expect(errors(shell)).toBe("Could not read the local models: Ollama's /api/tags answered HTTP 500.");
    // In its place, muted, what is missing and Retry: never the error state.
    expect(shell.byText("ui-text", "Local models not loaded").props).toEqual(MUTED);
    shell = await start("ollama", backend({ ...UP, running: null, runningError: "HTTP 500" }));
    expect(shell.byText("ui-text", "Models in memory not loaded").props).toEqual(MUTED);
    expect(rows(shell, "The models on this computer")).toHaveLength(2);
  });

  it("offers Add model when there is no model yet", async () => {
    shell = await start("ollama", backend({ ...UP, models: [], running: [] }));
    expect(shell.one("ui-empty").props).toMatchObject({ title: "No model yet", text: "Add one from ollama.com's catalogue." });
    shell.event(shell.byText("ui-button", "Add model"), "press");
    await shell.settle();
    expect(shell.one("ui-dialog").props).toMatchObject({ open: true, title: "Add model" });
  });

  it("says when the backend could not be asked, and tells it again on Refresh", async () => {
    shell = await start("ollama", { "state.read": failing("the plugin stopped") });
    expect(errors(shell)).toBe("Could not ask the plugin's backend: the plugin stopped.");
    expect(shell.byText("ui-text", "Ollama's state not loaded").props).toEqual(MUTED);
    shell.event(shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    await shell.settle();
    expect(shell.sent("toast").filter((m) => m.tone === "danger")).toHaveLength(2);
  });

  it("reads again on Refresh, the button held meanwhile, and keeps the table when nothing changed", async () => {
    shell = await start("ollama", backend(UP));
    const table = shell.one("ui-table");
    const bar = shell.one("ui-page-toolbar");
    shell.event(bar, "press", { key: "refresh" });
    await shell.settle();
    expect(shell.calls.map((c) => c.handler)).toEqual(["state.read", "state.read"]);
    const held = (v: unknown) => Array.isArray(v) && (v[0] as { disabled?: boolean }).disabled === true;
    expect(shell.records.some((r) => r.op === "prop" && r.id === bar.id && r.name === "items" && held(r.value))).toBe(true);
    expect(items()[0]).toEqual({ key: "refresh", label: "Refresh", icon: "refresh-cw" });
    expect(shell.one("ui-table").id).toBe(table.id);
  });

  it("draws again when the locale changes", async () => {
    shell = await start("ollama", backend(UP));
    shell.init("shell.tab", {}, "regular", "fr-FR");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(text()).toContain("1,88 Go");
  });
});

describe("the Ollama panel", () => {
  it("at one column: up, the version, the models and what is loaded", async () => {
    shell = await start("panel", backend(UP), { columns: 1 });
    expect(shell.one("ui-status").props.state).toBe("succeeded");
    const t = text();
    expect(t).toContain("v0.5.7");
    expect(t).toContain("2 models · 2.14 GB on disk");
    expect(t).toContain("llama3.2:latest 3.56 GB · 100% GPU");
    expect(shell.all("ui-grid")).toHaveLength(0);
    // It only reads: no action, no link.
    expect(shell.all("ui-link")).toEqual([]);
    expect(shell.all("ui-button")).toEqual([]);
  });

  it("at two columns: the summary and the models loaded now side by side", async () => {
    shell = await start("panel", backend(UP), { columns: 2 });
    expect(shell.one("ui-grid").props).toMatchObject({ columns: 2, fold: false });
  });

  it("heads both columns alike, at the default level, which the Dashboard's slot puts under the panel's h3 title", async () => {
    for (const columns of [1, 2]) {
      shell = await start("panel", backend(UP), { columns });
      expect(shell.all("ui-heading").map((h) => `${String(h.props.level ?? "default")} ${shell.textOf(h)}`)).toEqual(["default Server", "default Loaded now"]);
    }
  });

  it("says Ollama is not running as not set up, in one line with how to start it and where to get it", async () => {
    shell = await start("panel", backend(DOWN), { columns: 1 });
    expect(shell.one("ui-status").props).toEqual({ state: "warning" });
    expect(text()).toContain("Ollama is not running: open the Ollama app or run ollama serve. Not installed? Get it from ollama.com/download.");
    expect(text()).not.toContain("Loaded now");
  });

  it("says in a sentence when no model is loaded", async () => {
    shell = await start("panel", backend({ ...UP, running: [] }), { columns: 1 });
    expect(text()).toContain("Loaded now No model is loaded.");
  });

  it("says the backend could not be asked in its place, muted with Retry, and reads again on Retry", async () => {
    let down = true;
    shell = await start("panel", { "state.read": () => { if (down) throw new Error("the plugin stopped"); return UP; } }, { columns: 2 });
    expect(errors(shell)).toBe("Could not ask the plugin's backend: the plugin stopped.");
    expect(shell.byText("ui-text", "Ollama's state not loaded").props).toEqual(MUTED);
    down = false;
    shell.event(shell.byText("ui-button", "Retry"), "press");
    await shell.settle();
    expect(text()).toContain("2 models · 2.14 GB on disk");
    expect(MODELS).toHaveLength(2);
  });

  it("redraws when the dashboard gives it another width", async () => {
    shell = await start("panel", backend(UP), { columns: 1 });
    shell.context({ columns: 2 });
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.all("ui-grid")).toHaveLength(1);
  });
});
