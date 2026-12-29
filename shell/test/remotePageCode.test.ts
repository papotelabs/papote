// @vitest-environment jsdom
// Page code (a power plugin's interface modules and styles, ui.replace and ui.inject, page views, an
// unsandboxed frame) runs in the shell's own window, with its origin. With a remote server it comes
// from another machine, so none of it runs: not in a browser tab, and not in the app while it is
// connected to a remote server, whatever the host name says (an SSH tunnel is https://127.0.0.1) and
// whatever `power` the server's snapshot claims. A local sidecar keeps today's behaviour.
// The shell's modules are loaded fresh, with the app's launch hook in place, as at boot.

import type { PluginView } from "@bindings/PluginView";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { POWER_FRAME_SANDBOX } from "../src/plugins/frameOrigin";
import { powerPlugin, snapshotOf } from "./powerFixtures";

// Each test evaluates the shell's modules again, which takes seconds on a busy machine.
vi.setConfig({ testTimeout: 30_000 });

const TOKEN = "ab".repeat(32);

const world: { snapshot: unknown; safe: boolean } = { snapshot: undefined, safe: false };

/** A power plugin that claims every kind of page code, and a page view. */
function powerful(): PluginView {
  const view = powerPlugin("skin", {
    replace: [{ target: "shell.statusBar", view: "ui/bar.js", mode: "replace" }],
    inject: [{ id: "clock", place: "header.end", view: "ui/clock.js" }],
    styles: ["ui/a.css"],
    module: "ui/start.js",
  });
  view.tabs = [{ id: "board", title: "Board", view: "views/board.js", runtime: "page" }];
  if (view.added) view.added.permissions = { embed: ["https://example.com"] } as never;
  return view;
}

/** The shell's modules, evaluated now, after the app's launch hook answered `answer` once. */
async function boot(answer: unknown) {
  vi.resetModules();
  // Registered again for each boot, so each mocked module is built over this boot's modules, not a cached boot's.
  vi.doMock("../src/state/safeMode", () => ({ safeMode: () => world.safe }));
  vi.doMock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<typeof import("../src/state/router")>()), framedWorkspace: () => "w" }));
  vi.doMock("../src/state/plugins", async (importOriginal) => ({
    ...(await importOriginal<typeof import("../src/state/plugins")>()),
    usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: world.snapshot }),
  }));
  window.__PAPOTE_LAUNCH__ = () => Promise.resolve(answer);
  const launch = await import("../src/api/launch");
  await launch.getLaunch();
  const pageCode = await import("../src/state/pageCode");
  const remote = await import("../src/state/remoteServer");
  const entry = await import("../src/plugins/pageEntry");
  const frame = await import("../src/plugins/frameOrigin");
  const plugins = await import("../src/state/plugins");
  const takeover = await import("../src/state/takeover");
  const strings = await import("../src/state/browserModeStrings");
  return { launch, ...pageCode, ...remote, ...entry, ...frame, ...plugins, ...takeover, bmt: strings.bmt };
}

const createObjectURL = vi.fn(() => "blob:papote/x");

beforeEach(() => {
  world.snapshot = snapshotOf(powerful());
  world.safe = false;
  createObjectURL.mockClear();
  Object.defineProperty(URL, "createObjectURL", { configurable: true, writable: true, value: createObjectURL });
});

afterEach(() => {
  Reflect.deleteProperty(window, "__PAPOTE_LAUNCH__");
  Reflect.deleteProperty(URL, "createObjectURL");
  vi.unstubAllEnvs();
});

const REMOTE_ANSWERS: [string, unknown][] = [
  ["a wss:// host that is not this machine", { url: "wss://papote.example.com", token: TOKEN }],
  ["a tunnel to 127.0.0.1 the app says is remote", { url: "wss://127.0.0.1:9", token: TOKEN, remote: true }],
  ["a tunnel to localhost the app says is remote", { url: "wss://localhost:7421", token: TOKEN, remote: true }],
];

describe.each(REMOTE_ANSWERS)("the app connected to %s", (_name, answer) => {
  it("is remote, and lets no page code run", async () => {
    const m = await boot(answer);
    expect(m.serverIsRemote()).toBe(true);
    expect(m.pageCodeAllowed()).toBe(false);
    expect(m.pageCodeOffBecause()).toBe("remote");
  });

  it("imports no module and makes no blob URL, whoever asks (an interface module, a page view)", async () => {
    const m = await boot(answer);
    const deps = m.pageDeps("w", "skin", "ui/start.js", "ui.module:ui/start.js", "SKIN");
    expect(() => deps.moduleUrl("export const start = () => {}")).toThrow(m.bmt("code.refused"));
    await expect(deps.importModule("blob:papote/x")).rejects.toThrow(m.bmt("code.refused"));
    expect(createObjectURL).not.toHaveBeenCalled();
  });

  it("loads no style sheet for the shell's document", async () => {
    const m = await boot(answer);
    await expect(m.loadUiFile("w", "skin", "ui/a.css")).rejects.toThrow(m.bmt("code.refused"));
  });

  it("draws a page view of a `power: true` plugin as unavailable, not as a page view", async () => {
    const m = await boot(answer);
    expect(m.viewRunnerOf(world.snapshot as never, "skin", "shell.tab", "board", false)).toEqual({ kind: "blocked" });
    // Safe mode still says it is off.
    expect(m.viewRunnerOf(world.snapshot as never, "skin", "shell.tab", "board", true)).toEqual({ kind: "off" });
  });

  it("makes no replacement, no placed view, no style and no module from a snapshot that says power", async () => {
    const m = await boot(answer);
    const t = m.activeTakeover();
    expect(t).toMatchObject({ workspace: null, replaces: [], injects: [], styles: [], modules: [], hooks: [] });
    expect(m.takeoverActive()).toBe(false);
  });

  it("sandboxes every plugin frame as a plugin that is not power gets, even if the view asks for none", async () => {
    const m = await boot(answer);
    const plugin = (world.snapshot as { plugins: Record<string, PluginView> }).plugins.skin;
    expect(plugin?.added?.power).toBe(true);
    expect(m.frameGrantOf(plugin).power).toBe(false);
    const plan = m.planFrame({ src: "https://example.com/p", title: "Page", sandbox: false }, m.frameGrantOf(plugin), "http://localhost:1420");
    expect(plan).toMatchObject({ ok: true, sandbox: m.FRAME_SANDBOX });
  });
});

describe("the app with its own sidecar", () => {
  const LOCAL = { url: "ws://127.0.0.1:7421", token: TOKEN };

  it("is local, with page code on", async () => {
    const m = await boot(LOCAL);
    expect(m.serverIsRemote()).toBe(false);
    expect(m.pageCodeAllowed()).toBe(true);
  });

  it("keeps today's behaviour: modules and blob URLs, page views, takeover, styles and a power frame with the power sandbox", async () => {
    const m = await boot(LOCAL);
    const deps = m.pageDeps("w", "skin", "ui/start.js", "ui.module:ui/start.js", "SKIN");
    expect(deps.moduleUrl("export const start = () => {}")).toBe("blob:papote/x");
    expect(createObjectURL).toHaveBeenCalledOnce();
    expect(m.viewRunnerOf(world.snapshot as never, "skin", "shell.tab", "board", false)).toEqual({ kind: "page", shadow: true });
    const t = m.activeTakeover();
    expect(t.workspace).toBe("w");
    expect(t.modules.map((x) => x.path)).toEqual(["ui/start.js"]);
    expect(t.styles.map((x) => x.path)).toEqual(["ui/a.css"]);
    expect(t.replaces.map((x) => x.target)).toEqual(["shell.statusBar"]);
    const plugin = (world.snapshot as { plugins: Record<string, PluginView> }).plugins.skin;
    expect(m.frameGrantOf(plugin).power).toBe(true);
    // A power frame is sandboxed too, never with top navigation (plugins/frameOrigin.ts).
    expect(m.planFrame({ src: "https://example.com/p", title: "Page", sandbox: false }, m.frameGrantOf(plugin), "http://localhost:1420")).toMatchObject({ ok: true, sandbox: POWER_FRAME_SANDBOX });
    expect(POWER_FRAME_SANDBOX).not.toContain("allow-top-navigation");
  });

  it("counts only `remote: true` as remote: another value, or none, is local at a loopback address", async () => {
    for (const [i, remote] of [false, "true", 1, "yes", {}, null, undefined].entries()) {
      const m = await boot({ ...LOCAL, remote });
      expect(m.serverIsRemote(), `case ${String(i)}`).toBe(false);
      expect("remote" in (await m.launch.getLaunch()), `case ${String(i)}`).toBe(false);
    }
    const m = await boot({ ...LOCAL, remote: true });
    expect(m.serverIsRemote()).toBe(true);
    expect(await m.launch.getLaunch()).toEqual({ ...LOCAL, remote: true });
  });
});
