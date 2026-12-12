// @vitest-environment jsdom
// A view's `ui-svg` sent a second picture (RemoteSvg.tsx): the viewer reads its drawing once, so the
// new picture must make a new viewer, not leave the first one drawn (wiki: Diagrams plugin, `ui-svg`).

import { createComponent } from "solid-js";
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
/** The id of the rect drawn in the viewer's shadow root (drawingRoot.ts). */
const drawnId = (host: HTMLElement) => host.querySelector("[data-drawing-host]")?.shadowRoot?.querySelector("rect")?.id ?? null;
const picture = (id: string) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect id="${id}" width="10" height="10"/></svg>`;

describe("a ui-svg sent a new picture", () => {
  it("draws the new picture in place of the first", async () => {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(RemoteView, {
      workspace: "w", plugin: "chart", pluginName: "Chart", path: "views/tab.js", viewId: "tab", slot: "shell.tab", context: {},
    }), host);
    await flush();
    worker.emit({ t: "mutations", records: [
      { op: "insert", parent: "~", index: 0, node: { id: "s", kind: "element", tag: "ui-svg", props: { label: "Load", svg: picture("first") }, events: [], children: [] } },
    ] });
    await flush();
    expect(drawnId(host)).toBe("first");
    worker.emit({ t: "mutations", records: [{ op: "prop", id: "s", name: "svg", value: picture("second") }] });
    await flush();
    expect(drawnId(host)).toBe("second");
  });
});
