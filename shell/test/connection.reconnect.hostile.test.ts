// A reconnect in the middle of calls: answers that arrive for a request the dropped socket owned,
// notifications that come before the new hello, answers repeated across sockets, and ids that keep
// counting up so an old answer can never settle a new request.

import { describe, expect, it, vi } from "vitest";
import { Connection, type ConnectionDeps } from "../src/api/connection";
import { codes } from "../src/api/rpc";
import { FakeSocket, settle } from "./fakes";

const TOKEN = "cd".repeat(32);

interface Timer { fn: () => void; ms: number }

function setup(getLaunch: ConnectionDeps["getLaunch"] = () => Promise.resolve({ url: "ws://127.0.0.1:4200", token: TOKEN })) {
  const sockets: FakeSocket[] = [];
  const timers: Timer[] = [];
  const connection = new Connection({
    getLaunch,
    openSocket: (url, protocols) => {
      const s = new FakeSocket(url, protocols);
      sockets.push(s);
      return s;
    },
    setTimer: (fn, ms) => timers.push({ fn, ms }),
    clearTimer: () => undefined,
  });
  const runTimers = () => {
    for (const t of timers.splice(0)) t.fn();
  };
  const socket = (i: number): FakeSocket => {
    const s = sockets[i];
    if (!s) throw new Error(`no socket ${i}`);
    return s;
  };
  return { connection, sockets, runTimers, socket };
}

async function hello(socket: FakeSocket) {
  socket.open();
  await settle();
  socket.reply(socket.lastRequest().id, { api: 1, server: "0.1.0" });
  await settle();
}

async function ready() {
  const t = setup();
  t.connection.start();
  await settle();
  await hello(t.socket(0));
  return t;
}

function track(promise: Promise<unknown>) {
  const out: { state: "pending" | "resolved" | "rejected"; value?: unknown } = { state: "pending" };
  promise.then(
    (value) => { out.state = "resolved"; out.value = value; },
    (error: unknown) => { out.state = "rejected"; out.value = error; },
  );
  return out;
}

describe("Connection: a drop between a call and its answer", () => {
  it("never lets the old socket's answer, sent late on the new one, settle a request of the new one", async () => {
    const { connection, socket, runTimers } = await ready();
    const first = track(connection.request("workspace.list", {}));
    const oldId = socket(0).lastRequest().id;
    socket(0).drop();
    await settle();
    expect(first).toMatchObject({ state: "rejected", value: { code: codes.disconnected } });

    runTimers();
    await settle();
    await hello(socket(1));
    const second = track(connection.request("workspace.list", {}));
    const newId = socket(1).lastRequest().id;
    expect(newId).toBeGreaterThan(oldId);

    socket(1).reply(oldId, { workspaces: ["from the first call"] });
    await settle();
    expect(second.state).toBe("pending");
    socket(1).reply(newId, { workspaces: [] });
    await settle();
    expect(second).toMatchObject({ state: "resolved", value: { workspaces: [] } });
    expect(first.state).toBe("rejected");
  });

  it("settles each of many calls once, whatever order the answers come, with a reconnect in the middle", async () => {
    const { connection, socket, runTimers } = await ready();
    const before = Array.from({ length: 50 }, () => track(connection.request("workspace.list", {})));
    const ids = socket(0).sent.slice(1).map((m) => (m as { id: number }).id);
    for (const id of ids.slice(0, 25).reverse()) socket(0).reply(id, { workspaces: [] });
    socket(0).drop();
    await settle();
    expect(before.slice(0, 25).every((p) => p.state === "resolved")).toBe(true);
    expect(before.slice(25).every((p) => p.state === "rejected")).toBe(true);
    // The late answers of the dropped socket change nothing, resolved or rejected.
    for (const id of ids) socket(0).reply(id, { workspaces: ["late"] });
    await settle();
    expect(before.slice(0, 25).every((p) => p.state === "resolved" && JSON.stringify(p.value) === '{"workspaces":[]}')).toBe(true);
    expect(before.slice(25).every((p) => p.state === "rejected")).toBe(true);

    runTimers();
    await settle();
    await hello(socket(1));
    expect(connection.status().kind).toBe("ready");
  });

  it("hands on a patch of the new socket after its hello, and none of the dropped socket", async () => {
    const { connection, socket, runTimers } = await ready();
    const onPatch = vi.fn();
    connection.onPatch(onPatch);
    socket(0).drop();
    runTimers();
    await settle();
    await hello(socket(1));
    socket(0).notify({ topic: "workspace/dev", seq: 3, ops: [] });
    socket(1).notify({ topic: "workspace/dev", seq: 4, ops: [] });
    expect(onPatch).toHaveBeenCalledTimes(1);
    expect(onPatch).toHaveBeenCalledWith({ topic: "workspace/dev", seq: 4, ops: [] });
  });

  it("takes a second hello answer on the same socket as nothing", async () => {
    const { connection, socket } = await ready();
    const onReady = vi.fn();
    connection.onReady(onReady);
    const helloId = socket(0).sent[0] as { id: number };
    socket(0).reply(helloId.id, { api: 1, server: "0.1.0" });
    socket(0).reply(helloId.id, { api: 2, server: "evil" });
    await settle();
    expect(connection.status().kind).toBe("ready");
    expect(onReady).not.toHaveBeenCalled();
  });

  it("rejects a request made during a long reconnect storm at once, a thousand times, without growing", async () => {
    const { connection, socket, runTimers, sockets } = await ready();
    socket(0).drop();
    const settled = await Promise.allSettled(Array.from({ length: 1000 }, () => connection.request("workspace.list", {})));
    expect(settled.every((r) => r.status === "rejected")).toBe(true);
    for (let i = 0; i < 20; i++) {
      runTimers();
      await settle();
      sockets[sockets.length - 1]?.drop();
      await settle();
    }
    expect(sockets.length).toBeLessThan(40);
  });
});
