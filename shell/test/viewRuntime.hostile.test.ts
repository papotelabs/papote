// A view whose worker misbehaves: it throws, floods messages, answers after it was stopped,
// repeats call ids, posts what is not a message; and the notice registry under a flood.

import { describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { ViewEvents } from "../src/plugins/viewEvents";
import { PING_MS, ViewRuntime, callError } from "../src/plugins/runtime";
import { MAX_ERROR_DATA } from "../src/plugins/runtimeErrors";
import { FakeWorker } from "./fakes";

interface Call { handler: string; args: Record<string, unknown>; resolve: (v: unknown) => void; reject: (e: unknown) => void }

function setup(opts: { spawn?: () => FakeWorker; load?: () => Promise<string> } = {}) {
  const worker = new FakeWorker();
  const calls: Call[] = [];
  let now = 0;
  let tick: (() => void) | null = null;
  const later: (() => void)[] = [];
  let spawned = 0;
  const rt = new ViewRuntime(
    {
      load: opts.load ?? (() => Promise.resolve("// view")),
      spawn: () => { spawned += 1; return opts.spawn ? opts.spawn() : worker; },
      call: (handler, args) => new Promise((resolve, reject) => { calls.push({ handler, args, resolve, reject }); }),
      setTimer: (fn) => { tick = fn; return 1; },
      clearTimer: () => { tick = null; },
      later: (fn) => { later.push(fn); },
      now: () => now,
    },
    { slot: "shell.tab", context: { tab: "dice" } },
  );
  return {
    rt, worker, calls, later,
    spawned: () => spawned,
    advance(ms: number) { now += ms; tick?.(); },
    hasTimer: () => tick !== null,
  };
}

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));
const button = (id: string) => ({
  op: "insert", parent: "~", index: 0,
  node: { id, kind: "element", tag: "ui-button", props: {}, events: ["press"], children: [] },
});

describe("ViewRuntime: a worker that throws or will not start", () => {
  it("shows a failure when the worker cannot be spawned", async () => {
    const t = setup({ spawn: () => { throw new Error("CSP refused the blob"); } });
    await t.rt.start();
    expect(t.rt.state()).toEqual({ kind: "failed", reason: "The view could not start: CSP refused the blob" });
    expect(t.hasTimer()).toBe(false);
  });

  it("shows a failure for a load that rejects with something that is not an Error", async () => {
    // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors
    const t = setup({ load: () => Promise.reject({ weird: true }) });
    await t.rt.start();
    expect(t.rt.state()).toEqual({ kind: "failed", reason: "The view could not be loaded: unknown error" });
  });

  it("reads an uncaught error with no message", async () => {
    const t = setup();
    await t.rt.start();
    t.worker.onerror?.({});
    expect(t.rt.state()).toEqual({ kind: "failed", reason: "The view stopped on an error: unknown error" });
  });

  it("keeps the first failure: a later error, pong or dispose changes nothing", async () => {
    const t = setup();
    await t.rt.start();
    t.worker.emit({ t: "error", code: "exception", message: "first" });
    const handlers = [t.worker.onmessage, t.worker.onerror];
    expect(handlers).toEqual([null, null]);
    t.rt.fail("second");
    t.rt.dispose();
    expect(t.rt.state()).toEqual({ kind: "failed", reason: "The view failed: first" });
    expect(t.later).toHaveLength(0);
  });

  it("disposes twice harmlessly, terminating once", async () => {
    const t = setup();
    await t.rt.start();
    t.rt.dispose();
    t.rt.dispose();
    expect(t.later).toHaveLength(1);
    expect(t.worker.kinds().filter((k) => k === "dispose")).toHaveLength(1);
  });

  it("starts no worker when started after dispose", async () => {
    const t = setup();
    t.rt.dispose();
    await t.rt.start();
    expect(t.spawned()).toBe(0);
    expect(t.rt.state()).toEqual({ kind: "loading" });
  });

  it("still terminates a worker whose postMessage throws on dispose", async () => {
    const worker = new FakeWorker();
    const t = setup({ spawn: () => worker });
    await t.rt.start();
    worker.postMessage = () => { throw new Error("DataCloneError"); };
    expect(() => { t.rt.dispose(); }).not.toThrow();
    t.later[0]?.();
    expect(worker.terminated).toBe(true);
  });
});

describe("ViewRuntime: a worker that floods or lies", () => {
  it("ignores messages that are not of the contract", async () => {
    const t = setup();
    await t.rt.start();
    const before = t.worker.posted.length;
    for (const data of [null, undefined, "pong", 1, [], { t: "eval", code: "x" }, { t: "call", id: "1", handler: "x" }, { t: "mutations" }]) {
      t.worker.emit(data);
    }
    expect(t.rt.state()).toEqual({ kind: "running", drawn: false });
    expect(t.worker.posted).toHaveLength(before);
    expect(t.calls).toEqual([]);
  });

  it("survives ten thousand messages, and a flood of pongs keeps it alive", async () => {
    const t = setup();
    await t.rt.start();
    for (let i = 0; i < 10_000; i++) t.worker.emit({ t: "pong" });
    t.advance(PING_MS);
    t.worker.emit({ t: "pong" });
    t.advance(PING_MS);
    expect(t.rt.state().kind).toBe("running");
  });

  it("refuses each bad record of a big batch and keeps the good ones", async () => {
    const t = setup();
    await t.rt.start();
    const records = Array.from({ length: 1_000 }, (_, i) => (i % 2 === 0
      ? { op: "insert", parent: "~", index: 0, node: { id: `t${i}`, kind: "text", data: "<b>" } }
      : { op: "wiggle", i }));
    t.worker.emit({ t: "mutations", records });
    expect(t.rt.tree.rootChildren).toHaveLength(500);
    expect(t.worker.posted.filter((m) => (m as { t: string }).t === "error")).toHaveLength(500);
    expect(t.rt.state()).toEqual({ kind: "running", drawn: true });
  });

  it("relays a repeated call id twice and answers each", async () => {
    const t = setup();
    await t.rt.start();
    t.worker.emit({ t: "call", id: 1, handler: "roll", args: { n: 1 } });
    t.worker.emit({ t: "call", id: 1, handler: "roll", args: { n: 2 } });
    t.calls[1]?.resolve("second");
    t.calls[0]?.resolve("first");
    await flush();
    expect(t.worker.posted.filter((m) => (m as { t: string }).t === "result")).toEqual([
      { t: "result", id: 1, ok: true, value: "second" },
      { t: "result", id: 1, ok: true, value: "first" },
    ]);
  });

  it("posts no result to a worker stopped while its call ran", async () => {
    const t = setup();
    await t.rt.start();
    t.worker.emit({ t: "call", id: 1, handler: "slow", args: {} });
    t.rt.dispose();
    const before = t.worker.posted.length;
    t.calls[0]?.resolve("late");
    await flush();
    expect(t.worker.posted).toHaveLength(before);
  });

  it("answers a call whose relay throws something odd", async () => {
    const t = setup();
    await t.rt.start();
    t.worker.emit({ t: "call", id: 3, handler: "h", args: {} });
    t.calls[0]?.reject(undefined);
    await flush();
    expect(t.worker.posted.at(-1)).toEqual({ t: "result", id: 3, ok: false, error: { code: "exception", message: "unknown error" } });
  });

  it("sends no event for a node it never drew, nor an event the node does not listen to", async () => {
    const t = setup();
    await t.rt.start();
    t.worker.emit({ t: "mutations", records: [button("b")] });
    const before = t.worker.posted.length;
    t.rt.event("b", "__proto__");
    t.rt.event("__proto__", "press");
    t.rt.event("constructor", "press");
    t.rt.input("b", "typed"); // a button has no input event
    expect(t.worker.posted).toHaveLength(before);
  });
});

describe("callError: errors of every shape", () => {
  it("reads a handler's error only when it has a text message", () => {
    expect(callError(new RpcFailure({ code: codes.pluginError, message: "m", data: { code: { x: 1 }, message: "inner" } })))
      .toEqual({ code: codes.pluginError, message: "inner" });
    expect(callError(new RpcFailure({ code: codes.pluginError, message: "outer", data: { message: 5 } })))
      .toEqual({ code: codes.pluginError, message: "outer" });
    expect(callError(new RpcFailure({ code: codes.pluginError, message: "outer", data: "text" })))
      .toEqual({ code: codes.pluginError, message: "outer" });
    expect(callError("plain")).toEqual({ code: "exception", message: "plain" });
    expect(callError(null)).toEqual({ code: "exception", message: "unknown error" });
  });

  it("passes the handler's own data on when it is a small object, and only then", () => {
    const failure = (data: unknown) => new RpcFailure({ code: codes.pluginError, message: "outer", data: { code: -1, message: "inner", data } });
    expect(callError(failure({ reason: "needs-approval" })))
      .toEqual({ code: -1, message: "inner", data: { reason: "needs-approval" } });
    expect(callError(failure("needs-approval"))).toEqual({ code: -1, message: "inner" });
    expect(callError(failure(["needs-approval"]))).toEqual({ code: -1, message: "inner" });
    expect(callError(failure(null))).toEqual({ code: -1, message: "inner" });
    expect(callError(failure({ blob: "x".repeat(MAX_ERROR_DATA) }))).toEqual({ code: -1, message: "inner" });
    // Not the data of another error, such as -32005's { reason }: only a handler's own.
    expect(callError(new RpcFailure({ code: codes.pluginUnavailable, message: "gone", data: { reason: "timeout" } })))
      .toEqual({ code: codes.pluginUnavailable, message: "gone" });
  });
});

describe("ViewEvents: floods and odd names", () => {
  const event = (workspace: string, plugin: string, name = "tick", data: unknown = null) => ({ workspace, plugin, name, data });

  it("delivers ten thousand events in order to each running view", async () => {
    const registry = new ViewEvents();
    const a = setup();
    const b = setup();
    await a.rt.start();
    await b.rt.start();
    registry.add("dev", "demo", a.rt);
    registry.add("dev", "demo", b.rt);
    for (let i = 0; i < 10_000; i++) registry.deliver(event("dev", "demo", "tick", i));
    for (const v of [a, b]) {
      const data = v.worker.posted.filter((m) => (m as { t: string }).t === "view-event").map((m) => (m as { data: number }).data);
      expect(data).toHaveLength(10_000);
      expect(data[9_999]).toBe(9_999);
    }
  });

  it("delivers nothing for a workspace or plugin named like Object's properties", () => {
    const registry = new ViewEvents();
    expect(() => {
      registry.deliver(event("__proto__", "constructor"));
      registry.deliver(event("constructor", "__proto__"));
    }).not.toThrow();
    expect(registry.count("__proto__", "constructor")).toBe(0);
  });

  it("keeps a workspace and plugin apart when their names could run together", async () => {
    const registry = new ViewEvents();
    const v = setup();
    await v.rt.start();
    registry.add("dev-a", "b", v.rt);
    registry.deliver(event("dev", "a-b"));
    registry.deliver(event("dev-", "ab"));
    expect(v.worker.posted.filter((m) => (m as { t: string }).t === "view-event")).toEqual([]);
  });

  it("lets a view leave while it hears an event; the others still hear it", () => {
    const registry = new ViewEvents();
    const heard: string[] = [];
    let leaveA: () => void = () => undefined;
    leaveA = registry.add("dev", "demo", { viewEvent: () => { heard.push("a"); leaveA(); } });
    registry.add("dev", "demo", { viewEvent: () => { heard.push("b"); } });
    registry.deliver(event("dev", "demo"));
    registry.deliver(event("dev", "demo"));
    expect(heard).toEqual(["a", "b", "b"]);
    expect(registry.count("dev", "demo")).toBe(1);
  });

  it("adds and leaves a thousand times without keeping anything", () => {
    const registry = new ViewEvents();
    for (let i = 0; i < 1_000; i++) {
      const leave = registry.add("dev", `p${i % 10}`, { viewEvent: () => undefined });
      leave();
      leave();
    }
    for (let i = 0; i < 10; i++) expect(registry.count("dev", `p${i}`)).toBe(0);
  });
});
