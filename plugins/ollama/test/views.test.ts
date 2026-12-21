// The tab and the panel against a stand-in shell and backend: what they draw when Ollama runs,
// when it does not, when the sandbox refuses or something else answers, and when one list fails.

import { describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler } from "./fakeShell.ts";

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
const errors = (): string => shell.all("ui-error-state").map((n) => String(n.props.title)).join("\n");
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

  it("heads the page with its title, when it was read, and Refresh", async () => {
    await start("ollama", backend(UP));
    expect(shell.one("ui-page-header").props).toMatchObject({ title: "Ollama", icon: "cpu" });
    expect(shell.textOf(shell.one("ui-page-meta"))).toMatch(/^Read at /);
    expect(shell.all("ui-heading").map((h) => shell.textOf(h))).toEqual(["Server", "Loaded now", "Local models"]);
  });

  it("says Ollama is not running, how to start it, and draws no list", async () => {
    await start("ollama", backend(DOWN));
    expect(shell.one("ui-status").props.state).toBe("failed");
    const t = text();
    expect(t).toContain("Not running");
    expect(t).toContain("Ollama is not running.");
    expect(t).toContain("Open the Ollama app, or run ollama serve in a terminal. Papote looks for it at http://127.0.0.1:11434.");
    expect(shell.all("ui-code").map((c) => shell.textOf(c))).toEqual(["ollama serve"]);
    expect(t).toContain("Why: the connection was refused");
    expect(shell.all("ui-table")).toHaveLength(0);
    expect(shell.textOf(shell.one("ui-kv-item", { label: "Version" }))).toBe("Not said");
  });

  it("tells a sandbox refusal and another server apart from Ollama not running", async () => {
    await start("ollama", backend({ ...DOWN, server: "refused", reason: "refused by the Papote sandbox: not granted" }));
    expect(text()).toContain("Papote's sandbox refused to reach http://127.0.0.1:11434: refused by the Papote sandbox: not granted");
    expect(text()).not.toContain("Ollama is not running.");
    await start("ollama", backend({ ...DOWN, server: "error", reason: "HTTP 404" }));
    expect(text()).toContain("Not Ollama");
    expect(text()).toContain("Something answered at http://127.0.0.1:11434, but not as Ollama does: HTTP 404");
  });

  it("keeps the other list when one fails", async () => {
    await start("ollama", backend({ ...UP, models: null, modelsError: "Ollama's /api/tags answered HTTP 500" }));
    expect(errors()).toBe("Could not read the local models: Ollama's /api/tags answered HTTP 500");
    expect(rows("The models loaded now")).toHaveLength(1);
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
    expect(errors()).toBe("Could not ask the plugin's backend: the plugin stopped");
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
    expect(nbsp(shell.textOf(shell.one("ui-kv-item", { label: "Models" })))).toBe("2 models · 2.14 GB");
    expect(t).toContain("Loaded now");
    expect(t).toContain("llama3.2:latest 3.56 GB · 100% GPU");
    expect(shell.all("ui-grid")).toHaveLength(0);
    expect(shell.all("ui-link").some((l) => l.props.href === "papote:ollama")).toBe(true);
  });

  it("at two columns: the summary and the models loaded now side by side", async () => {
    await start("panel", backend(UP), { columns: 2 });
    expect(shell.one("ui-grid").props).toMatchObject({ columns: 2, fold: false });
  });

  it("stacks the summary's label over its value at one column, so the size never breaks before its unit, and sets them inline from two", async () => {
    await start("panel", backend(UP), { columns: 1 });
    expect(shell.one("ui-kv").props).toMatchObject({ label: "Server", layout: "stacked" });
    for (const columns of [2, 4]) {
      await start("panel", backend(UP), { columns });
      expect(shell.one("ui-kv").props).toMatchObject({ label: "Server", layout: "inline" });
    }
    await start("panel", backend(UP), { columns: 2 });
    shell.context({ columns: 1 });
    await shell.settle();
    expect(shell.one("ui-kv").props.layout).toBe("stacked");
  });

  it("heads the models loaded now at the default level, which the Dashboard's slot puts under the panel's h3 title", async () => {
    for (const columns of [1, 2]) {
      await start("panel", backend(UP), { columns });
      // The panel sends no level: the Dashboard's `headingOffset` of 2 makes it an h4.
      expect(shell.all("ui-heading").map((h) => `${String(h.props.level ?? "default")} ${shell.textOf(h)}`)).toEqual(["default Loaded now"]);
    }
  });

  it("says Ollama is not running, with no list", async () => {
    await start("panel", backend(DOWN), { columns: 1 });
    const t = text();
    expect(t).toContain("Not running");
    expect(t).toContain("Ollama is not running.");
    expect(t).not.toContain("Loaded now");
    expect(t).not.toContain("Why:");
  });

  it("says None when no model is loaded", async () => {
    await start("panel", backend({ ...UP, running: [] }), { columns: 1 });
    expect(text()).toContain("Loaded now None");
  });

  it("redraws when the dashboard gives it another width", async () => {
    await start("panel", backend(UP), { columns: 1 });
    shell.context({ columns: 2 });
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(shell.all("ui-grid")).toHaveLength(1);
  });
});
