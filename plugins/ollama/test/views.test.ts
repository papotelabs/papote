// The tab and the panel against a stand-in shell and backend: what they draw when Ollama runs,
// when it does not, when the sandbox refuses or something else answers, and when one list fails.

import { describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler } from "./fakeShell.ts";
import "./loadViews.ts";

const NOW = Date.now();
const iso = (ms: number) => new Date(NOW + ms).toISOString();

const MODELS = [
  { name: "llama3.2:latest", size: 2019393189, modifiedAt: iso(-3 * 86_400_000), parameterSize: "3.2B", quantization: "Q4_K_M", family: "llama", format: "gguf" },
  { name: "nomic-embed-text:latest", size: 274302450, modifiedAt: iso(-40 * 86_400_000), parameterSize: "137M", quantization: "F16", family: "nomic-bert", format: "gguf" },
];
const RUNNING = [
  { name: "llama3.2:latest", size: 3825205248, sizeVram: 3825205248, expiresAt: iso(4 * 60_000 + 30_000), contextLength: 4096, parameterSize: "3.2B", quantization: "Q4_K_M" },
];
const UP = {
  url: "http://127.0.0.1:11434", readAt: NOW, server: "up", reason: null, version: "0.5.7",
  models: MODELS, modelsError: null, running: RUNNING, runningError: null,
};
const DOWN = { ...UP, server: "down", reason: "the connection was refused", version: null, models: null, running: null };

const backend = (state: unknown): Record<string, Handler> => ({ "state.read": () => state });
const failing = (message: string): Handler => () => { throw new Error(message); };
/** Plain spaces for `Intl`'s no-break ones, and one space where the fake shell joins inline pieces (`ui-code`). */
const nbsp = (t: string) => t.replace(/[  ]/g, " ").replace(/ {2,}/g, " ").replace(/ ([.,])/g, "$1");

let shell: FakeShell;

async function start(view: "ollama" | "panel", handlers: Record<string, Handler>, context: Record<string, unknown> = {}) {
  shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import(`../views/${view}.ts`);
  shell.init(view === "panel" ? "dashboard.panel" : "shell.tab", context);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const text = () => nbsp(shell.text());
/** The props of a place's muted "… not loaded" line. */
const MUTED = { emphasis: "low", size: "small" };
const errors = (): string => [...shell.all("ui-error-state").map((n) => String(n.props.title)), ...shell.sent("toast").filter((m) => m.tone === "danger").map((m) => String(m.text))].join("\n");
/** Each row of the table named `label`, its cells' texts. */
const rows = (label: string): string[][] => {
  const table = shell.one("ui-table", { label });
  return table.children.map((id) => shell.nodes.get(id)!).map((row) => row.children.map((c) => nbsp(shell.textOf(shell.nodes.get(c)!))));
};

describe("the Ollama tab", () => {
  it("draws the server, the models loaded now and the local models", async () => {
    await start("ollama", backend(UP));
    expect(shell.one("ui-status").props.state).toBe("succeeded");
    expect(text()).toContain("Running");
    expect(shell.textOf(shell.one("ui-kv-item", { label: "Version" }))).toBe("0.5.7");
    expect(shell.textOf(shell.one("ui-kv-item", { label: "Address" }))).toBe("http://127.0.0.1:11434");
    expect(rows("The models on this computer")).toEqual([
      ["llama3.2:latest", "3.2B", "Q4_K_M", "1.88 GB", "3 days ago"],
      ["nomic-embed-text:latest", "137M", "F16", "262 MB", "last mo."],
    ]);
    expect(text()).toContain("2 models · 2.14 GB on disk");
    const [loaded] = rows("The models loaded now");
    expect(loaded?.slice(0, 3)).toEqual(["llama3.2:latest 3.2B · Q4_K_M", "3.56 GB", "100% GPU"]);
    expect(shell.one("ui-time").props).toMatchObject({ mode: "relative", at: Date.parse(RUNNING[0]!.expiresAt) });
    expect(shell.calls.map((c) => c.handler)).toEqual(["state.read"]);
  });

  it("heads the page with its title, one time (\"Updated\", no seconds) and one Refresh", async () => {
    await start("ollama", backend(UP));
    expect(shell.one("ui-page-header").props).toMatchObject({ title: "Ollama", icon: "cpu" });
    expect(shell.textOf(shell.one("ui-page-meta"))).toMatch(/^Updated \d{1,2}:\d{2}( [AP]M)?$/);
    expect(shell.one("ui-page-toolbar").props.items).toEqual([{ key: "refresh", label: "Refresh", icon: "refresh-cw" }]);
    expect(shell.all("ui-heading").map((h) => shell.textOf(h))).toEqual(["Server", "Loaded now", "Local models"]);
  });

  it("names what is read while it loads", async () => {
    let answer: () => void = () => undefined;
    const gate = new Promise<void>((done) => { answer = done; });
    shell = new FakeShell({ "state.read": () => gate.then(() => UP) });
    shell.install();
    vi.resetModules();
    await import("../views/ollama.ts");
    shell.init("shell.tab", {});
    await vi.waitFor(() => expect(shell.all("ui-spinner").map((n) => n.props.label)).toEqual([
      "Reading the Ollama server…", "Reading the models loaded now…", "Reading Ollama's models…",
    ]));
    answer();
    await shell.settle();
    expect(shell.all("ui-spinner")).toHaveLength(0);
  });

  it("says Ollama is not running as not set up and no failure: how to start it, where to get it, and no list", async () => {
    await start("ollama", backend(DOWN));
    expect(shell.all("ui-status")).toEqual([]);
    expect(shell.one("ui-empty").props).toEqual({ title: "Ollama is not running", icon: "cpu", compact: true });
    const t = text();
    expect(t).toContain("Open the Ollama app, or run ollama serve in a terminal; if it is not installed, get it from ollama.com/download. Papote looks for it at http://127.0.0.1:11434.");
    expect(shell.all("ui-code").map((c) => shell.textOf(c))).toEqual(["ollama serve"]);
    expect(shell.byText("ui-link", "ollama.com/download").props.href).toBe("https://ollama.com/download");
    expect(shell.all("ui-text").some((n) => n.props.tone === "danger")).toBe(false);
    expect(shell.all("ui-table")).toHaveLength(0);
    expect(t).not.toMatch(/[{}]/);
  });

  it("tells a sandbox refusal and another server apart from Ollama not running", async () => {
    await start("ollama", backend({ ...DOWN, server: "refused", reason: "refused by the Papote sandbox: not granted" }));
    expect(text()).toContain("Papote's sandbox refused to reach http://127.0.0.1:11434: refused by the Papote sandbox: not granted.");
    expect(text()).not.toContain("Ollama is not running");
    await start("ollama", backend({ ...DOWN, server: "error", reason: "HTTP 404" }));
    expect(text()).toContain("Not Ollama");
    expect(text()).toContain("Something answered at http://127.0.0.1:11434, but not as Ollama does: HTTP 404");
  });

  it("keeps the other list when one fails", async () => {
    await start("ollama", backend({ ...UP, models: null, modelsError: "Ollama's /api/tags answered HTTP 500" }));
    expect(errors()).toBe("Could not read the local models: Ollama's /api/tags answered HTTP 500.");
    expect(rows("The models loaded now")).toHaveLength(1);
    // In its place, muted, what is missing and Retry: never the error state.
    expect(shell.byText("ui-text", "Local models not loaded").props).toEqual(MUTED);
    expect(shell.all("ui-error-state")).toEqual([]);
    await start("ollama", backend({ ...UP, running: null, runningError: "HTTP 500" }));
    expect(shell.byText("ui-text", "Models in memory not loaded").props).toEqual(MUTED);
    expect(rows("The models on this computer")).toHaveLength(2);
  });

  it("says when no model is pulled and none is loaded", async () => {
    await start("ollama", backend({ ...UP, models: [], running: [] }));
    expect(shell.one("ui-empty").props.title).toBe("No model yet");
    expect(text()).toContain("Pull one in a terminal, for instance ollama pull llama3.2.");
    expect(text()).toContain("No model is loaded.");
    expect(text()).not.toMatch(/[{}]/);
  });

  it("says when the backend could not be asked", async () => {
    await start("ollama", { "state.read": failing("the plugin stopped") });
    expect(errors()).toBe("Could not ask the plugin's backend: the plugin stopped.");
    expect(shell.byText("ui-text", "Ollama's state not loaded").props).toEqual(MUTED);
    // Refresh asks again: the same failure is told again.
    shell.event(shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    await shell.settle();
    expect(shell.sent("toast").filter((m) => m.tone === "danger")).toHaveLength(2);
  });

  it("reads again on Refresh, the button disabled meanwhile", async () => {
    await start("ollama", backend(UP));
    const bar = shell.one("ui-page-toolbar");
    shell.event(bar, "press", { key: "refresh" });
    await shell.settle();
    expect(shell.calls.map((c) => c.handler)).toEqual(["state.read", "state.read"]);
    const disabled = (v: unknown) => Array.isArray(v) && (v[0] as { disabled?: boolean }).disabled === true;
    expect(shell.records.some((r) => r.op === "prop" && r.id === bar.id && r.name === "items" && disabled(r.value))).toBe(true);
    expect(bar.props.items).toEqual([{ key: "refresh", label: "Refresh", icon: "refresh-cw" }]);
  });

  it("draws again when the locale changes", async () => {
    await start("ollama", backend(UP));
    shell.init("shell.tab", {}, "regular", "fr-FR");
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(text()).toContain("1,88 Go");
  });
});

describe("the Ollama panel", () => {
  it("at one column: up, the version, the models and what is loaded", async () => {
    await start("panel", backend(UP), { columns: 1 });
    expect(shell.one("ui-status").props.state).toBe("succeeded");
    const t = text();
    expect(t).toContain("v0.5.7");
    expect(t).toContain("2 models · 2.14 GB on disk");
    expect(t).toContain("Loaded now");
    expect(t).toContain("llama3.2:latest 3.56 GB · 100% GPU");
    expect(shell.all("ui-grid")).toHaveLength(0);
    // The tab is hidden until the person turns it on: the panel links to none.
    expect(shell.all("ui-link")).toEqual([]);
  });

  it("at two columns: the summary and the models loaded now side by side", async () => {
    await start("panel", backend(UP), { columns: 2 });
    expect(shell.one("ui-grid").props).toMatchObject({ columns: 2, fold: false });
  });

  it("heads both columns alike, at the default level, which the Dashboard's slot puts under the panel's h3 title", async () => {
    for (const columns of [1, 2]) {
      await start("panel", backend(UP), { columns });
      // The panel sends no level: the Dashboard's `headingOffset` of 2 makes them h4. No small label beside a heading.
      expect(shell.all("ui-heading").map((h) => `${String(h.props.level ?? "default")} ${shell.textOf(h)}`)).toEqual(["default Server", "default Loaded now"]);
      expect(shell.all("ui-kv")).toEqual([]);
    }
  });

  it("says Ollama is not running as not set up, in one line with how to start it and where to get it, with no list", async () => {
    await start("panel", backend(DOWN), { columns: 1 });
    expect(shell.one("ui-status").props).toEqual({ state: "warning" });
    const t = text();
    expect(t).toContain("Not set up");
    expect(t).toContain("Ollama is not running: open the Ollama app or run ollama serve. Not installed? Get it from ollama.com/download.");
    expect(shell.all("ui-link").map((l) => l.props.href)).toEqual(["https://ollama.com/download"]);
    expect(t).not.toContain("Loaded now");
  });

  it("says in a sentence when no model is loaded", async () => {
    await start("panel", backend({ ...UP, running: [] }), { columns: 1 });
    expect(text()).toContain("Loaded now No model is loaded.");
  });

  it("says the backend could not be asked in its place, muted with Retry, and reads again on Retry", async () => {
    let fail = true;
    await start("panel", { "state.read": () => { if (fail) throw new Error("the plugin stopped"); return UP; } }, { columns: 2 });
    expect(errors()).toBe("Could not ask the plugin's backend: the plugin stopped.");
    expect(shell.byText("ui-text", "Ollama's state not loaded").props).toEqual(MUTED);
    fail = false;
    shell.event(shell.byText("ui-button", "Retry"), "press");
    await shell.settle();
    expect(text()).toContain("2 models · 2.14 GB on disk");
  });

  it("redraws when the dashboard gives it another width", async () => {
    await start("panel", backend(UP), { columns: 1 });
    shell.context({ columns: 2 });
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.all("ui-grid")).toHaveLength(1);
  });
});
