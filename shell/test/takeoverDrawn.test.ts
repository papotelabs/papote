// @vitest-environment jsdom
// Power plugins' interface changes as drawn (wiki: Plugin sandbox › Changing the interface): a Replaceable draws the
// plugin's page view, or wraps the shell's own view in it, and gives the shell's view back when the
// plugin is switched off, removed, or its view throws; a component replaced in a worker view, and
// its fallback; views placed per place; style sheets added and removed; modules started and ended
// with the plugin. In safe mode none of it loads.

import type { PapoteHost } from "@papote/plugin/page";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createComponent, createSignal, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { PageContext } from "@papote/plugin/page";
import type { PageDeps } from "../src/plugins/pageRuntime";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { FakeWorker } from "./fakes";
import { powerPlugin, snapshotOf } from "./powerFixtures";

const [plugins, setPlugins] = createSignal<PluginsSnapshot | undefined>(undefined);
const [safe, setSafe] = createSignal(false);
const [framed, setFramed] = createSignal<string | null>("w");

interface World {
  imports: string[];
  modules: Record<string, unknown>;
  worker: FakeWorker;
}
const world: World = { imports: [], modules: {}, worker: new FakeWorker() };

vi.mock("../src/state/safeMode", () => ({ safeMode: () => safe() }));
vi.mock("../src/state/router", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/router")>()),
  framedWorkspace: () => framed(),
}));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: plugins() }),
  viewDeps: (): RuntimeDeps => ({
    load: () => Promise.resolve("// view"),
    spawn: () => world.worker,
    call: () => Promise.resolve(null),
    setTimer: () => 1,
    clearTimer: () => undefined,
    later: () => undefined,
  }),
  pageDeps: (_w: string, plugin: string, path: string): PageDeps => ({
    load: () => Promise.resolve(path),
    moduleUrl: (source) => `blob:${source}`,
    importModule: (url) => {
      world.imports.push(url);
      const mod = world.modules[url.slice("blob:".length)];
      return mod === undefined ? Promise.reject(new Error(`no module ${url}`)) : Promise.resolve(mod);
    },
    call: () => Promise.resolve(null),
    plugin,
  }),
  loadUiFile: (_w: string, _p: string, path: string) => Promise.resolve(`/* ${path} */ .x { color: red }`),
  listenToViewEvents: () => () => undefined,
  reloadsOf: () => 0,
  forgetViews: () => undefined,
}));

const { Replaceable } = await import("../src/ui/plugins/Replaceable");
const { InjectPlace } = await import("../src/ui/plugins/InjectPlace");
const { PluginStyles } = await import("../src/ui/plugins/PluginStyles");
const { UiModules } = await import("../src/ui/plugins/UiModules");
const { RemoteView } = await import("../src/ui/plugins/RemoteView");
const { takeoverActive } = await import("../src/state/takeover");
const { pluginHost } = await import("../src/state/pluginHosts");
const { toasts } = await import("../src/state/toasts");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setPlugins(undefined);
  setSafe(false);
  setFramed("w");
  world.imports = [];
  world.modules = {};
  world.worker = new FakeWorker();
  vi.restoreAllMocks();
});

const flush = async () => { for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0)); };

/** The shell's own status bar, as Replaceable's children: made anew each time it is drawn. */
const own = (): JSX.Element => {
  const footer = document.createElement("footer");
  footer.id = "own";
  footer.textContent = "own status bar";
  return footer;
};

function draw(...parts: (() => JSX.Element)[]): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => parts.map((p) => p()), host);
  return host;
}

const statusBar = () => createComponent(Replaceable, { id: "shell.statusBar", get children() { return own(); } });

/** A module drawing `text` into its root. */
const drawing = (text: string) => ({ mount: (root: HTMLElement | ShadowRoot) => { const p = document.createElement("p"); p.textContent = text; root.append(p); } });

/**
 * Skin: replaces the status bar, places a clock, adds a style sheet, runs a module, follows the
 * address. Its replacement draws into its host (`"shadow": false`, so the test reads it) unless
 * `shadow` is true.
 */
function skin(options: { state?: PluginView["state"]; added?: boolean; mode?: "replace" | "wrap"; shadow?: boolean } = {}): PluginView {
  return powerPlugin("skin", {
    replace: [{ target: "shell.statusBar", view: "ui/bar.js", mode: options.mode ?? "replace", ...(options.shadow === true ? {} : { shadow: false }) }],
    inject: [{ id: "clock", place: "header.end", view: "ui/clock.js", shadow: false }],
    styles: ["ui/a.css"],
    module: "ui/start.js",
    hooks: { navigation: "read" },
  }, options);
}

describe("safe mode", () => {
  it("loads no replacement, no placed view, no style sheet, no module and no page view", async () => {
    setSafe(true);
    setPlugins(snapshotOf(skin()));
    world.modules = { "ui/bar.js": drawing("plugin bar"), "ui/clock.js": drawing("clock"), "ui/start.js": { start: () => undefined } };
    const host = draw(statusBar, () => createComponent(InjectPlace, { place: "header.end" }), () => createComponent(PluginStyles, {}), () => createComponent(UiModules, {}));
    await flush();
    expect(host.querySelector("#own")).not.toBeNull();
    expect(host.querySelector("papote-view")).toBeNull();
    expect(host.querySelector("[data-inject-place]")).toBeNull();
    expect(document.head.querySelector("style[data-plugin-style]")).toBeNull();
    expect(world.imports).toEqual([]);
    expect(takeoverActive()).toBe(false);
    expect(pluginHost("w", "skin")).toBeUndefined();
  });
});

describe("Replaceable", () => {
  it("draws the shell's own view, with nothing around it, when no plugin replaces it", async () => {
    setPlugins(snapshotOf(powerPlugin("other", {})));
    const host = draw(statusBar);
    await flush();
    expect(host.firstElementChild?.id).toBe("own");
    expect(world.imports).toEqual([]);
  });

  it("draws the plugin's view instead, and the shell's again when the plugin fails, is removed from the workspace, or is uninstalled", async () => {
    world.modules = { "ui/bar.js": drawing("plugin bar") };
    for (const leave of [
      () => { setPlugins(snapshotOf(skin({ state: "failed" }))); },
      () => { setPlugins(snapshotOf(skin({ added: false }))); },
      () => { setPlugins({ plugins: { skin: null } }); },
    ]) {
      setPlugins(snapshotOf(skin()));
      const host = draw(statusBar);
      await flush();
      expect(host.querySelector("#own")).toBeNull();
      expect(host.querySelector("papote-view")?.textContent).toBe("plugin bar");
      expect(takeoverActive()).toBe(true);
      leave();
      await flush();
      expect(host.querySelector("#own")?.textContent).toBe("own status bar");
      expect(host.querySelector("papote-view")).toBeNull();
      expect(host.querySelector("[role=alert]")).toBeNull();
      dispose?.();
      dispose = undefined;
    }
  });

  it("draws the shell's own view under a failure line with Reload when the plugin's view throws", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    world.modules = { "ui/bar.js": { mount: () => { throw new Error("no canvas"); } } };
    setPlugins(snapshotOf(skin()));
    const host = draw(statusBar);
    await flush();
    const failed = host.querySelector("[role=alert]");
    expect(failed?.textContent).toContain("SKIN's view failed");
    expect(host.querySelector("#own")).not.toBeNull();
    expect(failed?.compareDocumentPosition(host.querySelector("#own") as Node)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    world.modules = { "ui/bar.js": drawing("fixed") };
    host.querySelector<HTMLElement>('[data-action="reload-view"]')?.click();
    await flush();
    expect(host.querySelector("[role=alert]")).toBeNull();
    expect(host.querySelector("#own")).toBeNull();
    expect(host.querySelector("papote-view")?.textContent).toBe("fixed");
  });

  it("wraps: the shell's own view is in the light DOM of the plugin's host, handed as ctx.original", async () => {
    let original: HTMLElement | undefined;
    world.modules = {
      "ui/bar.js": {
        mount: (root: ShadowRoot, ctx: PageContext) => {
          original = ctx.original;
          root.append(document.createElement("slot"));
        },
      },
    };
    setPlugins(snapshotOf(skin({ mode: "wrap", shadow: true })));
    const host = draw(statusBar);
    await flush();
    const view = host.querySelector("papote-view");
    expect(view?.shadowRoot?.querySelector("slot")).not.toBeNull();
    const held = view?.querySelector('[data-original="shell.statusBar"]');
    expect(held).not.toBeNull();
    expect(held).toBe(original);
    expect(held?.parentElement).toBe(view);
    expect(held?.querySelector("#own")?.textContent).toBe("own status bar");
  });
});

describe("InjectPlace", () => {
  it("draws the views placed there, in plugin id then manifest order, and nothing elsewhere", async () => {
    world.modules = { "a1.js": drawing("a1"), "a2.js": drawing("a2"), "z1.js": drawing("z1") };
    setPlugins(snapshotOf(
      powerPlugin("zeta", { inject: [{ id: "z1", place: "header.end", view: "z1.js", shadow: false }] }),
      powerPlugin("alpha", { inject: [{ id: "a1", place: "header.end", view: "a1.js", shadow: false }, { id: "a2", place: "overlay", view: "a2.js", shadow: false }] }),
    ));
    const host = draw(
      () => createComponent(InjectPlace, { place: "header.end" }),
      () => createComponent(InjectPlace, { place: "overlay" }),
      () => createComponent(InjectPlace, { place: "statusBar.left" }),
    );
    await flush();
    const at = (place: string) => [...host.querySelectorAll(`[data-inject-place="${place}"] papote-view`)].map((v) => v.textContent);
    expect(at("header.end")).toEqual(["a1", "z1"]);
    expect(at("overlay")).toEqual(["a2"]);
    expect(host.querySelector('[data-inject-place="statusBar.left"]')).toBeNull();
    expect(host.querySelector('[data-inject-place="overlay"]')?.className).toContain("pointer-events-none");
  });
});

describe("PluginStyles", () => {
  it("adds one style element per active file at the end of the head, and removes it when the plugin leaves", async () => {
    setPlugins(snapshotOf(skin()));
    draw(() => createComponent(PluginStyles, {}));
    await flush();
    const style = document.head.querySelector('style[data-plugin-style="skin:ui/a.css"]');
    expect(style?.textContent).toContain(".x { color: red }");
    expect(document.head.lastElementChild).toBe(style);
    setPlugins(snapshotOf(skin({ state: "failed" })));
    await flush();
    expect(document.head.querySelector("style[data-plugin-style]")).toBeNull();
  });
});

describe("UiModules", () => {
  it("starts a module with its plugin's host, and ends both when the plugin leaves", async () => {
    let papote: PapoteHost | undefined;
    let stopped = 0;
    world.modules = { "ui/start.js": { start: (p: PapoteHost) => { papote = p; return () => { stopped += 1; }; } } };
    setPlugins(snapshotOf(skin()));
    draw(() => createComponent(UiModules, {}));
    await flush();
    expect(world.imports).toEqual(["blob:ui/start.js"]);
    expect(Object.keys(papote ?? {})).toEqual(["navigation"]);
    expect(papote?.navigation?.current()).not.toBe("");
    setPlugins(snapshotOf(skin({ added: false })));
    await flush();
    expect(stopped).toBe(1);
    // Its host ended with it: reads answer nothing.
    expect(papote?.navigation?.current()).toBe("");
  });

  it("tells a module that throws in the console and by a toast signed with the plugin's name", async () => {
    const error = vi.spyOn(console, "error").mockImplementation(() => undefined);
    world.modules = { "ui/start.js": { start: () => { throw new Error("bad start"); } } };
    setPlugins(snapshotOf(skin()));
    draw(() => createComponent(UiModules, {}));
    await flush();
    expect(error).toHaveBeenCalled();
    const toast = toasts.list.find((t) => t.kind === "view" && t.view.from === "SKIN");
    expect(toast?.kind === "view" ? toast.view.text : "").toContain("bad start");
  });
});

describe("a component replaced in a worker view", () => {
  const textNode = { id: "t1", kind: "element", tag: "ui-button", props: { tone: "accent" }, events: ["press"], children: [{ id: "t1x", kind: "text", data: "own text" }] };

  function drawView(): HTMLElement {
    return draw(() => createComponent(RemoteView, { workspace: "w", plugin: "board", pluginName: "Board", path: "views/board.js", viewId: "board", slot: "shell.tab", context: {} }));
  }

  it("is drawn by the plugin's view, told { tag, props }, and its events reach the worker view", async () => {
    let ctx: PageContext | undefined;
    world.modules = { "ui/text.js": { mount: (root: HTMLElement, c: PageContext) => { ctx = c; root.textContent = `skinned ${String(c.context.tag)}`; } } };
    setPlugins(snapshotOf(powerPlugin("board", {}, { power: false }), powerPlugin("skin", { replace: [{ target: "ui-button", view: "ui/text.js", mode: "replace", shadow: false }] })));
    const host = drawView();
    await flush();
    world.worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node: textNode }] });
    await flush();
    expect(host.querySelector("papote-view")?.textContent).toBe("skinned ui-button");
    expect(host.textContent).not.toContain("own text");
    expect(ctx?.context).toEqual({ tag: "ui-button", props: { tone: "accent" } });
    ctx?.emit?.("press", { at: 1 });
    expect(world.worker.posted).toContainEqual({ t: "event", node: "t1", name: "press", payload: { at: 1 } });
  });

  it("falls back to the shell's own drawing when the plugin's view fails", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    world.modules = { "ui/text.js": { mount: () => { throw new Error("nope"); } } };
    setPlugins(snapshotOf(powerPlugin("board", {}, { power: false }), powerPlugin("skin", { replace: [{ target: "ui-button", view: "ui/text.js", mode: "replace", shadow: false }] })));
    const host = drawView();
    await flush();
    world.worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node: textNode }] });
    await flush();
    expect(host.querySelector("papote-view")).toBeNull();
    expect(host.textContent).toContain("own text");
  });
});
