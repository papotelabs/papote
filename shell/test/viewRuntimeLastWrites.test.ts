// A view's last writes to its store while it is disposed (runtime.ts `dispose`): the SDK's kept
// state flushes at dispose, and the `state-set` messages it posts during the grace are still kept.
// Every other message is dropped, and the worker is still stopped after the grace.

import { describe, expect, it } from "vitest";
import { ViewRuntime } from "../src/plugins/runtime";
import { FakeWorker, settle } from "./fakes";

function setup() {
  const worker = new FakeWorker();
  const later: (() => void)[] = [];
  const sets: [string, unknown][] = [];
  const calls: string[] = [];
  const toasts: unknown[] = [];
  const rt = new ViewRuntime(
    {
      load: () => Promise.resolve("// view"),
      spawn: () => worker,
      call: (handler) => { calls.push(handler); return Promise.resolve(null); },
      setTimer: () => 1,
      clearTimer: () => undefined,
      later: (fn) => { later.push(fn); },
      toast: (message) => { toasts.push(message); },
      viewState: {
        get: () => Promise.resolve({}),
        set: (key, value) => { sets.push([key, value]); return Promise.resolve(); },
      },
    },
    { slot: "shell.tab", context: {} },
  );
  return { rt, worker, later, sets, calls, toasts };
}

describe("ViewRuntime: the last writes of a disposed view", () => {
  it("keeps the state-set messages of the grace, answers none, and drops every other message", async () => {
    const t = setup();
    await t.rt.start();
    t.rt.dispose();
    const posted = t.worker.posted.length;
    t.worker.emit({ t: "state-set", id: 7, key: "tree.sort", value: "date" });
    t.worker.emit({ t: "state-set", id: 8, key: "note.draft", value: null });
    t.worker.emit({ t: "call", id: 9, handler: "run", args: {} });
    t.worker.emit({ t: "toast", id: "x", text: "late" });
    t.worker.emit({ t: "state-get", id: 10 });
    t.worker.emit({ t: "state-set", id: 11, key: "bad key", value: 1 });
    await settle();
    expect(t.sets).toEqual([["tree.sort", "date"], ["note.draft", null]]);
    expect(t.calls).toEqual([]);
    expect(t.toasts).toEqual([]);
    expect(t.worker.posted).toHaveLength(posted);
    expect(t.later).toHaveLength(1);
    t.later[0]?.();
    expect(t.worker.terminated).toBe(true);
  });

  it("keeps at most as many last writes as a plugin has keys", async () => {
    const t = setup();
    await t.rt.start();
    t.rt.dispose();
    for (let i = 0; i < 250; i++) t.worker.emit({ t: "state-set", id: i, key: "k", value: i });
    await settle();
    expect(t.sets).toHaveLength(200);
  });

  it("keeps nothing from a view that failed: it is stopped at once", async () => {
    const t = setup();
    await t.rt.start();
    t.rt.fail("broken");
    t.worker.emit({ t: "state-set", id: 1, key: "k", value: 1 });
    await settle();
    expect(t.sets).toEqual([]);
  });
});
