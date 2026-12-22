// The connection's own limits (wiki: Agent protocol, "Connection"): a `hello` never answered closes
// the socket so it is tried again; a request given a time limit rejects with `codes.timeout` and
// is forgotten; a send that throws rejects with `RpcFailure` and leaves nothing waiting; a pushed
// handler that throws neither stops the others nor escapes the socket's handler.

import { describe, expect, it, vi } from "vitest";
import { Connection, HELLO_TIMEOUT_MS } from "../src/api/connection";
import { RpcFailure, codes } from "../src/api/rpc";
import { FakeSocket, settle } from "./fakes";

const TOKEN = "ab".repeat(32);

interface Timer { fn: () => void; ms: number }

function setup(reportError?: (e: unknown) => void) {
  const sockets: FakeSocket[] = [];
  const timers: Timer[] = [];
  const connection = new Connection({
    getLaunch: () => Promise.resolve({ url: "ws://127.0.0.1:4100", token: TOKEN }),
    openSocket: (url, protocols) => { const s = new FakeSocket(url, protocols); sockets.push(s); return s; },
    setTimer: (fn, ms) => { const t = { fn, ms }; timers.push(t); return t; },
    clearTimer: (handle) => { const i = timers.indexOf(handle as Timer); if (i >= 0) timers.splice(i, 1); },
    ...(reportError ? { reportError } : {}),
  });
  const runTimers = () => { for (const t of timers.splice(0)) t.fn(); };
  const socket = (i: number): FakeSocket => {
    const s = sockets[i];
    if (!s) throw new Error(`no socket ${String(i)}`);
    return s;
  };
  return { connection, timers, runTimers, socket };
}

async function handshake(socket: FakeSocket) {
  socket.open();
  await settle();
  socket.reply(socket.lastRequest().id, { api: 1, server: "0.1.0" });
  await settle();
}

async function ready(reportError?: (e: unknown) => void) {
  const t = setup(reportError);
  t.connection.start();
  await settle();
  await handshake(t.socket(0));
  return t;
}

/** Records how a promise settled, without awaiting it. */
function track(promise: Promise<unknown>) {
  const out: { state: "pending" | "resolved" | "rejected"; value?: unknown } = { state: "pending" };
  promise.then(
    (value) => { out.state = "resolved"; out.value = value; },
    (error: unknown) => { out.state = "rejected"; out.value = error; },
  );
  return out;
}

describe("Connection: its own limits", () => {
  it("settles a request when sending throws", async () => {
    const { connection, socket } = await ready();
    socket(0).send = () => { throw new Error("InvalidStateError"); };
    const pending = track(connection.request("workspace.list", {}));
    await settle();
    expect(pending.state).toBe("rejected");
    expect(pending.value).toBeInstanceOf(RpcFailure);
    expect(pending.value).toMatchObject({ code: codes.disconnected });
    // Nothing is left waiting: a later answer with that id settles nothing and throws nothing.
    socket(0).reply(1, { workspaces: [] });
    await settle();
    expect(connection.status().kind).toBe("ready");
  });

  it("closes a socket whose hello is never answered, so it is tried again", async () => {
    const { connection, socket, timers, runTimers } = setup();
    connection.start();
    await settle();
    socket(0).open();
    await settle();
    expect(timers.map((t) => t.ms)).toEqual([HELLO_TIMEOUT_MS]);
    runTimers();
    await settle();
    expect(socket(0).closed).toBe(true);
    socket(0).drop(); // the browser's close event
    expect(connection.status()).toMatchObject({ kind: "reconnecting", attempt: 1 });
  });

  it("rejects a request given a time limit once it passes, and forgets it", async () => {
    const { connection, socket, timers } = await ready();
    const pending = track(connection.request("workspace.list", {}, { timeoutMs: 5000 }));
    const timer = timers.find((t) => t.ms === 5000);
    if (!timer) throw new Error("no request timer");
    const { id } = socket(0).lastRequest();
    timer.fn();
    await settle();
    expect(pending.value).toBeInstanceOf(RpcFailure);
    expect(pending.value).toMatchObject({ code: codes.timeout });
    socket(0).reply(id, { workspaces: [] });
    await settle();
    expect(pending.state).toBe("rejected");
  });

  it("runs every pushed handler of a message when one throws, and reports the error", async () => {
    const reported: unknown[] = [];
    const { connection, socket } = await ready((e) => { reported.push(e); });
    const s = socket(0);
    const after = vi.fn();
    connection.onPatch(() => { throw new Error("faulty listener"); });
    connection.onPatch(after);
    expect(() => { s.notify({ topic: "workspace/dev", seq: 1, ops: [] }); }).not.toThrow();
    expect(after).toHaveBeenCalledTimes(1);
    expect(reported).toHaveLength(1);
  });
});
