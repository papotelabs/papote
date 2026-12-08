// @vitest-environment jsdom
// A plugin's view handed a new entry object with the same values (RemoteView.tsx): a status item's
// list is rebuilt at each plugins snapshot (plugins/slots.ts). The view's `Ctx` must stay the same,
// or the elements its parts registered are lost and a tooltip, popover or menu loses its anchor.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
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

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };

interface Entry { workspace: string; plugin: string }

describe("a view handed a new entry with the same values", () => {
  it("keeps its tooltip on its target", async () => {
    const [entry, setEntry] = createSignal<Entry>({ workspace: "w", plugin: "cam" });
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(RemoteView, {
      get workspace() { return entry().workspace; },
      get plugin() { return entry().plugin; },
      pluginName: "Camera", path: "views/item.js", viewId: "item", slot: "shell.status", context: {}, compact: true,
    }), host);
    await flush();
    worker.emit({ t: "mutations", records: [
      { op: "insert", parent: "~", index: 0, node: { id: "b", kind: "element", tag: "ui-button", props: { label: "Shoot" }, events: [], children: [] } },
      { op: "insert", parent: "~", index: 1, node: { id: "t", kind: "element", tag: "ui-tooltip", props: { for: "b", text: "Take a screenshot" }, events: [], children: [] } },
    ] });
    await flush();
    const button = host.querySelector<HTMLElement>('[data-node="b"]');
    expect(button?.getAttribute("aria-describedby")).toMatch(/^ui-tip-/);
    // The plugins snapshot changed: the list hands a new object for the same item.
    setEntry({ workspace: "w", plugin: "cam" });
    await flush();
    expect(host.querySelector('[data-node="b"]')).toBe(button);
    expect(button?.getAttribute("aria-describedby")).toMatch(/^ui-tip-/);
  });
});
