import { describe, expect, it, vi } from "vitest";
import { Connection, PROTOCOL } from "../src/api/connection";
import { LaunchUnavailable } from "../src/api/launch";
import { RpcFailure, codes } from "../src/api/rpc";
import { FakeSocket, settle } from "./fakes";

const TOKEN = "ab".repeat(32);

function setup(getLaunch = () => Promise.resolve({ url: "ws://127.0.0.1:4100", token: TOKEN })) {
  const sockets: FakeSocket[] = [];
  const timers: (() => void)[] = [];
  const reported: unknown[] = [];
  const connection = new Connection({
    getLaunch,
    reportError: (error) => reported.push(error),
    openSocket: (url, protocols) => {
      const s = new FakeSocket(url, protocols);
      sockets.push(s);
      return s;
    },
    setTimer: (fn) => timers.push(fn),
    clearTimer: () => undefined,
  });
  const runTimers = () => {
    for (const fn of timers.splice(0)) fn();
  };
  return { connection, sockets, runTimers, reported };
}

async function handshake(socket: FakeSocket | undefined) {
  if (!socket) throw new Error("no socket");
  socket.open();
  await settle();
  const hello = socket.lastRequest();
  expect(hello.method).toBe("hello");
  expect(hello.params).toEqual({ api: 1 });
  socket.reply(hello.id, { api: 1, server: "0.1.0" });
  await settle();
}

describe("Connection", () => {
  it("opens 127.0.0.1 with the token as a subprotocol, then says hello", async () => {
    const { connection, sockets } = setup();
    const ready = vi.fn();
    connection.onReady(ready);
    connection.start();
    await settle();
    expect(sockets[0]?.url).toBe("ws://127.0.0.1:4100");
    expect(sockets[0]?.protocols).toEqual([PROTOCOL, `token.${TOKEN}`]);
    expect(sockets[0]?.url).not.toContain(TOKEN);
    expect(connection.status().kind).toBe("connecting");
    await handshake(sockets[0]);
    expect(connection.status()).toEqual({ kind: "ready", server: { api: 1, server: "0.1.0" } });
    expect(ready).toHaveBeenCalledTimes(1);
  });

  it("refuses requests before hello and answers them after", async () => {
    const { connection, sockets } = setup();
    await expect(connection.request("workspace.list", {})).rejects.toBeInstanceOf(RpcFailure);
    connection.start();
    await settle();
    await handshake(sockets[0]);
    const listed = connection.request("workspace.list", {});
    const req = sockets[0]?.lastRequest();
    expect(req?.method).toBe("workspace.list");
    sockets[0]?.reply(req?.id ?? 0, { workspaces: [] });
    await expect(listed).resolves.toEqual({ workspaces: [] });

    const sent = connection.request("conversation.send", { conversation: "c_1", text: "hi" });
    const r2 = sockets[0]?.lastRequest();
    sockets[0]?.fail(r2?.id ?? 0, codes.conflict, "a turn is running");
    await expect(sent).rejects.toMatchObject({ code: codes.conflict, message: "a turn is running" });
  });

  it("routes patch notices to their handlers", async () => {
    const { connection, sockets } = setup();
    const onPatch = vi.fn();
    connection.onPatch(onPatch);
    connection.start();
    await settle();
    await handshake(sockets[0]);
    sockets[0]?.notify({ topic: "workspace/dev", seq: 2, ops: [] });
    expect(onPatch).toHaveBeenCalledWith({ topic: "workspace/dev", seq: 2, ops: [] });
  });

  it("routes plugin.event to its handlers, not to the patch handlers, and ignores a malformed one", async () => {
    const { connection, sockets } = setup();
    const onPatch = vi.fn();
    const onEvent = vi.fn();
    connection.onPatch(onPatch);
    const off = connection.onPluginEvent(onEvent);
    connection.start();
    await settle();
    await handshake(sockets[0]);
    sockets[0]?.notify({ workspace: "dev", plugin: "demo", name: "rolled", data: { count: 3 } }, "plugin.event");
    sockets[0]?.notify({ workspace: "dev", plugin: "demo", name: "cleared" }, "plugin.event");
    sockets[0]?.notify({ workspace: "dev", name: "rolled", data: 1 }, "plugin.event");
    expect(onEvent.mock.calls).toEqual([
      [{ workspace: "dev", plugin: "demo", name: "rolled", data: { count: 3 } }],
      [{ workspace: "dev", plugin: "demo", name: "cleared", data: null }],
    ]);
    expect(onPatch).not.toHaveBeenCalled();
    off();
    sockets[0]?.notify({ workspace: "dev", plugin: "demo", name: "rolled", data: null }, "plugin.event");
    expect(onEvent).toHaveBeenCalledTimes(2);
  });

  it("fails waiting requests on a drop, reconnects and says hello again", async () => {
    const { connection, sockets, runTimers } = setup();
    const ready = vi.fn();
    connection.onReady(ready);
    connection.start();
    await settle();
    await handshake(sockets[0]);
    const lost = connection.request("workspace.list", {});
    sockets[0]?.drop();
    await expect(lost).rejects.toMatchObject({ code: codes.disconnected });
    expect(connection.status().kind).toBe("reconnecting");
    runTimers();
    await settle();
    expect(sockets).toHaveLength(2);
    await handshake(sockets[1]);
    expect(connection.status().kind).toBe("ready");
    expect(ready).toHaveBeenCalledTimes(2);
  });

  it("stops on an API mismatch instead of retrying", async () => {
    const { connection, sockets, runTimers } = setup();
    connection.start();
    await settle();
    sockets[0]?.open();
    await settle();
    const hello = sockets[0]?.lastRequest();
    sockets[0]?.fail(hello?.id ?? 0, codes.hello, "api mismatch", { api: 2, server: "9.0.0" });
    await settle();
    expect(connection.status().kind).toBe("failed");
    sockets[0]?.drop();
    runTimers();
    await settle();
    expect(sockets).toHaveLength(1);
  });

  it("stops when there is no backend to reach at all", async () => {
    const { connection, sockets } = setup(() => Promise.reject(new LaunchUnavailable("no app")));
    connection.start();
    await settle();
    expect(connection.status()).toEqual({ kind: "failed", reason: "no app" });
    expect(sockets).toHaveLength(0);
  });

  it("stays ready when an onReady handler throws, runs the others and reports the error", async () => {
    const { connection, sockets, runTimers, reported } = setup();
    const boom = new Error("handler bug");
    const after = vi.fn();
    connection.onReady(() => {
      throw boom;
    });
    connection.onReady(after);
    connection.start();
    await settle();
    await handshake(sockets[0]);
    expect(connection.status().kind).toBe("ready");
    expect(after).toHaveBeenCalledTimes(1);
    expect(reported).toEqual([boom]);
    expect(sockets[0]?.closed).toBe(false);

    // Not taken for an API mismatch: a drop still reconnects.
    sockets[0]?.drop();
    runTimers();
    await settle();
    expect(sockets).toHaveLength(2);
  });
});
