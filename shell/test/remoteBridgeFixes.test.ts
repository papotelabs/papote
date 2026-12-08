// @vitest-environment jsdom
// Fixes in the plugin bridges (review S5, 2026-12-07): `ui-graph` keeps its drawing (and so its
// zoom) when the view sends the same graph again; a slider's `input` waiting in the throttle is
// dropped once `change` is sent; a menu's facts are a copy taken at open time, and a row's
// `menuContext` cap counts bytes.

import { createComponent, createRoot } from "solid-js";
import { createStore } from "solid-js/store";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps, ViewRuntime } from "../src/plugins/runtime";
import { FakeWorker } from "./fakes";

const worker = new FakeWorker();

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  viewDeps: (): RuntimeDeps => ({
    load: () => Promise.resolve("// view"),
    spawn: () => worker,
    call: () => Promise.resolve(null),
    setTimer: () => 1,
    clearTimer: () => undefined,
    later: () => undefined,
  }),
  listenToViewEvents: () => () => undefined,
  reloadsOf: () => 0,
  // Known, and lending no page view: the view runs in its worker.
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: undefined }),
  forgetViews: () => undefined,
}));

const { RemoteView } = await import("../src/ui/plugins/RemoteView");
const { inputThrottle } = await import("../src/ui/plugins/RemoteForms");
const { smallContext } = await import("../src/ui/plugins/RemoteList");
const { menuContextOf } = await import("../src/state/shellMenu");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; vi.useRealTimers(); });

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };
const drawn = (host: HTMLElement) => host.querySelector(".ui-graph-drawing");

describe("ui-graph sent the same graph again", () => {
  it("keeps its drawing", async () => {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(RemoteView, {
      workspace: "w", plugin: "deps", pluginName: "Deps", path: "views/tab.js", viewId: "tab", slot: "shell.tab", context: {},
    }), host);
    await flush();
    const nodes = () => [{ id: "a", label: "A" }, { id: "b", label: "B" }];
    worker.emit({ t: "mutations", records: [
      { op: "insert", parent: "~", index: 0, node: { id: "g", kind: "element", tag: "ui-graph", props: { label: "Deps", nodes: nodes(), edges: [{ from: "a", to: "b" }] }, events: [], children: [] } },
    ] });
    await flush();
    const first = drawn(host);
    expect(first).not.toBeNull();
    worker.emit({ t: "mutations", records: [{ op: "prop", id: "g", name: "nodes", value: nodes() }] });
    await flush();
    expect(drawn(host)).toBe(first);
  });
});

describe("a slider's throttled input", () => {
  it("is dropped once change is sent", () => {
    vi.useFakeTimers();
    const sent: string[] = [];
    const rt = { event: (_id: string, name: string) => { sent.push(name); } } as unknown as ViewRuntime;
    createRoot((done) => {
      const live = inputThrottle(100);
      live.send(rt, "s", { value: 1 });
      live.send(rt, "s", { value: 2 });
      // The thumb is let go: change goes, and the input waiting must not follow it.
      live.cancel();
      rt.event("s", "change", { value: 2 });
      vi.advanceTimersByTime(200);
      done();
    });
    expect(sent).toEqual(["input", "change"]);
  });
});

describe("a menu's facts", () => {
  it("are a copy: a view update while the menu is open does not change them", () => {
    const [store, setStore] = createStore({ facts: { file: { path: "a.ts" } } });
    const facts = menuContextOf(store.facts);
    setStore("facts", "file", "path", "b.ts");
    expect(facts).toEqual({ file: { path: "a.ts" } });
  });

  it("are capped at 1 KB of UTF-8 JSON for a row", () => {
    expect(smallContext({ name: "é".repeat(600) })).toBeUndefined();
    expect(smallContext({ name: "e".repeat(500) })).toEqual({ name: "e".repeat(500) });
  });
});
