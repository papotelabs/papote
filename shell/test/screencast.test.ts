// The screencast reader (state/screencast.ts) over the real Connection and a fake socket: start,
// draw then acknowledge, stop on hide and dispose, restart on reconnect and resize, `live`.

import type { ScreencastFrameParams } from "@bindings/ScreencastFrameParams";
import { describe, expect, it } from "vitest";
import { Connection } from "../src/api/connection";
import { codes } from "../src/api/rpc";
import { parseIncoming } from "../src/api/incomingWire";
import { RESIZE_SETTLE_MS, ScreencastReader, streamSizeOf, type ReaderTimers } from "../src/state/screencast";
import { placeFrame } from "../src/ui/lib/screencastDraw";
import { FakeSocket, settle } from "./fakes";

const TARGET = { workspace: "dev", plugin: "browser", view: "shell.tab:browser", page: "person" as const };
const META = { offsetTop: 0, pageScaleFactor: 1, deviceWidth: 1280, deviceHeight: 800, scrollOffsetX: 0, scrollOffsetY: 0, timestamp: 1.5 };

type Sent = { id?: number; method: string; params: Record<string, unknown> };

async function setup() {
  const sockets: FakeSocket[] = [];
  const retries: (() => void)[] = [];
  const connection = new Connection({
    getLaunch: () => Promise.resolve({ url: "ws://127.0.0.1:4100", token: "t" }),
    openSocket: (url, protocols) => {
      const s = new FakeSocket(url, protocols);
      sockets.push(s);
      return s;
    },
    setTimer: (fn) => retries.push(fn),
    clearTimer: () => undefined,
  });
  const handshake = async () => {
    const socket = sockets.at(-1);
    if (!socket) throw new Error("no socket");
    socket.open();
    await settle();
    socket.reply(socket.lastRequest().id, { api: 1, server: "0.1.0" });
    await settle();
    return socket;
  };
  connection.start();
  await settle();
  await handshake();

  // Each draw waits until the test lets it finish, so the order of draw and ack shows.
  const drawn: { frame: number; finish: () => void }[] = [];
  const log: string[] = [];
  const draw = (frame: ScreencastFrameParams) =>
    new Promise<void>((resolve) => {
      drawn.push({ frame: frame.frame, finish: () => { log.push(`drawn ${frame.frame}`); resolve(); } });
    });
  const later: { fn: () => void; ms: number; cancelled: boolean }[] = [];
  const timers: ReaderTimers = {
    later: (fn, ms) => { const t = { fn, ms, cancelled: false }; later.push(t); return t; },
    cancel: (handle) => { (handle as { cancelled: boolean }).cancelled = true; },
  };
  const reader = new ScreencastReader(connection, draw, timers);
  const socket = () => {
    const s = sockets.at(-1);
    if (!s) throw new Error("no socket");
    return s;
  };
  const sent = (): Sent[] => socket().sent as Sent[];
  const calls = (method: string) => sent().filter((m) => m.method === method);
  const lastCall = (method: string) => {
    const c = calls(method).at(-1);
    if (!c?.id) throw new Error(`no ${method}`);
    return c as Sent & { id: number };
  };
  const frame = (stream: number, n: number) => {
    socket().notify({ stream, frame: n, mime: "image/jpeg", data: "AAAA", meta: META }, "screencast.frame");
  };
  const fireTimers = () => {
    for (const t of later.splice(0)) if (!t.cancelled) t.fn();
  };
  /** Starts the reader on the target at 800×600 and answers its start with `stream`. */
  const startStreaming = async (stream = 7, live = true) => {
    reader.setTarget(TARGET);
    reader.setSize({ width: 800, height: 600 });
    const start = lastCall("screencast.start");
    socket().reply(start.id, { stream, live });
    await settle();
    return start;
  };
  return { connection, reader, socket, sent, calls, lastCall, frame, drawn, log, handshake, retries, fireTimers, later, startStreaming };
}

describe("screencast wire", () => {
  it("reads a frame and a live notice, and drops a frame without its meta", () => {
    const frame = { stream: 3, frame: 9, mime: "image/jpeg", data: "QQ==", meta: META };
    expect(parseIncoming(JSON.stringify({ jsonrpc: "2.0", method: "screencast.frame", params: frame }))).toEqual({ kind: "screencast-frame", frame });
    expect(parseIncoming(JSON.stringify({ jsonrpc: "2.0", method: "screencast.live", params: { stream: 3, live: false } }))).toEqual({
      kind: "screencast-live",
      live: { stream: 3, live: false },
    });
    expect(parseIncoming(JSON.stringify({ jsonrpc: "2.0", method: "screencast.frame", params: { ...frame, meta: {} } }))).toBeNull();
    expect(parseIncoming(JSON.stringify({ jsonrpc: "2.0", method: "screencast.frame", params: { ...frame, mime: "text/html" } }))).toBeNull();
  });
});

describe("ScreencastReader", () => {
  it("starts once it has a target, a size and a ready connection, in device pixels", async () => {
    const { reader, calls, lastCall, socket } = await setup();
    reader.setTarget({ ...TARGET, page: { conversation: "c_1" }, quality: 60 });
    expect(calls("screencast.start")).toHaveLength(0);
    expect(reader.state.phase).toBe("paused");
    reader.setSize(streamSizeOf(400, 300, 2));
    expect(lastCall("screencast.start").params).toEqual({
      workspace: "dev",
      plugin: "browser",
      view: "shell.tab:browser",
      page: { conversation: "c_1" },
      maxWidth: 800,
      maxHeight: 600,
      devicePixelRatio: 2,
      quality: 60,
      colorScheme: "light",
    });
    expect(reader.state.phase).toBe("starting");
    socket().reply(lastCall("screencast.start").id, { stream: 4, live: true });
    await settle();
    expect(reader.state.phase).toBe("streaming");
    expect(reader.state.live).toBe(true);
  });

  it("acknowledges a frame only after drawing it, and ignores other streams and old frames", async () => {
    const { reader, frame, drawn, calls, startStreaming, log } = await setup();
    await startStreaming(7);
    frame(8, 1); // another reader's stream
    frame(7, 1);
    expect(drawn.map((d) => d.frame)).toEqual([1]);
    await settle();
    expect(calls("screencast.ack")).toHaveLength(0);
    drawn[0]?.finish();
    await settle();
    expect(log).toEqual(["drawn 1"]);
    expect(calls("screencast.ack").map((c) => c.params)).toEqual([{ stream: 7, frame: 1 }]);
    expect(reader.state.hasPicture).toBe(true);
    expect(reader.state.meta).toEqual(META);
    frame(7, 1); // repeated
    expect(drawn).toHaveLength(1);
    frame(7, 2);
    drawn[1]?.finish();
    await settle();
    expect(calls("screencast.ack").map((c) => c.params.frame)).toEqual([1, 2]);
  });

  it("acknowledges a frame that would not draw, so the stream goes on", async () => {
    const { connection, socket, calls } = await setup();
    const reader = new ScreencastReader(connection, () => Promise.reject(new Error("not a JPEG")));
    reader.setTarget(TARGET);
    reader.setSize({ width: 100, height: 100 });
    socket().reply((calls("screencast.start")[0] as { id: number }).id, { stream: 2, live: true });
    await settle();
    socket().notify({ stream: 2, frame: 5, mime: "image/jpeg", data: "AAAA", meta: META }, "screencast.frame");
    await settle();
    expect(calls("screencast.ack").map((c) => c.params)).toEqual([{ stream: 2, frame: 5 }]);
  });

  it("draws a frame that came before its start's answer", async () => {
    const { reader, frame, drawn, lastCall, socket } = await setup();
    reader.setTarget(TARGET);
    reader.setSize({ width: 800, height: 600 });
    frame(7, 1);
    expect(drawn).toHaveLength(0);
    socket().reply(lastCall("screencast.start").id, { stream: 7, live: true });
    await settle();
    expect(drawn.map((d) => d.frame)).toEqual([1]);
  });

  it("stops when hidden, without acknowledging a frame drawn meanwhile, and starts again when shown", async () => {
    const { reader, frame, drawn, calls, startStreaming } = await setup();
    await startStreaming(7);
    frame(7, 1);
    reader.setVisible(false);
    expect(calls("screencast.stop").map((c) => c.params)).toEqual([{ stream: 7 }]);
    expect(reader.state.phase).toBe("paused");
    drawn[0]?.finish();
    await settle();
    expect(calls("screencast.ack")).toHaveLength(0);
    frame(7, 2);
    expect(drawn).toHaveLength(1);
    reader.setVisible(true);
    expect(calls("screencast.start")).toHaveLength(2);
  });

  it("stops a stream whose start answered after the view was hidden", async () => {
    const { reader, lastCall, socket, calls } = await setup();
    reader.setTarget(TARGET);
    reader.setSize({ width: 800, height: 600 });
    const start = lastCall("screencast.start");
    reader.setVisible(false);
    expect(calls("screencast.stop")).toHaveLength(0);
    socket().reply(start.id, { stream: 9, live: true });
    await settle();
    expect(calls("screencast.stop").map((c) => c.params)).toEqual([{ stream: 9 }]);
    expect(reader.state.phase).toBe("paused");
  });

  it("stops on dispose and listens no more", async () => {
    const { reader, frame, drawn, calls, startStreaming } = await setup();
    await startStreaming(7);
    reader.dispose();
    expect(calls("screencast.stop").map((c) => c.params)).toEqual([{ stream: 7 }]);
    frame(7, 1);
    expect(drawn).toHaveLength(0);
  });

  it("forgets its stream when the socket drops and starts again after the reconnection", async () => {
    const { reader, socket, calls, handshake, retries, startStreaming, frame, drawn } = await setup();
    await startStreaming(7);
    const first = socket();
    first.drop();
    reader.setReady(false); // the component's effect on `isReady()`
    expect(reader.state.phase).toBe("disconnected");
    expect(first.sent.filter((m) => (m as Sent).method === "screencast.stop")).toHaveLength(0);
    for (const retry of retries.splice(0)) retry();
    await settle();
    await handshake();
    reader.setReady(true);
    const starts = calls("screencast.start");
    expect(starts).toHaveLength(1); // on the new socket
    expect(starts[0]?.params).toMatchObject({ maxWidth: 800, maxHeight: 600 });
    socket().reply((starts[0] as { id: number }).id, { stream: 12, live: true });
    await settle();
    frame(12, 1);
    expect(drawn.map((d) => d.frame)).toEqual([1]);
  });

  it("keeps a live notice that came before its start's answer, newer than the answer's", async () => {
    const { reader, frame, lastCall, socket } = await setup();
    reader.setTarget(TARGET);
    reader.setSize({ width: 800, height: 600 });
    frame(7, 1);
    socket().notify({ stream: 7, live: false }, "screencast.live");
    socket().notify({ stream: 3, live: true }, "screencast.live");
    socket().reply(lastCall("screencast.start").id, { stream: 7, live: true });
    await settle();
    expect(reader.state.live).toBe(false);
    expect(reader.send("screencast.text", { text: "hi" })).toBe(false);
  });

  it("shows `live: false` from the start's answer and from screencast.live", async () => {
    const { reader, socket, startStreaming } = await setup();
    await startStreaming(7, false);
    expect(reader.state.live).toBe(false);
    socket().notify({ stream: 7, live: true }, "screencast.live");
    expect(reader.state.live).toBe(true);
    socket().notify({ stream: 3, live: false }, "screencast.live");
    expect(reader.state.live).toBe(true);
    socket().notify({ stream: 7, live: false }, "screencast.live");
    expect(reader.state.live).toBe(false);
  });

  it("restarts at a new size once the box holds still", async () => {
    const { reader, calls, startStreaming, fireTimers, later } = await setup();
    await startStreaming(7);
    reader.setSize({ width: 900, height: 600 });
    reader.setSize({ width: 1000, height: 640 });
    expect(later.at(-1)?.ms).toBe(RESIZE_SETTLE_MS);
    expect(calls("screencast.stop")).toHaveLength(0);
    fireTimers();
    expect(calls("screencast.stop").map((c) => c.params)).toEqual([{ stream: 7 }]);
    expect(calls("screencast.start").at(-1)?.params).toMatchObject({ maxWidth: 1000, maxHeight: 640 });
    expect(calls("screencast.start")).toHaveLength(2);
  });

  it("sends the theme as colorScheme, and restarts when it changes", async () => {
    const { reader, calls, startStreaming } = await setup();
    reader.setColorScheme("dark");
    expect(calls("screencast.start")).toHaveLength(0);
    await startStreaming(7);
    expect(calls("screencast.start")[0]?.params.colorScheme).toBe("dark");
    reader.setColorScheme("dark");
    expect(calls("screencast.start")).toHaveLength(1);
    expect(calls("screencast.stop")).toHaveLength(0);
    reader.setColorScheme("light");
    expect(calls("screencast.stop").map((c) => c.params)).toEqual([{ stream: 7 }]);
    expect(calls("screencast.start")).toHaveLength(2);
    expect(calls("screencast.start").at(-1)?.params).toMatchObject({ colorScheme: "light", maxWidth: 800, maxHeight: 600 });
  });

  it("does not start a stream for a theme change while paused", async () => {
    const { reader, calls } = await setup();
    reader.setTarget(TARGET);
    reader.setColorScheme("dark");
    expect(calls("screencast.start")).toHaveLength(0);
    expect(reader.state.phase).toBe("paused");
  });

  it("shows a refusal and asks again only on retry", async () => {
    const { reader, socket, lastCall, calls } = await setup();
    reader.setTarget(TARGET);
    reader.setSize({ width: 800, height: 600 });
    socket().fail(lastCall("screencast.start").id, codes.conflict, "The plugin is not granted browser here.");
    await settle();
    expect(reader.state.phase).toBe("refused");
    expect(reader.state.error).toBe("The plugin is not granted browser here.");
    reader.setSize({ width: 800, height: 600 });
    expect(calls("screencast.start")).toHaveLength(1);
    reader.retry();
    expect(calls("screencast.start")).toHaveLength(2);
    expect(reader.state.phase).toBe("starting");
  });

  it("a new target stops the old stream and forgets its picture", async () => {
    const { reader, calls, startStreaming, frame, drawn } = await setup();
    await startStreaming(7);
    frame(7, 1);
    drawn[0]?.finish();
    await settle();
    expect(reader.state.hasPicture).toBe(true);
    reader.setTarget({ ...TARGET, page: { conversation: "c_2" } });
    expect(reader.state.hasPicture).toBe(false);
    expect(calls("screencast.stop").map((c) => c.params)).toEqual([{ stream: 7 }]);
    expect(calls("screencast.start").at(-1)?.params.page).toEqual({ conversation: "c_2" });
    reader.setTarget({ ...TARGET, page: { conversation: "c_2" } });
    expect(calls("screencast.start")).toHaveLength(2);
  });
});

describe("input relay (piece 10)", () => {
  it("sends nothing before the stream runs, then sends with the stream's id", async () => {
    const t = await setup();
    expect(t.reader.send("screencast.key", { kind: "down", key: "a", text: "a" })).toBe(false);
    await t.startStreaming(7, true);
    expect(t.reader.send("screencast.mouse", { kind: "down", x: 10, y: 20, button: "left", clickCount: 1 })).toBe(true);
    expect(t.lastCall("screencast.mouse").params).toEqual({ stream: 7, kind: "down", x: 10, y: 20, button: "left", clickCount: 1 });
  });

  it("sends nothing while the page is closed", async () => {
    const t = await setup();
    await t.startStreaming(7, false);
    expect(t.reader.send("screencast.text", { text: "hi" })).toBe(false);
    expect(t.calls("screencast.text")).toHaveLength(0);
  });

  it("keeps a refusal as inputError and clears it on the next success", async () => {
    const t = await setup();
    await t.startStreaming(7, true);
    t.reader.send("screencast.key", { kind: "down", key: "F5" });
    t.socket().fail(t.lastCall("screencast.key").id, -32602, "F5 is a browser shortcut");
    await settle();
    expect(t.reader.state.inputError).toBe("F5 is a browser shortcut");
    t.reader.send("screencast.key", { kind: "down", key: "a", text: "a" });
    t.socket().reply(t.lastCall("screencast.key").id, {});
    await settle();
    expect(t.reader.state.inputError).toBeNull();
  });
});

describe("input relay after a restart", () => {
  it("an older stream's input success leaves the current stream's error", async () => {
    const t = await setup();
    await t.startStreaming(7, true);
    t.reader.send("screencast.key", { kind: "down", key: "a", text: "a" });
    const old = t.lastCall("screencast.key");
    t.reader.setTarget({ ...TARGET, page: { conversation: "c_2" } });
    t.socket().reply(t.lastCall("screencast.start").id, { stream: 8, live: true });
    await settle();
    t.reader.send("screencast.key", { kind: "down", key: "F5" });
    t.socket().fail(t.lastCall("screencast.key").id, -32602, "F5 is a browser shortcut");
    await settle();
    t.socket().reply(old.id, {});
    await settle();
    expect(t.reader.state.inputError).toBe("F5 is a browser shortcut");
  });
});

describe("take over (piece 13)", () => {
  it("asks nothing before the stream runs, then holds and releases the page", async () => {
    const t = await setup();
    t.reader.takeOver(true);
    expect(t.calls("screencast.takeOver")).toHaveLength(0);
    await t.startStreaming(7, true);
    t.reader.takeOver(true);
    expect(t.lastCall("screencast.takeOver").params).toEqual({ stream: 7, on: true });
    t.socket().reply(t.lastCall("screencast.takeOver").id, { held: true });
    await settle();
    expect(t.reader.state.held).toBe(true);
    t.reader.takeOver(false);
    t.socket().reply(t.lastCall("screencast.takeOver").id, { held: false });
    await settle();
    expect(t.reader.state.held).toBe(false);
  });

  it("keeps a refusal, and forgets the hold when the stream ends (the server released it)", async () => {
    const t = await setup();
    await t.startStreaming(7, true);
    t.reader.takeOver(true);
    t.socket().fail(t.lastCall("screencast.takeOver").id, -32002, "this page is already taken over in another window");
    await settle();
    expect(t.reader.state.held).toBe(false);
    expect(t.reader.state.inputError).toBe("this page is already taken over in another window");
    t.reader.takeOver(true);
    t.socket().reply(t.lastCall("screencast.takeOver").id, { held: true });
    await settle();
    expect(t.reader.state.held).toBe(true);
    t.reader.setVisible(false);
    expect(t.reader.state.held).toBe(false);
    expect(t.calls("screencast.stop")).toHaveLength(1);
  });
});

describe("a resize undone", () => {
  it("keeps the stream when the size comes back before it settles", async () => {
    const t = await setup();
    await t.startStreaming(7);
    t.reader.setSize({ width: 900, height: 600 });
    t.reader.setSize({ width: 800, height: 600 });
    t.fireTimers();
    await settle();
    expect(t.calls("screencast.start")).toHaveLength(1);
    expect(t.calls("screencast.stop")).toHaveLength(0);
  });
});

describe("sizes", () => {
  it("turns a CSS box into device pixels within the server's bounds", () => {
    expect(streamSizeOf(640, 400, 1.5)).toEqual({ width: 960, height: 600, dpr: 1.5 });
    expect(streamSizeOf(5000, 3000, 1)).toEqual({ width: 3840, height: 2160, dpr: 1 });
    expect(streamSizeOf(4, 4, 1)).toEqual({ width: 16, height: 16, dpr: 1 });
    expect(streamSizeOf(4, 4, Number.NaN)?.dpr).toBe(1);
    expect(streamSizeOf(0, 300, 1)).toBeNull();
  });

  it("fits a frame from the top-left corner, keeping its shape", () => {
    expect(placeFrame(640, 400, 800, 800)).toEqual({ x: 0, y: 0, width: 800, height: 500 });
    expect(placeFrame(1280, 800, 640, 800)).toEqual({ x: 0, y: 0, width: 640, height: 400 });
    expect(placeFrame(0, 0, 10, 10)).toEqual({ x: 0, y: 0, width: 0, height: 0 });
  });
});
