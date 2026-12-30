// The Docker tab against a stand-in shell and a fake backend (no Docker engine): the three views, the
// engine missing or stopped as an answer, the logs with the place of Debug with agent, and the graph.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import "./loadTab.ts";

let shell: FakeShell;

const container = { id: "c1", name: "shop-web-1", image: "web:1", state: "running", status: "Up 2 minutes", ports: "8080->80", composeProject: "shop", service: "web", health: null, inProject: true };

function backend(overrides: Record<string, Handler> = {}): Record<string, Handler> {
  return {
    settings: () => ({ refreshSeconds: 300, scanSeconds: 20, sharedCallers: 6, logLines: 200 }),
    files: () => ({
      dockerfiles: [{ path: "web/Dockerfile", stages: [{ image: "node:22", name: "build" }, { image: "nginx" }], exposes: ["80"] }],
      composeFiles: [{ path: "compose.yaml", services: [{ name: "web", line: 2, build: "./web" }, { name: "db", line: 6, image: "postgres:16" }] }],
      problems: [],
    }),
    containers: () => ({ state: "available", containers: [container] }),
    upRuns: () => [],
    actions: () => [],
    scanState: () => [],
    logs: () => ({ lines: [{ stream: "stdout", text: "listening" }, { stream: "stderr", text: "ECONNREFUSED db:5432" }] }),
    connections: () => ({
      state: "available",
      projects: ["shop"],
      project: "shop",
      services: [{ name: "web", image: "web:1", state: "running" }, { name: "db", image: "postgres:16", state: "running" }],
      links: [{ from: "web", to: "db", source: "env", port: 5432, keys: ["DB_HOST"] }],
      notes: [],
      scan: null,
    }),
    ...overrides,
  };
}

async function start(handlers: Record<string, Handler> = backend()): Promise<void> {
  shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function press(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** Opens a tab of the head. */
const goTab = (key: string) => press(shell.one("ui-tabs"), "select", { key });
/** The Connections page's toolbar, under the tabs. */
const connectionsBar = () => shell.one("ui-page-toolbar", { label: "Connections" });
/** Presses an entry of the Connections toolbar (a scan, Copy as Mermaid). */
const scanTool = (key: string) => press(connectionsBar(), "press", { key });

beforeEach(() => {
  vi.useRealTimers();
});

// Disposes each test's tab, as the shell does when it closes it: its poller stops. Left running, a tab
// following an action (a read every 2 s) redrew into a later test's shell, over that test's tree.
afterEach(async () => {
  shell.post({ t: "dispose" });
  await shell.settle();
});

describe("the Containers view", () => {
  it("lists the workspace's containers with their state and the way to read their logs", async () => {
    await start();
    expect(shell.text()).toContain("shop-web-1");
    expect(shell.text()).toContain("running");
    expect(shell.text()).toContain("web:1 shop/web 8080->80 Up 2 minutes");
    shell.byText("ui-button", "Logs");
  });

  it("draws Docker not set up as one state on Containers and Connections, with the one link that cures it", async () => {
    const missing = { state: "missing", command: "docker", message: "The Docker plugin may not run docker yet: it was not found when the plugin was added to this workspace." };
    await start(backend({ containers: () => missing, connections: () => missing }));
    const state = { title: "Docker is not set up", icon: "container" };
    expect(shell.one("ui-empty").props).toMatchObject({ ...state, text: "Papote has not found Docker or Podman for this plugin. Install one, then press Detect again on Docker's plugin page." });
    expect(shell.all("ui-link").map((n) => [n.props.href, shell.textOf(n)])).toEqual([["papote:settings/marketplace/docker#detect-programs", "Open Docker's plugin page"]]);
    // No list, so nothing to show every container of; a state, so no red and no toast.
    expect(shell.all("ui-checkbox")).toEqual([]);
    await goTab("connections");
    expect(shell.one("ui-empty").props).toMatchObject(state);
    expect(shell.all("ui-link")).toHaveLength(1);
    expect([...shell.all("ui-text", { tone: "danger" }), ...shell.all("ui-callout"), ...shell.sent("toast")]).toEqual([]);
    await goTab("files");
    expect(shell.text()).toContain("build: node:22 → nginx · exposes 80");
  });

  it("sends a wrong Docker command setting to that setting", async () => {
    await start(backend({ containers: () => ({ state: "missing", command: "dockr", message: "The Docker command setting names dockr; this plugin can run only docker or podman." }) }));
    expect(shell.one("ui-link").props.href).toBe("papote:settings/plugins/docker#setting-command");
  });

  it("draws a stopped engine as one state on both, and asks the engine afresh only on Read again", async () => {
    const stopped = { state: "unavailable", message: "the daemon is not running" };
    await start(backend({ containers: () => stopped, connections: () => stopped }));
    const state = { title: "Docker is not running", text: "the daemon is not running", icon: "container" };
    expect(shell.one("ui-empty").props).toMatchObject(state);
    expect(shell.all("ui-status", { state: "error" })).toEqual([]);
    await goTab("connections");
    expect(shell.one("ui-empty").props).toMatchObject(state);
    expect(shell.all("ui-text", { tone: "danger" })).toEqual([]);
    await press(shell.one("ui-page-toolbar", { label: "Docker actions" }), "press", { key: "refresh" });
    const asked = (handler: string) => shell.calls.filter((c) => c.handler === handler).map((c) => c.args);
    expect(asked("containers")).toEqual([{ all: false }]);
    expect(asked("connections")).toEqual([{}, { fresh: true }]);
  });

  it("shows a first read under way as an empty state with a spinner, and file links quietly", async () => {
    let answer: (value: unknown) => void = () => {};
    shell = new FakeShell(backend({ containers: () => new Promise((resolve) => { answer = resolve; }) }));
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.init();
    // The read is held: the shell cannot settle, so the state is waited for.
    await vi.waitFor(() => { expect(shell.calls.some((c) => c.handler === "containers")).toBe(true); });
    expect(shell.one("ui-empty").props.title).toBe("Reading the containers…");
    expect(shell.one("ui-spinner").props.label).toBe("Reading the containers…");
    answer({ state: "available", containers: [container] });
    await shell.settle();
    expect(shell.all("ui-empty")).toEqual([]);
    await goTab("files");
    expect(shell.all("ui-link").map((n) => [n.props.href, n.props.emphasis])).toEqual([["file:compose.yaml", "low"], ["file:web/Dockerfile", "low"]]);
  });
});

describe("Debug with agent", () => {
  it("opens the log and offers the place docker.log with the container and the last lines", async () => {
    await start();
    await press(shell.byText("ui-button", "Logs"));
    expect(shell.calls.some((c) => c.handler === "logs" && c.args.id === "c1")).toBe(true);
    const place = shell.one("ui-stack", { menu: "docker.log" });
    expect([...shell.walk(place.id)].some((n) => n.tag === "ui-page-header" && n.props.title === "Log of shop-web-1")).toBe(true);
    expect(place.props.menuContext).toEqual({ container: "shop-web-1", lines: "listening\nECONNREFUSED db:5432" });
  });

  it("offers nothing while the log is empty", async () => {
    await start(backend({ logs: () => ({ lines: [] }) }));
    await press(shell.byText("ui-button", "Logs"));
    expect(shell.all("ui-stack", { menu: "docker.log" })).toEqual([]);
    expect(shell.text()).toContain("It has written nothing.");
  });
});

describe("the Connections view", () => {
  it("draws the services as a graph, dashed when only configured, and focuses a node when pressed", async () => {
    await start();
    await goTab("connections");
    const graph = shell.one("ui-graph");
    expect((graph.props.nodes as { id: string }[]).map((n) => n.id)).toEqual(["web", "db"]);
    expect(graph.props.edges).toEqual([{ from: "web", to: "db", label: ":5432", tone: "neutral", dashed: true }]);
    await press(graph, "select", { id: "web" });
    expect(shell.one("ui-graph").props.selected).toBe("web");
    shell.one("ui-chip", { label: "Focus: web ✕" });
  });

  it("copies as Mermaid in a dialog and shows the table with where each link comes from", async () => {
    await start();
    await goTab("connections");
    await scanTool("mermaid");
    expect(shell.one("ui-code-block", { label: "Mermaid" }).props.text).toBe(['flowchart LR', '  s0["web"]', '  s1["db"]', "  s0 -.->|5432| s1"].join("\n"));
    await press(shell.one("ui-segmented", { label: "Show as" }), "change", { value: "table" });
    expect(shell.text()).toContain("web → db:5432");
    expect(shell.text()).toContain("configured (environment)");
    expect(shell.text()).toContain("DB_HOST");
  });

  it("starts a scan of the project and a single pass", async () => {
    await start(backend({ scan: () => ({}) }));
    await goTab("connections");
    expect((connectionsBar().props.items as { label: string }[]).map((i) => i.label)).toEqual(["Scan 20 s", "Single pass", "Longer (2 min)", "Copy as Mermaid…"]);
    await scanTool("scan");
    await scanTool("single");
    expect(shell.calls.filter((c) => c.handler === "scan").map((c) => c.args)).toEqual([{ project: "shop" }, { project: "shop", seconds: 0 }]);
  });
});

describe("what the review of 2026-12-07 found", () => {
  it("stops containers in the background: the call answers at once and the tab follows the action", async () => {
    let actions: unknown[] = [];
    await start(backend({
      stop: (args) => {
        actions = [{ kind: "stop", ids: args.ids, state: "running", startedAt: 1, endedAt: null, message: "Stopping 1 container…" }];
        return actions[0];
      },
      actions: () => actions,
    }));
    await press(shell.byText("ui-button", "Stop"));
    expect(shell.calls.filter((c) => c.handler === "stop").map((c) => c.args)).toEqual([{ ids: ["c1"] }]);
    expect(shell.text()).toContain("Stopping 1 container…");
    expect(shell.all("ui-callout")).toEqual([]);
  });

  it("takes a settings answer of another shape through asSettings, its defaults standing", async () => {
    await start(backend({ settings: () => ({ refreshSeconds: 0 }) }));
    await goTab("connections");
    expect((connectionsBar().props.items as { label: string }[])[0]?.label).toBe("Scan 20 s");
  });

  it("asks before bringing a compose file up the first time, naming the file and what compose may do", async () => {
    await start(backend({ up: () => ({ file: "compose.yaml", state: "running", startedAt: 1, output: "" }) }));
    await goTab("files");
    await press(shell.byText("ui-button", "Up"));
    expect(shell.calls.some((c) => c.handler === "up")).toBe(false);
    const confirm = shell.one("ui-confirm", { open: true });
    expect(String(confirm.props.text)).toContain("compose.yaml");
    expect(String(confirm.props.text)).toContain("mount");
    await press(confirm, "confirm");
    expect(shell.calls.filter((c) => c.handler === "up").map((c) => c.args)).toEqual([{ file: "compose.yaml" }]);
    await goTab("files");
    await press(shell.byText("ui-button", "Up"));
    expect(shell.calls.filter((c) => c.handler === "up")).toHaveLength(2);
  });

  it("shows a compose up's last lines one per line, without terminal escape sequences", async () => {
    const output = "Network shop_default  Creating\n\u001b[1A\u001b[2K Container shop-web-1  Started\n";
    await start(backend({ upRuns: () => [{ file: "compose.yaml", state: "done", startedAt: 1, endedAt: 2, output, message: null }] }));
    const texts = shell.all("ui-text").map((n) => shell.textOf(n));
    expect(texts).toContain("Network shop_default  Creating");
    expect(texts).toContain(" Container shop-web-1  Started");
    expect(texts.some((t) => t.includes("[1A") || t.includes("[2K"))).toBe(false);
  });
});

describe("the right-click menu of a graph node", () => {
  const items = (): Node[] => shell.all("ui-menu-item");
  const labels = (): unknown[] => items().map((i) => i.props.label);
  const choose = async (label: string) => press(items().find((i) => i.props.label === label) as Node, "select");

  it("offers the focus and the actions of its container, each closing the menu", async () => {
    await start();
    await goTab("connections");
    await press(shell.one("ui-graph"), "contextmenu", { key: "web", x: 4, y: 5 });
    expect(shell.one("ui-menu").props).toMatchObject({ open: true, at: { x: 4, y: 5 }, label: "Actions of web" });
    expect(labels()).toEqual(["Focus on it", "Logs", "Stop"]);
    await choose("Focus on it");
    shell.one("ui-chip", { label: "Focus: web ✕" });
    expect(shell.all("ui-menu")).toHaveLength(0);

    await press(shell.one("ui-graph"), "contextmenu", { key: "web", x: 1, y: 1 });
    expect(labels()[0]).toBe("Clear the focus");
    await choose("Stop");
    expect(shell.calls.filter((c) => c.handler === "stop").map((c) => c.args)).toEqual([{ ids: ["c1"] }]);

    await press(shell.one("ui-graph"), "contextmenu", { key: "web", x: 1, y: 1 });
    await choose("Logs");
    expect(shell.calls.some((c) => c.handler === "logs")).toBe(true);
    expect(shell.all("ui-tab").find((t) => t.props.current === true)?.props.label).toBe("Containers");
  });

  it("says a service has no container, and closes without acting", async () => {
    await start();
    await goTab("connections");
    await press(shell.one("ui-graph"), "contextmenu", { key: "db", x: 1, y: 1 });
    expect(labels()).toEqual(["Focus on it", "No container for it"]);
    expect(items().find((i) => i.props.label === "No container for it")?.props.disabled).toBe(true);
    await press(shell.one("ui-menu"), "close");
    expect(shell.all("ui-menu")).toHaveLength(0);
  });
});
