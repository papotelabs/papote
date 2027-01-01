// A view's one-delivery context facts (ViewRuntime.setContext's `once`, a tab's `clickedLink`):
// added to the next `context` or first `init` only, sent even when the context is the same, never
// kept for a later one, and dropped when a new context comes without them before they are told.

import { describe, expect, it } from "vitest";
import { ViewRuntime } from "../src/plugins/runtime";
import { FakeWorker } from "./fakes";

function setup() {
  const worker = new FakeWorker();
  const rt = new ViewRuntime(
    { load: () => Promise.resolve("// view"), spawn: () => worker, call: () => Promise.resolve(null), setTimer: () => 1, clearTimer: () => undefined },
    { slot: "shell.tab", context: { tab: "browser", query: {} } },
  );
  const told = () => worker.posted
    .filter((m): m is { t: string; context: Record<string, unknown> } => ["init", "context"].includes((m as { t: string }).t))
    .map((m) => m.context);
  return { rt, worker, told };
}

describe("ViewRuntime: one-delivery context facts", () => {
  it("adds them to the first init only, not to a repeated init", async () => {
    const t = setup();
    t.rt.setContext({ tab: "browser", query: { open: "x" } }, { clickedLink: "x" });
    // The effect runs again once they are taken: the same context, without them, changes nothing.
    t.rt.setContext({ tab: "browser", query: { open: "x" } });
    await t.rt.start();
    t.rt.setEnvironment({ size: "wide" });
    expect(t.told()).toEqual([
      { tab: "browser", query: { open: "x" }, clickedLink: "x" },
      { tab: "browser", query: { open: "x" } },
    ]);
  });

  it("sends them in a context of their own even when the context is the same", async () => {
    const t = setup();
    await t.rt.start();
    t.rt.setContext({ tab: "browser", query: {} }, { clickedLink: "x" });
    t.rt.setContext({ tab: "browser", query: {} });
    expect(t.told()).toEqual([{ tab: "browser", query: {} }, { tab: "browser", query: {}, clickedLink: "x" }]);
  });

  it("drops them when the address moves on before the view starts", async () => {
    const t = setup();
    t.rt.setContext({ tab: "browser", query: { open: "x" } }, { clickedLink: "x" });
    t.rt.setContext({ tab: "browser", query: { open: "y" } });
    await t.rt.start();
    expect(t.told()).toEqual([{ tab: "browser", query: { open: "y" } }]);
  });
});
