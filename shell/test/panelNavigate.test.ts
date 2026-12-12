// @vitest-environment jsdom
// A view lent to another plugin's slot (a Dashboard panel, wiki: Dashboard plugin, "How a panel is
// drawn"): its `init` carries its workspace and its own plugin, as a tab's does, and its
// `navigate { route }` moves the address itself, never through the hosting view: to its own
// plugin's tab, to another page of the workspace, or to its plugin's settings page.

import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { ROOT_ID } from "@papote/plugin";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { NavigateMessage } from "../src/plugins/protocol";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { FakeWorker } from "./fakes";

interface World {
  snapshot: PluginsSnapshot | undefined;
  workers: { plugin: string; worker: FakeWorker }[];
  moves: { to: string; replace: boolean }[];
}
const world = vi.hoisted((): World => ({ snapshot: undefined, workers: [], moves: [] }));

vi.mock("../src/state/router", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/router")>()),
  navigate: (to: string, options: { replace?: boolean } = {}) => { world.moves.push({ to, replace: options.replace === true }); },
}));
vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  workspaces: { status: "ready", error: null, list: [{ slug: "dev", name: "Development" }] },
}));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: world.snapshot }),
  viewDeps: (workspace: string, plugin: string): RuntimeDeps => ({
    load: () => Promise.resolve("// view"),
    spawn: () => { const worker = new FakeWorker(); world.workers.push({ plugin, worker }); return worker; },
    call: () => Promise.resolve(null),
    setTimer: () => 1,
    clearTimer: () => undefined,
    later: () => undefined,
    workspace,
  }),
  listenToViewEvents: () => () => undefined,
  reloadsOf: () => 0,
  forgetViews: () => undefined,
}));

const { RemoteView } = await import("../src/ui/plugins/RemoteView");

function grant(plugin: string): PluginGrant {
  return { plugin, version: "1.0.0", permissions: {} as PluginGrant["permissions"], programPaths: {},
    programChecks: [], backend: "wasm", componentSha256: null, addedAt: 1, allowedTools: [], power: false };
}

function pluginView(id: string, name: string, extra: Partial<PluginView>): PluginView {
  return {
    id, name, version: "1.0.0", description: "", added: grant(id), state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [], commands: [],
    menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {},
    ...extra,
  };
}

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  world.workers = [];
  world.moves = [];
});

const flush = async () => { for (let i = 0; i < 8; i++) await new Promise((r) => setTimeout(r, 0)); };

/** The Dashboard's tab, holding one `ui-slot` that runs Acme's `runs` panel; answers the two workers and the tab's own moves. */
async function drawDashboard() {
  world.snapshot = {
    plugins: {
      dashboard: pluginView("dashboard", "Dashboard", { tabs: [{ id: "dashboard", title: "Dashboard", view: "views/dashboard.js" }] }),
      acme: pluginView("acme", "Acme", {
        tabs: [{ id: "acme", title: "Acme", view: "views/acme.js" }],
        slotViews: [{ slot: "dashboard.panel", id: "runs", title: "Runs", view: "views/panel.js" }],
      }),
    },
  };
  const hostMoves: NavigateMessage[] = [];
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(RemoteView, {
    workspace: "dev", plugin: "dashboard", pluginName: "Dashboard", path: "views/dashboard.js", viewId: "dashboard", slot: "shell.tab",
    context: { tab: "dashboard", path: [], query: {} }, onNavigate: (m: NavigateMessage) => { hostMoves.push(m); },
  }), host);
  await flush();
  const tab = world.workers.find((w) => w.plugin === "dashboard")?.worker;
  if (!tab) throw new Error("the dashboard's view did not start");
  tab.emit({ t: "mutations", records: [{ op: "insert", parent: ROOT_ID, index: 0, node: {
    id: "s1", kind: "element", tag: "ui-slot", events: [], children: [],
    props: { slot: "dashboard.panel", contribution: "acme.runs", context: { instance: "p_1", dashboard: "d_1", columns: 2, rows: "3", config: {} } },
  } }] });
  await flush();
  const panel = world.workers.find((w) => w.plugin === "acme")?.worker;
  if (!panel) throw new Error("the lent panel did not start");
  return { tab, panel, hostMoves, host };
}

describe("a Dashboard panel lent by another plugin", () => {
  it("is told its workspace and its own plugin in init, as the hosting tab is", async () => {
    const { tab, panel, host } = await drawDashboard();
    expect(host.querySelector('[data-slot="dashboard.panel"]')?.getAttribute("data-slot-state")).toBe("hosted");
    expect(tab.posted[0]).toMatchObject({ t: "init", slot: "shell.tab", workspace: { slug: "dev", name: "Development" }, plugin: "dashboard" });
    expect(panel.posted[0]).toMatchObject({
      t: "init", slot: "dashboard.panel", workspace: { slug: "dev", name: "Development" }, plugin: "acme",
      context: { instance: "p_1", dashboard: "d_1" },
    });
  });

  it("moves the address to its own tab, another page, or its plugin's settings, never through the host", async () => {
    const { panel, hostMoves } = await drawDashboard();
    panel.emit({ t: "navigate", route: "/w/dev/acme/runs/r1" });
    panel.emit({ t: "navigate", route: "papote:acme/runs/r2?line=3", replace: true });
    panel.emit({ t: "navigate", route: "/w/dev/files/src/main.rs" });
    panel.emit({ t: "navigate", route: "papote:settings/plugins/acme#setting-token" });
    panel.emit({ t: "navigate", route: "/settings/plugins/acme?ws=dev#setting-token" });
    expect(world.moves).toEqual([
      { to: "/w/dev/acme/runs/r1", replace: false },
      { to: "/w/dev/acme/runs/r2?line=3", replace: true },
      { to: "/w/dev/files/src/main.rs", replace: false },
      { to: "/settings/plugins/acme?ws=dev#setting-token", replace: false },
      { to: "/settings/plugins/acme?ws=dev#setting-token", replace: false },
    ]);
    expect(hostMoves).toEqual([]);
    expect(panel.posted.filter((m) => (m as { t: string }).t === "error")).toEqual([]);
  });

  it("ignores a panel's path and query, a tab's alone, and answers a route out of the app with bad-navigate", async () => {
    const { panel, hostMoves } = await drawDashboard();
    panel.emit({ t: "navigate", path: ["elsewhere"] });
    panel.emit({ t: "navigate", route: "https://evil.example/" });
    expect(world.moves).toEqual([]);
    expect(hostMoves).toEqual([]);
    expect(panel.posted.at(-1)).toMatchObject({ t: "error", code: "bad-navigate" });
  });
});
