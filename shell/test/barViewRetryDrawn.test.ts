// @vitest-environment jsdom
// A plugin view that fails, drawn through RemoteView: in the top bar (`inBar`) it is started again
// once by itself, its pending content showing meanwhile, then is the bar's warning icon with its
// menu; in another slot its failure line shows at once, with no retry. The retry is counted in
// ViewProgress (viewChrome.tsx), which the view keeps mounted across each reload of its runtime:
// were it drawn anew, the first failure would be retried for ever and never shown.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { FakeWorker } from "./fakes";

/** Each load of the view's module, left pending until the test fails it. */
const pending: Array<(error: Error) => void> = [];
const load = vi.fn<() => Promise<string>>(() => new Promise<string>((_resolve, reject) => { pending.push(reject); }));
const forgetViews = vi.fn<() => void>();

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  viewDeps: (): RuntimeDeps => ({
    load,
    spawn: () => new FakeWorker(),
    call: () => Promise.resolve(null),
    setTimer: () => 1,
    clearTimer: () => undefined,
    later: () => undefined,
  }),
  listenToViewEvents: () => () => undefined,
  reloadsOf: () => 0,
  // Known, and lending no page view: the view runs in its worker.
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: undefined }),
  forgetViews,
}));

const { RemoteView } = await import("../src/ui/plugins/RemoteView");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  pending.length = 0;
  load.mockClear();
  forgetViews.mockClear();
});

function draw(inBar: boolean) {
  const host = document.createElement("div");
  document.body.append(host);
  const wait = document.createElement("i");
  wait.textContent = "Branch";
  dispose = render(() => createComponent(RemoteView, {
    workspace: "w", plugin: "git", pluginName: "Git", path: "views/chip.js", viewId: "chip", slot: "shell.status", context: {},
    compact: true, inBar, pending: wait,
  }), host);
  /** The load in flight fails: the view's runtime turns failed. */
  const failLoad = async (nth: number) => {
    await vi.waitFor(() => { expect(load).toHaveBeenCalledTimes(nth); });
    pending[nth - 1]?.(new Error("the plugin is restarting"));
  };
  const icon = () => host.querySelector<HTMLButtonElement>('[data-action="view-failed-menu"]');
  const line = () => host.querySelector<HTMLButtonElement>('[data-action="reload-view"]');
  const waiting = () => host.querySelector("i")?.textContent === "Branch";
  return { host, failLoad, icon, line, waiting };
}

describe("a view that fails, drawn in its slot", () => {
  it("is started again once by itself in the top bar, then is the warning icon with its menu", async () => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    const v = draw(true);
    expect(v.waiting()).toBe(true);
    await v.failLoad(1);
    // The automatic retry: a second load, the pending content in place of any failure.
    await vi.waitFor(() => { expect(load).toHaveBeenCalledTimes(2); });
    expect(forgetViews).toHaveBeenCalledTimes(1);
    expect(v.icon()).toBeNull();
    expect(v.host.querySelector('[role="alert"]')).toBeNull();
    expect(v.waiting()).toBe(true);
    // The retry fails too: the failure shows, once, as the bar's icon; no third load.
    await v.failLoad(2);
    await vi.waitFor(() => { expect(v.icon()).not.toBeNull(); });
    expect(v.icon()?.getAttribute("aria-label")).toContain("Git's view failed: The view could not be loaded: the plugin is restarting");
    expect(v.host.querySelectorAll('[role="alert"]')).toHaveLength(1);
    expect(v.line()).toBeNull();
    expect(v.waiting()).toBe(false);
    expect(load).toHaveBeenCalledTimes(2);
    // The person's Reload, from the icon's menu: the view starts again, its automatic retry back.
    v.icon()?.click();
    document.querySelector<HTMLElement>('[data-menu="view-failed"] [data-action="reload-view"]')?.click();
    await v.failLoad(3);
    await vi.waitFor(() => { expect(load).toHaveBeenCalledTimes(4); });
    expect(v.icon()).toBeNull();
    await v.failLoad(4);
    await vi.waitFor(() => { expect(v.icon()).not.toBeNull(); });
    expect(load).toHaveBeenCalledTimes(4);
  });

  it("shows its failure line at once in another slot, with Reload and no retry", async () => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    const v = draw(false);
    await v.failLoad(1);
    await vi.waitFor(() => { expect(v.line()).not.toBeNull(); });
    expect(v.host.querySelector('[role="alert"]')?.textContent).toContain("Git's view failed");
    expect(v.host.querySelector('[data-action="investigate"]')).not.toBeNull();
    expect(v.icon()).toBeNull();
    expect(load).toHaveBeenCalledTimes(1);
    expect(forgetViews).not.toHaveBeenCalled();
    v.line()?.click();
    await vi.waitFor(() => { expect(load).toHaveBeenCalledTimes(2); });
    expect(v.waiting()).toBe(true);
  });
});
