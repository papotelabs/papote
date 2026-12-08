// @vitest-environment jsdom
// Where RemoteView runs a plugin's view (wiki: Plugin sandbox › The page runtime): a `"runtime": "page"` entry
// in the page only when the plugin's grant records `power` and Papote is not in safe mode; in safe
// mode its place says it is off and nothing of it runs; any other entry in a worker. The page
// view's failure is the worker view's line, with Reload.

import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { PageDeps } from "../src/plugins/pageRuntime";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { viewRunnerOf } from "../src/plugins/pageEntry";
import { FakeWorker } from "./fakes";

interface World {
  snapshot: PluginsSnapshot | undefined;
  safe: boolean;
  spawned: number;
  mounted: number;
  mount: (root: unknown, ctx: unknown) => unknown;
}
const world = vi.hoisted((): World => ({ snapshot: undefined, safe: false, spawned: 0, mounted: 0, mount: () => undefined }));

vi.mock("../src/state/safeMode", () => ({ safeMode: () => world.safe }));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: world.snapshot }),
  viewDeps: (): RuntimeDeps => ({
    load: () => Promise.resolve("// view"),
    spawn: () => { world.spawned += 1; return new FakeWorker(); },
    call: () => Promise.resolve(null),
    setTimer: () => 1,
    clearTimer: () => undefined,
    later: () => undefined,
  }),
  pageDeps: (_w: string, plugin: string): PageDeps => ({
    load: () => Promise.resolve("export function mount() {}"),
    moduleUrl: () => "blob:papote/page",
    importModule: () => Promise.resolve({ mount: (root: unknown, ctx: unknown) => { world.mounted += 1; return world.mount(root, ctx); } }),
    call: () => Promise.resolve(null),
    plugin,
  }),
  listenToViewEvents: () => () => undefined,
  reloadsOf: () => 0,
  forgetViews: () => undefined,
}));

const { RemoteView } = await import("../src/ui/plugins/RemoteView");

function grant(power: boolean): PluginGrant {
  return { plugin: "board", version: "1.0.0", permissions: {} as PluginGrant["permissions"], programPaths: {},
    programChecks: [], backend: "wasm", componentSha256: null, addedAt: 1, allowedTools: [], power };
}

function snapshot(power: boolean, runtime: "page" | undefined): PluginsSnapshot {
  const view: PluginView = {
    id: "board", name: "Board", version: "1.0.0", description: "", added: grant(power), state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [{ id: "board", title: "Board", view: "views/board.js", ...(runtime ? { runtime } : {}) }],
    status: [], cards: [], panes: [], commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [],
    ui: null, frames: {},
  };
  return { plugins: { board: view } };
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
  world.spawned = 0;
  world.mounted = 0;
  world.safe = false;
  world.mount = () => undefined;
});

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };

function draw(): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(RemoteView, {
    workspace: "w", plugin: "board", pluginName: "Board", path: "views/board.js", viewId: "board", slot: "shell.tab", context: {},
  }), host);
  return host;
}

describe("RemoteView's choice of runtime", () => {
  it("runs a page entry of a power plugin in the page", async () => {
    world.snapshot = snapshot(true, "page");
    const host = draw();
    await flush();
    expect(world.mounted).toBe(1);
    expect(world.spawned).toBe(0);
    expect(host.querySelector("papote-view")).not.toBeNull();
    expect(host.querySelector('[data-view-runtime="page"]')?.getAttribute("data-view-state")).toBe("drawn");
  });

  it("runs a page entry of a grant without power in a worker", async () => {
    world.snapshot = snapshot(false, "page");
    draw();
    await flush();
    expect(world.mounted).toBe(0);
    expect(world.spawned).toBe(1);
  });

  it("runs a worker entry in a worker, power or not", async () => {
    world.snapshot = snapshot(true, undefined);
    draw();
    await flush();
    expect(world.mounted).toBe(0);
    expect(world.spawned).toBe(1);
  });

  it("runs nothing of a page entry in safe mode, and says so in its place", async () => {
    world.snapshot = snapshot(true, "page");
    world.safe = true;
    const host = draw();
    await flush();
    expect(world.mounted).toBe(0);
    expect(world.spawned).toBe(0);
    expect(host.textContent).toContain("Safe mode: Board's view is off.");
  });

  it("shows a page view's failure with Reload, and mounts it again on Reload", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    world.snapshot = snapshot(true, "page");
    world.mount = () => { throw new Error("no canvas"); };
    const host = draw();
    await flush();
    const failed = host.querySelector("[role=alert]");
    expect(failed?.textContent).toContain("Board's view failed");
    expect(failed?.textContent).toContain("no canvas");
    expect(host.querySelector("papote-view")).toBeNull();
    world.mount = () => undefined;
    host.querySelector<HTMLElement>('[data-action="reload-view"]')?.click();
    await flush();
    expect(world.mounted).toBe(2);
    expect(host.querySelector("[role=alert]")).toBeNull();
    expect(host.querySelector("papote-view")).not.toBeNull();
  });
});

describe("viewRunnerOf", () => {
  it("reads a lent view's runtime and shadow", () => {
    const s = snapshot(true, undefined);
    const board = s.plugins.board as PluginView;
    board.slotViews = [{ slot: "dashboard.panel", id: "chart", view: "c.js", runtime: "page", shadow: false }];
    expect(viewRunnerOf(s, "board", "dashboard.panel", "chart", false)).toEqual({ kind: "page", shadow: false });
    expect(viewRunnerOf(s, "board", "dashboard.panel", "other", false)).toEqual({ kind: "worker" });
    expect(viewRunnerOf(s, "constructor", "shell.tab", "board", false)).toEqual({ kind: "worker" });
    expect(viewRunnerOf(undefined, "board", "shell.tab", "board", false)).toEqual({ kind: "worker" });
  });
});
