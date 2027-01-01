// @vitest-environment jsdom
// A web link the person clicks reaches the Browser tab (state/webLinks.ts): the route the
// plugin's `browser:` resolver gives, the open conversation kept, the owner read from the plugins
// of the workspace on screen at the click; and the tab's view hears `clickedLink` once, for that
// navigation only (state/clickedLink.ts, PluginTabPage, the runtime's one-delivery context), never
// from an address typed, a query, a view's `navigate`, a reload or Back. Over the real router and a
// real ViewRuntime on a fake worker.

import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ViewEnvironment } from "../src/plugins/runtime";
import { FakeWorker } from "./fakes";

const openUrl = vi.hoisted(() => vi.fn<(url: string) => Promise<void>>());
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl }));

const views = vi.hoisted(() => ({ workers: [] as FakeWorker[] }));
// The tab's view runs in a real runtime on a fake worker, told its context as RemoteView tells it.
vi.mock("../src/ui/plugins/RemoteView", async () => {
  const { ViewRuntime } = await import("../src/plugins/runtime");
  const { useRuntimeSession } = await import("../src/ui/plugins/viewChrome");
  const { FakeWorker: Worker } = await import("./fakes");
  const env: ViewEnvironment = { size: "regular", theme: { mode: "light", tokens: {} }, locale: "en", worktree: null };
  return {
    RemoteView: (props: import("../src/ui/plugins/RemoteView").RemoteViewProps) => {
      const worker = new Worker();
      views.workers.push(worker);
      const rt = new ViewRuntime({ load: () => Promise.resolve("// view"), spawn: () => worker, call: () => Promise.resolve(null) }, { slot: "shell.tab", context: props.context });
      useRuntimeSession(props, () => rt, { shown: () => true, environment: () => env });
      return null;
    },
  };
});

import { connection, topics } from "../src/state/client";
import { clickDelivered, clickedLinkFor } from "../src/state/clickedLink";
import { onExternalClick, openExternal, routeWebLinks } from "../src/state/external";
import { navigate, pluginQuery } from "../src/state/router";
import { RESOLVE_DEADLINE_MS, browserOwnerOf, browserTabNow, startWebLinks } from "../src/state/webLinks";
import { PluginTabPage } from "../src/ui/plugins/PluginTabPage";

const C = "c_01MASTBNA2GPMHTYTM20232YF8";
const URL_A = "https://papote.dev/docs";
const URL_B = "https://example.com/b";

function plugin(over: Partial<PluginView> = {}): PluginView {
  return {
    id: "browser", name: "Browser", added: {}, state: "running", error: null,
    tabs: [{ id: "browser", title: "Browser", view: "dist/views/tab.js" }],
    links: [{ scheme: "browser", handler: "resolveLink" }],
    ...over,
  } as unknown as PluginView;
}
const snapshotOf = (...plugins: PluginView[]): PluginsSnapshot => ({ plugins: Object.fromEntries(plugins.map((p) => [p.id, p])) });

/** The plugins each workspace holds, as `topics.peek` answers them. */
let held: Record<string, PluginsSnapshot> = {};
/** How `link.resolve` answers: the resolver's route by default. */
let resolve: (params: { workspace: string; links: string[] }) => Promise<unknown>;
const asked: { workspace: string; links: string[] }[] = [];

const routeFor = (workspace: string, url: string) => `/w/${workspace}/browser?open=${encodeURIComponent(url)}`;
const resolverAnswer = (params: { workspace: string; links: string[] }) =>
  Promise.resolve({ results: params.links.map((l) => ({ plugin: "browser", route: routeFor(params.workspace, l.slice("browser:".length)), title: "host" })) });

/** What the shown address holds. */
const shown = () => ({ path: window.location.pathname, query: Object.fromEntries(new URLSearchParams(window.location.search)) });

/** The contexts the view was told, in order: `init`'s first, then each `context`. */
const told = (w: FakeWorker) => w.posted
  .filter((m): m is { t: string; context: Record<string, unknown> } => ["init", "context"].includes((m as { t: string }).t))
  .map((m) => m.context);

let dispose: (() => void) | undefined;
/** Draws the Browser tab's page at the address shown, following it as the work area does. */
function mountTab(): FakeWorker {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(PluginTabPage, {
    workspace: "dev", workspaceName: "Dev", entry: { plugin: plugin(), tab: { id: "browser", title: "Browser", view: "dist/views/tab.js" }, segment: "browser" },
    path: [],
    get query() { return pluginQuery(); },
  }), host);
  const worker = views.workers.at(-1);
  if (!worker) throw new Error("the view was not drawn");
  return worker;
}
const initOf = async (w: FakeWorker) => { await vi.waitFor(() => { expect(w.kinds()).toContain("init"); }); };

beforeEach(() => {
  held = { dev: snapshotOf(plugin()) };
  resolve = resolverAnswer;
  asked.length = 0;
  views.workers.length = 0;
  openUrl.mockReset();
  openUrl.mockResolvedValue(undefined);
  vi.stubGlobal("isTauri", true);
  vi.spyOn(topics, "peek").mockImplementation((topic: string) => {
    const m = /^workspace\/([^/]+)\/plugins$/.exec(topic);
    return m?.[1] === undefined ? undefined : held[m[1]];
  });
  vi.spyOn(connection, "request").mockImplementation(((method: string, params: { workspace: string; links: string[] }) => {
    if (method !== "link.resolve") return Promise.reject(new Error(`unexpected ${method}`));
    asked.push(params);
    return resolve(params);
  }) as unknown as typeof connection.request);
  startWebLinks();
  navigate(`/w/dev/files?c=${C}`, { exact: true });
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  routeWebLinks(null);
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
  document.body.innerHTML = "";
});

describe("browserOwnerOf", () => {
  it("is the added, working plugin with a tab that owns `browser:`", () => {
    expect(browserOwnerOf(snapshotOf(plugin()))).toBe("browser");
    expect(browserOwnerOf(snapshotOf(plugin({ id: "web" }), plugin({ id: "aaa", links: [] })))).toBe("web");
  });

  it("is none when absent, not added, failed, without a tab, or no snapshot", () => {
    expect(browserOwnerOf(undefined)).toBeNull();
    expect(browserOwnerOf(snapshotOf())).toBeNull();
    expect(browserOwnerOf(snapshotOf(plugin({ added: null })))).toBeNull();
    expect(browserOwnerOf(snapshotOf(plugin({ state: "failed" })))).toBeNull();
    expect(browserOwnerOf(snapshotOf(plugin({ tabs: [] })))).toBeNull();
    expect(browserOwnerOf(snapshotOf(plugin({ links: [{ scheme: "wiki", handler: "x" }] })))).toBeNull();
  });

  it("is read for the workspace on screen, at the time asked", () => {
    expect(browserTabNow()).toEqual({ workspace: "dev", plugin: "browser" });
    navigate("/w/other/files", { exact: true });
    expect(browserTabNow()).toBeNull();
    held.other = snapshotOf(plugin());
    expect(browserTabNow()).toEqual({ workspace: "other", plugin: "browser" });
    navigate("/", { exact: true });
    expect(browserTabNow()).toBeNull();
  });
});

describe("a clicked web link", () => {
  it("goes to the resolver's route, keeping the conversation, and the new tab's view hears clickedLink once", async () => {
    expect(await openExternal(URL_A)).toBe("tab");
    expect(asked).toEqual([{ workspace: "dev", links: [`browser:${URL_A}`] }]);
    expect(shown()).toEqual({ path: "/w/dev/browser", query: { open: URL_A, c: C } });
    const worker = mountTab();
    await initOf(worker);
    expect(told(worker)).toEqual([{ tab: "browser", path: [], query: { open: URL_A }, clickedLink: URL_A }]);
    expect(clickedLinkFor("dev", "browser", { open: URL_A })).toBeNull();
    // The view moves the address itself: no clickedLink.
    navigate(routeFor("dev", URL_B));
    expect(told(worker).at(-1)).toEqual({ tab: "browser", path: [], query: { open: URL_B } });
    expect(openUrl).not.toHaveBeenCalled();
  });

  it("tells a view already showing the address again, in a context of its own", async () => {
    navigate(`${routeFor("dev", URL_A)}&c=${C}`, { exact: true });
    const worker = mountTab();
    await initOf(worker);
    expect(told(worker)).toEqual([{ tab: "browser", path: [], query: { open: URL_A } }]);
    const c = { button: 0, ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, preventDefault: vi.fn() } as unknown as MouseEvent;
    onExternalClick(c, URL_A);
    await vi.waitFor(() => { expect(told(worker)).toHaveLength(2); });
    expect(told(worker)[1]).toEqual({ tab: "browser", path: [], query: { open: URL_A }, clickedLink: URL_A });
    // Told once: nothing more comes of it.
    navigate(`/w/dev/browser?open=${encodeURIComponent(URL_A)}&x=1`);
    expect(told(worker).at(-1)).toEqual({ tab: "browser", path: [], query: { open: URL_A, x: "1" } });
  });

  it("is never heard again by a reloaded view", async () => {
    await openExternal(URL_A);
    const first = mountTab();
    await initOf(first);
    dispose?.();
    const again = mountTab();
    await initOf(again);
    expect(told(again)).toEqual([{ tab: "browser", path: [], query: { open: URL_A } }]);
  });

  it("falls back to the system browser when the resolve fails, times out, or answers another place", async () => {
    resolve = () => Promise.reject(new Error("backend gone"));
    expect(await openExternal(URL_A)).toBe("tauri");
    resolve = () => Promise.resolve({ results: [{ error: "unavailable", message: "x", offeredBy: [] }] });
    expect(await openExternal(URL_A)).toBe("tauri");
    resolve = () => Promise.resolve({ results: [{ plugin: "other", route: routeFor("dev", URL_A), title: "x" }] });
    expect(await openExternal(URL_A)).toBe("tauri");
    resolve = () => Promise.resolve({ results: [{ plugin: "browser", route: routeFor("elsewhere", URL_A), title: "x" }] });
    expect(await openExternal(URL_A)).toBe("tauri");
    resolve = () => Promise.resolve({ results: [{ plugin: "browser", route: "/w/dev/browser?agent=c_1", title: "x" }] });
    expect(await openExternal(URL_A)).toBe("tauri");
    expect(openUrl).toHaveBeenCalledTimes(5);
    expect(shown().path).toBe("/w/dev/files");

    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    resolve = () => new Promise(() => undefined);
    const late = openExternal(URL_A);
    await vi.advanceTimersByTimeAsync(RESOLVE_DEADLINE_MS);
    expect(await late).toBe("tauri");
    expect(shown().path).toBe("/w/dev/files");
  });

  it("opens the system browser when the workspace on screen has no Browser plugin, or none on screen", async () => {
    navigate("/w/other/files", { exact: true });
    expect(await openExternal(URL_A)).toBe("tauri");
    navigate("/", { exact: true });
    expect(await openExternal(URL_A)).toBe("tauri");
    held.dev = snapshotOf(plugin({ added: null }));
    navigate("/w/dev/files", { exact: true });
    expect(await openExternal(URL_A)).toBe("tauri");
    expect(asked).toEqual([]);
  });

  it("is not taken to a workspace the person left while it resolved", async () => {
    let answer: (v: unknown) => void = () => undefined;
    resolve = (params) => new Promise((r) => { answer = () => { r(resolverAnswer(params)); }; });
    const opening = openExternal(URL_A);
    await vi.waitFor(() => { expect(asked).toHaveLength(1); });
    navigate("/w/other/files", { exact: true });
    answer(undefined);
    expect(await opening).toBe("tauri");
    expect(shown().path).toBe("/w/other/files");
    expect(clickedLinkFor("dev", "browser", { open: URL_A })).toBeNull();
  });
});

describe("clickedLink cannot be forged", () => {
  it("is not given to an address reached without the shell's click: typed, a route link, a view's navigate", async () => {
    navigate(routeFor("dev", URL_A));
    const worker = mountTab();
    await initOf(worker);
    navigate(routeFor("dev", URL_B));
    expect(told(worker).every((c) => !("clickedLink" in c))).toBe(true);
  });

  it("is only ever the query's own key when the address names it", async () => {
    navigate(`${routeFor("dev", URL_A)}&clickedLink=${encodeURIComponent(URL_A)}`);
    const worker = mountTab();
    await initOf(worker);
    expect(told(worker)).toEqual([{ tab: "browser", path: [], query: { open: URL_A, clickedLink: URL_A } }]);
  });

  it("goes when the address moves on before it is told, so Back does not bring it back", async () => {
    await openExternal(URL_A);
    const there = window.location.pathname + window.location.search;
    navigate("/w/dev/files");
    navigate(there);
    expect(clickedLinkFor("dev", "browser", { open: URL_A })).toBeNull();
    const worker = mountTab();
    await initOf(worker);
    expect(told(worker)).toEqual([{ tab: "browser", path: [], query: { open: URL_A } }]);
  });

  it("is told only to the plugin and workspace it was clicked for, and goes once delivered", async () => {
    await openExternal(URL_A);
    expect(clickedLinkFor("other", "browser", { open: URL_A })).toBeNull();
    expect(clickedLinkFor("dev", "dice", { open: URL_A })).toBeNull();
    expect(clickedLinkFor("dev", "browser", { open: URL_B })).toBeNull();
    expect(clickedLinkFor("dev", "browser", {})).toBeNull();
    clickDelivered(URL_B);
    expect(clickedLinkFor("dev", "browser", { open: URL_A })).toBe(URL_A);
    clickDelivered(URL_A);
    expect(clickedLinkFor("dev", "browser", { open: URL_A })).toBeNull();
  });
});
