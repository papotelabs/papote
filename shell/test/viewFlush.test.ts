// @vitest-environment jsdom
// The window being hidden is told to the running views (plugins/pageHide.ts, runtime.ts `flush`):
// `visibilitychange` to hidden and `pagehide` reach every listener, a running view gets `flush`,
// one not started yet or disposed gets nothing.

import { afterEach, describe, expect, it, vi } from "vitest";
import { onPageHide } from "../src/plugins/pageHide";
import { ViewRuntime } from "../src/plugins/runtime";
import { FakeWorker } from "./fakes";

function setVisibility(state: DocumentVisibilityState): void {
  Object.defineProperty(document, "visibilityState", { value: state, configurable: true });
}

afterEach(() => {
  setVisibility("visible");
});

function runtime() {
  const worker = new FakeWorker();
  const rt = new ViewRuntime(
    { load: () => Promise.resolve("// view"), spawn: () => worker, call: () => Promise.resolve(null), setTimer: () => 1, clearTimer: () => undefined, later: () => undefined },
    { slot: "shell.tab", context: {} },
  );
  return { rt, worker };
}

const flushes = (worker: FakeWorker) => worker.posted.filter((m) => (m as { t?: unknown }).t === "flush").length;

describe("onPageHide", () => {
  it("tells each listener when the window is hidden or left, until it stops listening", () => {
    const heard: string[] = [];
    const stopA = onPageHide(() => { heard.push("a"); });
    const stopB = onPageHide(() => { throw new Error("broken"); });
    const stopC = onPageHide(() => { heard.push("c"); });
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    setVisibility("hidden");
    document.dispatchEvent(new Event("visibilitychange"));
    expect(heard).toEqual(["a", "c"]);
    expect(warn).toHaveBeenCalledTimes(1);
    setVisibility("visible");
    document.dispatchEvent(new Event("visibilitychange"));
    expect(heard).toEqual(["a", "c"]);
    stopA();
    window.dispatchEvent(new Event("pagehide"));
    expect(heard).toEqual(["a", "c", "c"]);
    stopB();
    stopC();
    warn.mockRestore();
  });
});

describe("ViewRuntime.flush", () => {
  it("posts flush to a running view only", async () => {
    const { rt, worker } = runtime();
    rt.flush();
    expect(flushes(worker)).toBe(0);
    await rt.start();
    rt.flush();
    expect(flushes(worker)).toBe(1);
    rt.dispose();
    rt.flush();
    expect(flushes(worker)).toBe(1);
  });
});
