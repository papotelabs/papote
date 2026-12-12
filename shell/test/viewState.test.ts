// A view's own store (plugins/viewState.ts): `state-get` and `state-set` read from what the worker
// posted, checked again, sent with the view's own workspace and plugin, answered as a `result`.

import { describe, expect, it, vi } from "vitest";
import { parseWorkerMessage } from "../src/plugins/protocol";
import { ViewRuntime } from "../src/plugins/runtime";
import type { ViewStateDeps } from "../src/plugins/viewState";
import { FakeWorker } from "./fakes";

const flush = () => new Promise((r) => setTimeout(r, 0));

async function running(viewState: ViewStateDeps | null) {
  const worker = new FakeWorker();
  const rt = new ViewRuntime(
    { load: () => Promise.resolve("// view"), spawn: () => worker, call: () => Promise.resolve(null), setTimer: () => 1, clearTimer: () => undefined, later: () => undefined, workspace: "dev", viewState },
    { slot: "shell.tab", context: {} },
  );
  await rt.start();
  worker.posted = [];
  return { worker };
}

function deps() {
  return {
    get: vi.fn<ViewStateDeps["get"]>(() => Promise.resolve({ sort: "name" })),
    set: vi.fn<ViewStateDeps["set"]>(() => Promise.resolve()),
  };
}

describe("reading state messages", () => {
  it("reads a get and a set, a malformed one as refused, one without an id as nothing", () => {
    expect(parseWorkerMessage({ t: "state-get", id: 1 })).toEqual({ t: "state-get", id: 1, keys: undefined, problem: null });
    expect(parseWorkerMessage({ t: "state-get", id: 2, keys: ["a", "b"] })).toEqual({ t: "state-get", id: 2, keys: ["a", "b"], problem: null });
    expect(parseWorkerMessage({ t: "state-get", id: 3, keys: ["a b"] })).toMatchObject({ id: 3, keys: undefined, problem: expect.any(String) as string });
    expect(parseWorkerMessage({ t: "state-set", id: 4, key: "k", value: null })).toEqual({ t: "state-set", id: 4, key: "k", value: null, problem: null });
    expect(parseWorkerMessage({ t: "state-set", id: 5, key: "k" })).toMatchObject({ id: 5, problem: expect.stringContaining("JSON") as string });
    expect(parseWorkerMessage({ t: "state-set", id: 6, key: "x".repeat(65), value: 1 })).toMatchObject({ id: 6, problem: expect.stringContaining("key") as string });
    expect(parseWorkerMessage({ t: "state-get" })).toBeNull();
  });
});

describe("answering state messages", () => {
  it("gets through the bound deps and answers { values }", async () => {
    const d = deps();
    const { worker } = await running(d);
    worker.emit({ t: "state-get", id: 7, keys: ["sort"] });
    await flush();
    expect(d.get).toHaveBeenCalledWith(["sort"]);
    expect(worker.posted).toContainEqual({ t: "result", id: 7, ok: true, value: { values: { sort: "name" } } });
  });

  it("sets through the bound deps, null as a removal, and answers null", async () => {
    const d = deps();
    const { worker } = await running(d);
    worker.emit({ t: "state-set", id: 8, key: "sort", value: null });
    await flush();
    expect(d.set).toHaveBeenCalledWith("sort", null);
    expect(worker.posted).toContainEqual({ t: "result", id: 8, ok: true, value: null });
  });

  it("refuses a malformed message without calling the server, and outside a workspace", async () => {
    const d = deps();
    const { worker } = await running(d);
    worker.emit({ t: "state-set", id: 9, key: "bad key", value: 1 });
    await flush();
    expect(d.set).not.toHaveBeenCalled();
    expect(worker.posted).toContainEqual(expect.objectContaining({ t: "result", id: 9, ok: false, error: expect.objectContaining({ code: "invalid" }) as unknown }));
    const none = await running(null);
    none.worker.emit({ t: "state-get", id: 10 });
    await flush();
    expect(none.worker.posted).toContainEqual(expect.objectContaining({ t: "result", id: 10, ok: false, error: expect.objectContaining({ code: "no-workspace" }) as unknown }));
  });

  it("passes the server's refusal on with its code and words", async () => {
    const d = deps();
    d.set.mockRejectedValueOnce(Object.assign(new Error("at most 200 keys"), { code: -32602 }));
    const { worker } = await running(d);
    worker.emit({ t: "state-set", id: 11, key: "k", value: 1 });
    await flush();
    expect(worker.posted).toContainEqual(expect.objectContaining({ t: "result", id: 11, ok: false, error: expect.objectContaining({ message: expect.stringContaining("200 keys") as string }) as unknown }));
  });
});
