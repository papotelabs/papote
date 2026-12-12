// A view's `plugin.call` carries `view` = "<slot>:<id>" from the shell's props; a worker's message cannot set it.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { FakeWorker } from "./fakes";

const fakes = vi.hoisted(() => ({
  request: vi.fn<(method: string, params: unknown, options?: unknown) => Promise<unknown>>(),
}));

vi.mock("../src/state/client", () => ({
  connection: { request: fakes.request, onPluginEvent: () => () => undefined, onPluginReloaded: () => () => undefined },
  messageOf: (error: unknown) => (error instanceof Error ? error.message : String(error)),
  useTopic: () => () => ({ status: "loading" }),
}));
vi.mock("../src/state/router", () => ({
  navigate: () => undefined,
  currentSearch: () => "",
  route: () => ({ name: "home" }),
}));
vi.mock("../src/state/toasts", () => ({ toasts: { pushView: () => undefined, endOwner: () => undefined } }));

const { viewDeps, callPlugin } = await import("../src/state/plugins");
const { ViewRuntime } = await import("../src/plugins/runtime");

beforeEach(() => {
  fakes.request.mockReset();
  fakes.request.mockResolvedValue({ value: 1 });
});

describe("plugin.call from a view", () => {
  it("sends the view the shell gave, and ignores one in the worker's message", async () => {
    const worker = new FakeWorker();
    const deps = { ...viewDeps("dev", "dice", "views/tab.js", "shell.tab:dice"), load: () => Promise.resolve(""), spawn: () => worker };
    const rt = new ViewRuntime(deps, { slot: "shell.tab", context: {} });
    await rt.start();
    worker.emit({ t: "call", id: 1, handler: "roll", args: {}, view: "shell.tab:other", workspace: "x", plugin: "evil" });
    await vi.waitFor(() => { expect(fakes.request).toHaveBeenCalled(); });
    expect(fakes.request).toHaveBeenCalledWith("plugin.call", { workspace: "dev", plugin: "dice", view: "shell.tab:dice", handler: "roll", args: {} });
    rt.dispose();
  });

  it("sends progress: true and routes the reports only for a call that asked for them", async () => {
    const worker = new FakeWorker();
    const deps = { ...viewDeps("dev", "dice", "views/tab.js", "shell.tab:dice"), load: () => Promise.resolve(""), spawn: () => worker };
    const rt = new ViewRuntime(deps, { slot: "shell.tab", context: {} });
    await rt.start();
    worker.emit({ t: "call", id: 1, handler: "index", args: {}, progress: true });
    await vi.waitFor(() => { expect(fakes.request).toHaveBeenCalled(); });
    const [method, params, options] = fakes.request.mock.calls[0] ?? [];
    expect(method).toBe("plugin.call");
    expect(params).toEqual({ workspace: "dev", plugin: "dice", view: "shell.tab:dice", handler: "index", args: {}, progress: true });
    const onProgress = (options as { onProgress?: (p: { progress: number }) => void } | undefined)?.onProgress;
    onProgress?.({ progress: 1 });
    expect(worker.posted.at(-1)).toEqual({ t: "call-progress", id: 1, progress: 1 });
    rt.dispose();
  });

  it("leaves menus and badges (callPlugin) without a view", async () => {
    await callPlugin("dev", "dice", "roll", {});
    expect(fakes.request.mock.calls[0]?.[1]).not.toHaveProperty("view");
  });
});
