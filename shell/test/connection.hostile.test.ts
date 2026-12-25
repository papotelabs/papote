// The connection against a backend that misbehaves: frames that are not JSON-RPC, answers with
// unknown, repeated or missing ids, errors of the wrong shape, a socket that drops mid-request,
// reconnect storms and handshake refusals. Every request must settle; none may hang.

import { afterEach, describe, expect, it, vi } from "vitest";
import { Connection, type ConnectionDeps } from "../src/api/connection";
import { MALFORMED_HELLO_REASON } from "../src/api/helloAnswer";
import type { Launch } from "../src/api/launch";
import { MALFORMED } from "../src/api/incomingWire";
import { RpcFailure, codes } from "../src/api/rpc";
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
  const runTimers = () => {
    for (const t of timers.splice(0)) t.fn();
  };
  const socket = (i: number): FakeSocket => {
    const s = sockets[i];
    if (!s) throw new Error(`no socket ${i}`);
    return s;
  };
  return { connection, sockets, timers, runTimers, socket };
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

/** Records how a promise settled, without awaiting it. */
function track(promise: Promise<unknown>) {
  const out: { state: "pending" | "resolved" | "rejected"; value?: unknown } = { state: "pending" };
  promise.then(
    (value) => { out.state = "resolved"; out.value = value; },
    (error: unknown) => { out.state = "rejected"; out.value = error; },
  );
  return out;
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe("Connection: frames that are not JSON-RPC answers", () => {
  it("ignores non-JSON, binary, non-object and unknown frames and keeps working", async () => {
    const { connection, socket } = await ready();
    const onPatch = vi.fn();
    const onEvent = vi.fn();
    connection.onPatch(onPatch);
    connection.onPluginEvent(onEvent);
    const s = socket(0);
    for (const data of [
      "not json", "{", "", "null", "42", "\"text\"", "[1,2]", "[]", "{}",
      new ArrayBuffer(8), new Uint8Array([123, 125]), null, undefined, 12,
      JSON.stringify({ jsonrpc: "2.0", method: "evil", params: {} }),
      JSON.stringify({ jsonrpc: "2.0", method: "patch", params: { topic: "t", seq: "1", ops: [] } }),
      JSON.stringify({ jsonrpc: "2.0", method: "patch", params: { topic: 1, seq: 1, ops: [] } }),
      JSON.stringify({ jsonrpc: "2.0", method: "patch", params: { topic: "t", seq: 1, ops: "x" } }),
      JSON.stringify({ jsonrpc: "2.0", method: "plugin.event", params: { workspace: "dev", plugin: 3, name: "x" } }),
      JSON.stringify({ jsonrpc: "2.0", id: "1", result: {} }),
      JSON.stringify({ jsonrpc: "2.0", id: null, error: { code: -32700, message: "parse error" } }),
    ]) {
      expect(() => { s.frame(data); }).not.toThrow();
    }
    expect(onPatch).not.toHaveBeenCalled();
    expect(onEvent).not.toHaveBeenCalled();
    expect(connection.status().kind).toBe("ready");

    const listed = connection.request("workspace.list", {});
    s.reply(s.lastRequest().id, { workspaces: [] });
    await expect(listed).resolves.toEqual({ workspaces: [] });
  });

  it("ignores an answer to an id it never sent, and a second answer to one it did", async () => {
    const { connection, socket } = await ready();
    const s = socket(0);
    const listed = connection.request("workspace.list", {});
    const { id } = s.lastRequest();
    s.reply(id + 1000, { workspaces: ["stranger"] });
    s.reply(-1, { workspaces: ["negative"] });
    s.reply(id, { workspaces: ["first"] });
    s.reply(id, { workspaces: ["second"] });
    s.fail(id, codes.internal, "late error");
    await expect(listed).resolves.toEqual({ workspaces: ["first"] });
  });

  it("pairs answers that come in any order by their id", async () => {
    const { connection, socket } = await ready();
    const s = socket(0);
    const a = connection.request("conversation.create", { workspace: "a" });
    const idA = s.lastRequest().id;
    const b = connection.request("conversation.create", { workspace: "b" });
    const idB = s.lastRequest().id;
    expect(idB).not.toBe(idA);
    s.reply(idB, { conversation: { id: "c_B" } });
    s.reply(idA, { conversation: { id: "c_A" } });
    await expect(a).resolves.toEqual({ conversation: { id: "c_A" } });
    await expect(b).resolves.toEqual({ conversation: { id: "c_B" } });
  });

  it("settles a request whose error has the wrong shape, rather than leaving it waiting", async () => {
    const { connection, socket } = await ready();
    const s = socket(0);
    const shapes: unknown[] = ["boom", null, 7, [], { code: "x", message: "m" }, { code: 1 }, { message: "no code" }];
    for (const error of shapes) {
      const pending = track(connection.request("workspace.list", {}));
      s.frame(JSON.stringify({ jsonrpc: "2.0", id: s.lastRequest().id, error }));
      await settle();
      expect(pending.state).toBe("rejected");
      expect(pending.value).toBeInstanceOf(RpcFailure);
      expect(pending.value).toMatchObject({ code: codes.internal, message: MALFORMED });
    }
  });

  it("settles a request whose answer has neither result nor error", async () => {
    const { connection, socket } = await ready();
    const s = socket(0);
    const pending = track(connection.request("workspace.list", {}));
    s.frame(JSON.stringify({ jsonrpc: "2.0", id: s.lastRequest().id }));
    await settle();
    expect(pending).toMatchObject({ state: "rejected", value: { code: codes.internal } });
    // A null result is a result.
    const unsub = connection.request("unsub", { topic: "workspace/dev" });
    s.reply(s.lastRequest().id, null);
    await expect(unsub).resolves.toBeNull();
  });

  it("keeps an error's data, and its message only as text", async () => {
    const { connection, socket } = await ready();
    const s = socket(0);
    const call = connection.request("plugin.call", { workspace: "dev", plugin: "demo", handler: "roll", args: {} });
    s.fail(s.lastRequest().id, codes.pluginError, "<img src=x onerror=alert(1)>", { code: -32602, message: "bad" });
    await expect(call).rejects.toMatchObject({
      code: codes.pluginError,
      message: "<img src=x onerror=alert(1)>",
      data: { code: -32602, message: "bad" },
    });
  });

  it("passes a huge patch through whole", async () => {
    const { connection, socket } = await ready();
    const onPatch = vi.fn();
    connection.onPatch(onPatch);
    const text = "x".repeat(4 * 1024 * 1024);
    socket(0).notify({ topic: "conversation/c_1", seq: 2, ops: [{ op: "append", path: ["a"], text }] });
    expect(onPatch).toHaveBeenCalledTimes(1);
    const notice = onPatch.mock.calls[0]?.[0] as { ops: { text: string }[] };
    expect(notice.ops[0]?.text.length).toBe(text.length);
  });

  it("hands plugin.event data as given, null when absent, and never to a patch handler", async () => {
    const { connection, socket } = await ready();
    const onEvent = vi.fn();
    connection.onPluginEvent(onEvent);
    const data = JSON.parse('{"__proto__": {"polluted": true}, "text": "<script>x</script>"}') as unknown;
    socket(0).notify({ workspace: "dev", plugin: "demo", name: "rolled", data }, "plugin.event");
    expect(onEvent).toHaveBeenCalledWith({ workspace: "dev", plugin: "demo", name: "rolled", data });
    expect(({} as Record<string, unknown>).polluted).toBeUndefined();
  });
});

describe("Connection: a socket that goes away", () => {
  it("fails every waiting request when the socket closes mid-request", async () => {
    const { connection, socket } = await ready();
    const pending = [
      track(connection.request("workspace.list", {})),
      track(connection.request("conversation.send", { conversation: "c_1", text: "hi" })),
      track(connection.request("sub", { topic: "conversation/c_1" })),
    ];
    socket(0).drop();
    await settle();
    for (const p of pending) expect(p).toMatchObject({ state: "rejected", value: { code: codes.disconnected } });
  });

  it("fails a request at once while reconnecting, and ignores the old socket's late frames", async () => {
    const { connection, socket, runTimers } = await ready();
    const onPatch = vi.fn();
    connection.onPatch(onPatch);
    const old = socket(0);
    old.drop();
    await expect(connection.request("workspace.list", {})).rejects.toMatchObject({ code: codes.disconnected });

    runTimers();
    await settle();
    await handshake(socket(1));
    const listed = track(connection.request("workspace.list", {}));
    const { id } = socket(1).lastRequest();
    old.reply(id, { workspaces: ["from the dead socket"] });
    old.notify({ topic: "workspace/dev", seq: 9, ops: [] });
    old.drop(); // a second close of the old socket changes nothing
    await settle();
    expect(listed.state).toBe("pending");
    expect(onPatch).not.toHaveBeenCalled();
    expect(connection.status().kind).toBe("ready");
    socket(1).reply(id, { workspaces: [] });
    await settle();
    expect(listed).toMatchObject({ state: "resolved" });
  });

  it("drops a socket that closes before it opens (a refused token) and tries again", async () => {
    const { connection, socket, runTimers, sockets } = setup();
    connection.start();
    await settle();
    socket(0).drop(); // 401: the socket never opens
    expect(connection.status()).toEqual({ kind: "reconnecting", attempt: 1, reason: "The backend refused or did not answer." });
    runTimers();
    await settle();
    expect(sockets).toHaveLength(2);
  });

  it("retries a socket the browser refuses to open", async () => {
    const timers: Timer[] = [];
    const connection = new Connection({
      getLaunch: () => Promise.resolve({ url: "ws://127.0.0.1:4100", token: TOKEN }),
      openSocket: () => { throw new SyntaxError("bad url"); },
      setTimer: (fn, ms) => timers.push({ fn, ms }),
      clearTimer: () => undefined,
    });
    connection.start();
    await settle();
    expect(connection.status()).toMatchObject({ kind: "reconnecting", reason: "The socket could not be opened." });
    expect(timers).toHaveLength(1);
  });
});

describe("Connection: reconnect storms", () => {
  it("backs off 0.3, 1, 2, 4, 8 s, then every 10 s, and starts over after a hello", async () => {
    const { connection, socket, timers, runTimers } = setup();
    connection.start();
    await settle();
    const delays: number[] = [];
    for (let i = 0; i < 8; i++) {
      socket(i).drop();
      const timer = timers.at(-1);
      if (!timer) throw new Error("no timer");
      delays.push(timer.ms);
      runTimers();
      await settle();
    }
    expect(delays).toEqual([300, 1000, 2000, 4000, 8000, 10000, 10000, 10000]);
    expect(connection.status()).toMatchObject({ kind: "reconnecting", attempt: 8 });

    await handshake(socket(8));
    socket(8).drop();
    expect(timers.at(-1)?.ms).toBe(300);
    expect(connection.status()).toEqual({ kind: "reconnecting", attempt: 1, reason: "The connection was lost." });
  });

  it("asks for the port and token again on each reconnect, and uses the new ones", async () => {
    const launches: Launch[] = [
      { url: "ws://127.0.0.1:4100", token: "a1".repeat(16) },
      { url: "ws://127.0.0.1:4200", token: "b2".repeat(16) },
    ];
    let calls = 0;
    const { connection, socket, runTimers } = setup(() => Promise.resolve(launches[Math.min(calls++, 1)] as Launch));
    connection.start();
    await settle();
    await handshake(socket(0));
    socket(0).drop();
    runTimers();
    await settle();
    expect(calls).toBe(2);
    expect(socket(1).url).toBe("ws://127.0.0.1:4200");
    expect(socket(1).protocols).toEqual(["papote.v1", `token.${"b2".repeat(16)}`]);
  });

  it("calls every ready handler on each hello, and a removed one no more", async () => {
    const { connection, socket, runTimers } = setup();
    const kept = vi.fn();
    const removed = vi.fn();
    connection.onReady(kept);
    const off = connection.onReady(removed);
    connection.start();
    await settle();
    await handshake(socket(0));
    off();
    for (let i = 0; i < 5; i++) {
      socket(i).drop();
      runTimers();
      await settle();
      await handshake(socket(i + 1));
    }
    expect(kept).toHaveBeenCalledTimes(6);
    expect(removed).toHaveBeenCalledTimes(1);
  });

  it("opens one socket when stopped and started again while the launch was being read", async () => {
    let release: (launch: Launch) => void = () => undefined;
    const { connection, sockets } = setup(() => new Promise<Launch>((resolve) => { release = resolve; }));
    connection.start();
    const first = release;
    connection.stop();
    connection.start();
    const second = release;
    first({ url: "ws://127.0.0.1:4100", token: TOKEN });
    second({ url: "ws://127.0.0.1:4100", token: TOKEN });
    await settle();
    expect(sockets).toHaveLength(1);
  });

  it("opens nothing when stopped while the launch was being read", async () => {
    let release: (launch: Launch) => void = () => undefined;
    const { connection, sockets } = setup(() => new Promise<Launch>((resolve) => { release = resolve; }));
    connection.start();
    connection.stop();
    release({ url: "ws://127.0.0.1:4100", token: TOKEN });
    await settle();
    expect(sockets).toHaveLength(0);
  });

  it("starting twice opens one socket; stopping twice is harmless", async () => {
    const { connection, sockets, timers } = setup();
    connection.start();
    connection.start();
    await settle();
    expect(sockets).toHaveLength(1);
    connection.stop();
    connection.stop();
    expect(timers).toHaveLength(0);
  });

  it("fails waiting requests on stop, and a request after stop at once", async () => {
    const { connection, socket } = await ready();
    const waiting = track(connection.request("workspace.list", {}));
    connection.stop();
    await settle();
    expect(waiting).toMatchObject({ state: "rejected", value: { code: codes.disconnected } });
    expect(socket(0).closed).toBe(true);
    const after = track(connection.request("workspace.list", {}));
    await settle();
    expect(after).toMatchObject({ state: "rejected", value: { code: codes.disconnected } });
  });

  it("does not reconnect after stop when the closed socket's onclose comes late", async () => {
    const { connection, socket, timers, sockets } = await ready();
    connection.stop();
    socket(0).drop();
    expect(timers).toHaveLength(0);
    expect(sockets).toHaveLength(1);
  });
});

describe("Connection: handshake failures", () => {
  it("fails without retrying when hello answers another api, or something unreadable", async () => {
    for (const result of [{ api: 2, server: "9.0.0" }, null, "1", { server: "0.1.0" }]) {
      const { connection, socket, runTimers, sockets } = setup();
      connection.start();
      await settle();
      socket(0).open();
      await settle();
      socket(0).reply(socket(0).lastRequest().id, result);
      await settle();
      const status = connection.status();
      expect(status.kind).toBe("failed");
      // Another api says to update Papote; an unreadable answer is said to be unreadable.
      const mismatch = typeof result === "object" && result !== null && "api" in result;
      if (status.kind === "failed") expect(status.reason === MALFORMED_HELLO_REASON).toBe(!mismatch);
      expect(socket(0).closed).toBe(true);
      socket(0).drop();
      runTimers();
      await settle();
      expect(sockets).toHaveLength(1);
    }
  });

  it("closes and retries when hello fails for another reason than the api", async () => {
    const { connection, socket, runTimers, sockets } = setup();
    connection.start();
    await settle();
    socket(0).open();
    await settle();
    socket(0).fail(socket(0).lastRequest().id, codes.internal, "the store is locked");
    await settle();
    expect(socket(0).closed).toBe(true);
    expect(connection.status().kind).toBe("connecting");
    socket(0).drop(); // the close the browser reports
    expect(connection.status().kind).toBe("reconnecting");
    runTimers();
    await settle();
    expect(sockets).toHaveLength(2);
  });

  it("refuses requests before hello and while it is in flight", async () => {
    const { connection, socket } = setup();
    connection.start();
    await settle();
    socket(0).open();
    await settle();
    await expect(connection.request("workspace.list", {})).rejects.toMatchObject({ code: codes.disconnected });
    expect(socket(0).sent).toHaveLength(1); // hello only
  });

  it("never puts the token in the URL, a status, or the console", async () => {
    const logs = [
      vi.spyOn(console, "log").mockImplementation(() => undefined),
      vi.spyOn(console, "warn").mockImplementation(() => undefined),
      vi.spyOn(console, "error").mockImplementation(() => undefined),
      vi.spyOn(console, "info").mockImplementation(() => undefined),
      vi.spyOn(console, "debug").mockImplementation(() => undefined),
    ];
    const { connection, socket, runTimers } = setup();
    const statuses: string[] = [];
    connection.start();
    await settle();
    statuses.push(JSON.stringify(connection.status()));
    socket(0).drop();
    statuses.push(JSON.stringify(connection.status()));
    runTimers();
    await settle();
    await handshake(socket(1));
    statuses.push(JSON.stringify(connection.status()));
    socket(1).frame("garbage");
    socket(1).fail(999, codes.internal, "stray");
    connection.stop();
    statuses.push(JSON.stringify(connection.status()));

    expect(socket(0).url).not.toContain(TOKEN);
    for (const s of statuses) expect(s).not.toContain(TOKEN);
    for (const spy of logs) {
      for (const call of spy.mock.calls) expect(JSON.stringify(call)).not.toContain(TOKEN);
    }
  });
});
