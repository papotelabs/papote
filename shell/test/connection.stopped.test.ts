// Row 113: the connection's `stopped` status, set by `stop()` and kept until `start()`, with no
// reconnect while it lasts.

import { describe, expect, it } from "vitest";
import { Connection, type ConnectionDeps } from "../src/api/connection";
import type { Launch } from "../src/api/launch";
import { FakeSocket, settle } from "./fakes";

const TOKEN = "ab".repeat(32);

interface Timer { fn: () => void; ms: number }

function setup(getLaunch: ConnectionDeps["getLaunch"] = () => Promise.resolve({ url: "ws://127.0.0.1:4100", token: TOKEN })) {
  const sockets: FakeSocket[] = [];
  const timers: Timer[] = [];
  const connection = new Connection({
    getLaunch,
    openSocket: (url, protocols) => {
      const s = new FakeSocket(url, protocols);
      sockets.push(s);
      return s;
    },
    setTimer: (fn, ms) => { const t = { fn, ms }; timers.push(t); return t; },
    // Cleared timers leave the list (hello's own, once answered).
    clearTimer: (handle) => { const i = timers.indexOf(handle as Timer); if (i >= 0) timers.splice(i, 1); },
  });
  const socket = (i: number): FakeSocket => {
    const s = sockets[i];
    if (!s) throw new Error(`no socket ${i}`);
    return s;
  };
  return { connection, sockets, timers, socket };
}

async function handshake(socket: FakeSocket) {
  socket.open();
  await settle();
  socket.reply(socket.lastRequest().id, { api: 1, server: "0.1.0" });
  await settle();
}

async function ready() {
  const t = setup();
  t.connection.start();
  await settle();
  await handshake(t.socket(0));
  expect(t.connection.status().kind).toBe("ready");
  return t;
}

describe("Connection: the stopped status", () => {
  it("is stopped after stop, from ready, and stays so while late events arrive", async () => {
    const { connection, socket, timers, sockets } = await ready();
    connection.stop();
    expect(connection.status()).toEqual({ kind: "stopped" });
    expect(connection.isReady()).toBe(false);
    socket(0).drop(); // the close the browser reports late
    socket(0).reply(999, { api: 1, server: "0.1.0" });
    await settle();
    expect(connection.status()).toEqual({ kind: "stopped" });
    expect(timers).toHaveLength(0);
    expect(sockets).toHaveLength(1);
  });

  it("is stopped after stop while reconnecting, and the pending retry never opens", async () => {
    const { connection, socket, timers, sockets } = await ready();
    socket(0).drop();
    expect(connection.status().kind).toBe("reconnecting");
    connection.stop();
    expect(connection.status()).toEqual({ kind: "stopped" });
    for (const t of timers.splice(0)) t.fn(); // a timer the clear missed
    await settle();
    expect(sockets).toHaveLength(1);
    expect(connection.status()).toEqual({ kind: "stopped" });
  });

  it("is stopped after stop while the launch is read, even when it then fails", async () => {
    let reject: (e: unknown) => void = () => undefined;
    const { connection, sockets, timers } = setup(() => new Promise<Launch>((_, rej) => { reject = rej; }));
    connection.start();
    connection.stop();
    reject(new Error("sidecar down"));
    await settle();
    expect(connection.status()).toEqual({ kind: "stopped" });
    expect(timers).toHaveLength(0);
    expect(sockets).toHaveLength(0);
  });

  it("is stopped after stop during hello, and a late hello answer does not make it ready", async () => {
    const { connection, socket } = setup();
    connection.start();
    await settle();
    socket(0).open();
    await settle();
    const hello = socket(0).lastRequest().id;
    connection.stop();
    socket(0).reply(hello, { api: 1, server: "0.1.0" });
    await settle();
    expect(connection.status()).toEqual({ kind: "stopped" });
  });

  it("start after stop connects again: connecting, then ready", async () => {
    const { connection, socket } = await ready();
    connection.stop();
    connection.start();
    expect(connection.status()).toEqual({ kind: "connecting" });
    await settle();
    await handshake(socket(1));
    expect(connection.status().kind).toBe("ready");
  });

  it("start after a failed handshake connects again rather than staying failed", async () => {
    const { connection, socket } = setup();
    connection.start();
    await settle();
    socket(0).open();
    await settle();
    socket(0).reply(socket(0).lastRequest().id, { api: 2, server: "9.0.0" });
    await settle();
    expect(connection.status().kind).toBe("failed");
    connection.start();
    expect(connection.status()).toEqual({ kind: "connecting" });
  });
});
