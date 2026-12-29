// @vitest-environment jsdom
// A plugin view drawn through RemoteView starts afresh when its workspace's folder changes to
// another (state/folderEpoch.ts): a new runtime, its module loaded again, as a Reload would, but
// its cached sources kept (the plugin did not change).

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { FakeWorker } from "./fakes";

const load = vi.fn<() => Promise<string>>(() => new Promise<string>(() => undefined));
const forgetViews = vi.fn<() => void>();
const epoch = vi.hoisted((): { read: (w: string) => number; bump: () => void } => ({ read: () => 0, bump: () => undefined }));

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
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: undefined }),
  forgetViews,
}));

vi.mock("../src/state/folderEpoch", async () => {
  const { createSignal: signal } = await import("solid-js");
  const [n, setN] = signal(0);
  epoch.read = (w: string) => (w === "w" ? n() : 0);
  epoch.bump = () => { setN((x) => x + 1); };
  return { folderEpoch: (w: string) => epoch.read(w) };
});

const { RemoteView } = await import("../src/ui/plugins/RemoteView");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; load.mockClear(); forgetViews.mockClear(); });

describe("a view whose workspace's folder changes", () => {
  it("starts afresh, its sources kept", async () => {
    const host = document.createElement("div");
    document.body.append(host);
    const [context, setContext] = createSignal<Record<string, unknown>>({});
    dispose = render(() => createComponent(RemoteView, {
      workspace: "w", plugin: "git", pluginName: "Git", path: "views/chip.js", viewId: "chip", slot: "shell.status",
      get context() { return context(); },
    }), host);
    await vi.waitFor(() => { expect(load).toHaveBeenCalledTimes(1); });
    // Something else moving (its context) starts nothing.
    setContext({ tab: "git" });
    expect(load).toHaveBeenCalledTimes(1);
    epoch.bump();
    await vi.waitFor(() => { expect(load).toHaveBeenCalledTimes(2); });
    expect(forgetViews).not.toHaveBeenCalled();
  });
});
