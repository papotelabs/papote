// Progress of a view's long handler call (wiki: Plugin runtime, "Long handler calls"): the
// connection routes `plugin.callProgress` to its request by id until the answer; the runtime asks
// for progress only when the worker did and posts each report as `call-progress` before the
// `result`; a handler's error `data` reaches the worker as it came (wiki: Remote rendering).

import { describe, expect, it, vi } from "vitest";
import { Connection } from "../src/api/connection";
import type { CallProgress } from "../src/api/incomingWire";
import { RpcFailure } from "../src/api/rpc";
import { ViewRuntime, type RuntimeDeps } from "../src/plugins/runtime";
import { HANDLER_ERROR } from "../src/plugins/runtimeErrors";
import { FakeSocket, FakeWorker, settle } from "./fakes";

async function readyConnection() {
  const sockets: FakeSocket[] = [];
  const connection = new Connection({
    getLaunch: () => Promise.resolve({ url: "ws://127.0.0.1:4100", token: "ab".repeat(32) }),
    openSocket: (url, protocols) => { const s = new FakeSocket(url, protocols); sockets.push(s); return s; },
    setTimer: () => null,
    clearTimer: () => undefined,
  });
  connection.start();
  await settle();
  const socket = sockets[0];
  if (!socket) throw new Error("no socket");
  socket.open();
  await settle();
  socket.reply(socket.lastRequest().id, { api: 1, server: "0.1.0" });
  await settle();
  return { connection, socket };
}

const CALL = { workspace: "dev", plugin: "dice", handler: "index", args: {}, progress: true };

describe("Connection: plugin.callProgress", () => {
  it("routes each report of a request to its onProgress, in order, until its answer", async () => {
    const { connection, socket } = await readyConnection();
    const seen: CallProgress[] = [];
    const answer = connection.request("plugin.call", CALL, { onProgress: (p) => { seen.push(p); } });
    const { id } = socket.lastRequest();
    socket.notify({ requestId: id, progress: 1, total: 2 }, "plugin.callProgress");
    socket.notify({ requestId: id + 1, progress: 9 }, "plugin.callProgress"); // another request's
    socket.notify({ requestId: id, progress: -1 }, "plugin.callProgress"); // badly made
    socket.notify({ requestId: id, progress: 2, total: 2, message: "Done" }, "plugin.callProgress");
    socket.reply(id, { value: "ok" });
    await expect(answer).resolves.toEqual({ value: "ok" });
    socket.notify({ requestId: id, progress: 3 }, "plugin.callProgress"); // after the answer
    expect(seen).toEqual([{ progress: 1, total: 2 }, { progress: 2, total: 2, message: "Done" }]);
  });

  it("forgets the route when the request fails", async () => {
    const { connection, socket } = await readyConnection();
    const onProgress = vi.fn();
    const answer = connection.request("plugin.call", CALL, { onProgress });
    const { id } = socket.lastRequest();
    socket.fail(id, -32005, "no answer nor progress within 15 s");
    await expect(answer).rejects.toBeInstanceOf(RpcFailure);
    socket.notify({ requestId: id, progress: 1 }, "plugin.callProgress");
    expect(onProgress).not.toHaveBeenCalled();
  });
});

function runtimeWith(call: RuntimeDeps["call"]) {
  const worker = new FakeWorker();
  const rt = new ViewRuntime({ load: () => Promise.resolve(""), spawn: () => worker, call }, { slot: "shell.tab", context: {} });
  return { rt, worker };
}

describe("ViewRuntime: a call's progress and error data", () => {
  it("asks for progress only when the worker did, and posts each report before the result", async () => {
    let report: ((p: CallProgress) => void) | undefined;
    let finish: (value: unknown) => void = () => undefined;
    const call = vi.fn<RuntimeDeps["call"]>((_h, _a, onProgress) => {
      report = onProgress;
      return new Promise((resolve) => { finish = resolve; });
    });
    const { rt, worker } = runtimeWith(call);
    await rt.start();
    worker.emit({ t: "call", id: 7, handler: "index", args: {}, progress: true });
    expect(report).toBeTypeOf("function");
    report?.({ progress: 1, total: 2 });
    report?.({ progress: 2, total: 2, message: "Done" });
    finish("ok");
    await settle();
    expect(worker.posted.slice(1)).toEqual([
      { t: "call-progress", id: 7, progress: 1, total: 2 },
      { t: "call-progress", id: 7, progress: 2, total: 2, message: "Done" },
      { t: "result", id: 7, ok: true, value: "ok" },
    ]);
    rt.dispose();
  });

  it("passes no onProgress for a call without the flag (or with another value)", async () => {
    const call = vi.fn<RuntimeDeps["call"]>(() => Promise.resolve(1));
    const { rt, worker } = runtimeWith(call);
    await rt.start();
    worker.emit({ t: "call", id: 1, handler: "roll", args: {} });
    worker.emit({ t: "call", id: 2, handler: "roll", args: {}, progress: "yes" });
    await settle();
    expect(call.mock.calls.map((c) => c[2])).toEqual([undefined, undefined]);
    rt.dispose();
  });

  it("gives the worker the handler's error data, and none when it gave none", async () => {
    const call = vi.fn<RuntimeDeps["call"]>((handler) => Promise.reject(new RpcFailure({
      code: HANDLER_ERROR,
      message: "handler error",
      data: handler === "with" ? { code: 1, message: "Needs your OK", data: { reason: "needs-approval" } } : { code: 1, message: "No" },
    })));
    const { rt, worker } = runtimeWith(call);
    await rt.start();
    worker.emit({ t: "call", id: 1, handler: "with", args: {} });
    worker.emit({ t: "call", id: 2, handler: "without", args: {} });
    await settle();
    expect(worker.posted.slice(1)).toEqual([
      { t: "result", id: 1, ok: false, error: { code: 1, message: "Needs your OK", data: { reason: "needs-approval" } } },
      { t: "result", id: 2, ok: false, error: { code: 1, message: "No" } },
    ]);
    rt.dispose();
  });
});
