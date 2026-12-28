// The terminal's real wire reader with no DOM (wiki: Terminal widget, "Tests (planned)": the wire
// reader, replay, `from`, ack pacing, a dropped socket; step 13): the `pty.*` parsing, the router
// over a fake connection, the write queue's offsets (a snapshot occupies none), and a session that
// resumes with `from` after a drop, follows the holder's size as a viewer and takes the hold.

import { describe, expect, it } from "vitest";
import { base64OfBytes, bytesOfBase64, ptyAttachedOf, ptyIncomingOf, type PtyNote } from "../src/api/ptyWire";
import { parseIncoming } from "../src/api/incomingWire";
import type { Methods } from "../src/api/rpc";
import { createInputSender, createPtyRouter, type PtyPort } from "../src/terminal/serverWire";
import { createTerminalSession, type TermScreen } from "../src/terminal/session";
import { createWriteQueue } from "../src/terminal/writeQueue";
import type { PtyMethod } from "../src/api/ptyWire";

const enc = new TextEncoder();
const dec = new TextDecoder();
const b64 = (text: string) => base64OfBytes(enc.encode(text));

/** A connection that answers `pty.*` requests from `answer`, records them, and pushes notes by hand. */
function fakePort(answer: (method: PtyMethod, params: unknown) => unknown) {
  const pty = new Set<(n: PtyNote) => void>();
  const ready = new Set<() => void>();
  const lost = new Set<() => void>();
  const calls: [PtyMethod, unknown][] = [];
  const state = { ready: true };
  const port: PtyPort = {
    isReady: () => state.ready,
    request<M extends PtyMethod>(method: M, params: Methods[M]["params"]): Promise<Methods[M]["result"]> {
      calls.push([method, params]);
      if (!state.ready) return Promise.reject(Object.assign(new Error("Not connected."), { code: -1 }));
      try {
        return Promise.resolve(answer(method, params) as Methods[M]["result"]);
      } catch (err) {
        return Promise.reject(err instanceof Error ? err : new Error(String(err)));
      }
    },
    onPty: (h) => { pty.add(h); return () => { pty.delete(h); }; },
    onReady: (h) => { ready.add(h); return () => { ready.delete(h); }; },
    onLost: (h) => { lost.add(h); return () => { lost.delete(h); }; },
  };
  return {
    port,
    calls,
    note(method: string, params: unknown) {
      const parsed = ptyIncomingOf(method, params);
      if (parsed) for (const h of pty) h(parsed.note);
    },
    drop() {
      state.ready = false;
      for (const h of lost) h();
    },
    back() {
      state.ready = true;
      for (const h of ready) h();
    },
  };
}

const settle = async () => { for (let i = 0; i < 10; i += 1) await Promise.resolve(); };

/** A screen that keeps what xterm was given, parsing at once. */
function screen() {
  const s = { text: "", size: { cols: 0, rows: 0 } };
  const scr: TermScreen = {
    write: (d, parsed) => { s.text += dec.decode(d); parsed(); },
    resize: (cols, rows) => { s.size = { cols, rows }; },
  };
  return { s, scr };
}

const attachResult = (over: Record<string, unknown> = {}) => ({
  stream: "pty_1", holder: true, heldElsewhere: false, seq: 10, state: "running", cols: 80, rows: 24, ...over,
});

describe("pty notifications", () => {
  it("reads the four notifications and drops what does not read", () => {
    expect(ptyIncomingOf("pty.data", { stream: "pty_1", seq: 4, data: "aGk=" })).toEqual({ kind: "pty", note: { type: "data", params: { stream: "pty_1", seq: 4, data: "aGk=" } } });
    expect(ptyIncomingOf("pty.data", { stream: "pty_1", seq: 4, data: "", snapshot: true })?.note).toMatchObject({ params: { snapshot: true } });
    expect(ptyIncomingOf("pty.replayed", { stream: "pty_1", seq: 9 })?.note.type).toBe("replayed");
    expect(ptyIncomingOf("pty.state", { stream: "pty_1", state: "running", holder: false, heldElsewhere: true, cols: 100, rows: 30 })?.note.params)
      .toEqual({ stream: "pty_1", state: "running", holder: false, heldElsewhere: true, cols: 100, rows: 30 });
    expect(ptyIncomingOf("pty.detached", { stream: "pty_1" })?.note.type).toBe("detached");
    expect(ptyIncomingOf("pty.data", { stream: "pty_1", seq: -1, data: "" })).toBeNull();
    expect(ptyIncomingOf("pty.data", { stream: "", seq: 0, data: "" })).toBeNull();
    expect(ptyIncomingOf("pty.state", { stream: "pty_1", state: "gone" })).toBeNull();
    expect(ptyIncomingOf("pty.other", {})).toBeNull();
    expect(ptyIncomingOf("screencast.frame", {})).toBeUndefined();
    expect(parseIncoming(JSON.stringify({ jsonrpc: "2.0", method: "pty.replayed", params: { stream: "pty_2", seq: 0 } })))
      .toEqual({ kind: "pty", note: { type: "replayed", params: { stream: "pty_2", seq: 0 } } });
  });

  it("reads an attach answer, with heldElsewhere and the exit code", () => {
    expect(ptyAttachedOf(attachResult({ state: "ended", exitCode: 2 }))).toMatchObject({ heldElsewhere: false, exitCode: 2 });
    expect(ptyAttachedOf({ ...attachResult(), heldElsewhere: undefined })).toBeNull();
    expect(ptyAttachedOf({ ...attachResult(), cols: 0 })).toBeNull();
  });

  it("round-trips base64, bad text read as nothing", () => {
    const bytes = new Uint8Array(70_000).map((_, i) => i % 256);
    expect(bytesOfBase64(base64OfBytes(bytes))).toEqual(bytes);
    expect(bytesOfBase64("not base64!")).toBeNull();
  });
});

describe("the write queue's offsets", () => {
  const manual = () => {
    const due: (() => void)[] = [];
    return { frame: (fn: () => void) => { due.push(fn); return () => undefined; }, run: () => { due.splice(0).forEach((f) => { f(); }); } };
  };

  it("a snapshot chunk moves the end to its seq and no further", () => {
    const f = manual();
    const acks: number[] = [];
    const queue = createWriteQueue({ write: (_d, parsed) => { parsed(); }, ack: (s) => acks.push(s), frame: f.frame });
    queue.push({ seq: 500, data: new Uint8Array(4000), snapshot: true });
    queue.push({ seq: 500, data: new Uint8Array(3000), snapshot: true });
    f.run();
    expect(acks).toEqual([500]);
    queue.push({ seq: 500, data: new Uint8Array(7) });
    f.run();
    expect(acks).toEqual([500, 507]);
    expect(queue.end()).toBe(507);
  });

  it("a restart counts from 0 and a late parse of the old output acks nothing", () => {
    const f = manual();
    const acks: number[] = [];
    let late: (() => void) | null = null;
    const queue = createWriteQueue({ write: (_d, parsed) => { late = parsed; }, ack: (s) => acks.push(s), frame: f.frame });
    queue.push({ seq: 0, data: new Uint8Array(900) });
    f.run();
    queue.restart();
    (late as (() => void) | null)?.();
    expect(acks).toEqual([]);
    expect(queue.end()).toBe(0);
  });
});

describe("the input sender", () => {
  it("sends one request at a time, in order, joining what was typed meanwhile up to the limit", async () => {
    const sent: string[] = [];
    let answer: (() => void) | null = null;
    const typed = createInputSender((d) => { sent.push(dec.decode(d)); return new Promise<void>((r) => { answer = r; }); }, 4);
    typed.push(enc.encode("a"));
    typed.push(enc.encode("b"));
    typed.push(enc.encode("cd"));
    typed.push(enc.encode("efg"));
    expect(sent).toEqual(["a"]);
    (answer as (() => void) | null)?.();
    await settle();
    expect(sent).toEqual(["a", "bcd"]);
    (answer as (() => void) | null)?.();
    await settle();
    expect(sent).toEqual(["a", "bcd", "efg"]);
    typed.stop();
    typed.push(enc.encode("h"));
    (answer as (() => void) | null)?.();
    await settle();
    expect(sent).toHaveLength(3);
  });

  it("a refused request does not stop the next", async () => {
    const sent: string[] = [];
    const typed = createInputSender((d) => { sent.push(dec.decode(d)); return Promise.reject(new Error("-32002")); });
    typed.push(enc.encode("a"));
    typed.push(enc.encode("b"));
    await settle();
    expect(sent).toEqual(["a", "b"]);
  });
});

describe("the router and a session on it", () => {
  const place = { workspace: "default", plugin: "term", view: "shell.tab:terminal" };

  async function attached(over: Record<string, unknown> = {}, readOnly = false) {
    let streams = 0;
    const fake = fakePort((method) => (method === "pty.attach" ? attachResult({ stream: `pty_${++streams}`, ...over }) : {}));
    const router = createPtyRouter(fake.port);
    const { s, scr } = screen();
    const events: [string, unknown][] = [];
    const session = createTerminalSession({
      wire: router.wire(place),
      screen: scr,
      emit: (n, p) => events.push([n, p]),
      frame: (fn) => { fn(); return () => undefined; },
      timers: { later: (fn) => { fn(); return 0; }, cancel: () => undefined },
    });
    session.fit({ cols: 80, rows: 24 });
    await session.attach("t_1", readOnly);
    return { fake, router, s, session, events };
  }

  it("attaches with the place, paints the snapshot, goes live on pty.replayed, acks only output", async () => {
    const { fake, s, session } = await attached();
    const [method, params] = fake.calls[0] ?? [];
    expect(method).toBe("pty.attach");
    expect(params).toEqual({ ...place, session: "t_1", cols: 80, rows: 24, mode: "hold", window: (params as { window: string }).window });
    expect((params as { window: string }).window).toMatch(/^[A-Za-z0-9_-]{1,64}$/);
    fake.note("pty.data", { stream: "pty_1", seq: 10, data: b64("\x1bcscreen"), snapshot: true });
    expect(session.state.phase).toBe("replaying");
    fake.note("pty.replayed", { stream: "pty_1", seq: 10 });
    expect(session.state.phase).toBe("live");
    fake.note("pty.data", { stream: "pty_1", seq: 10, data: b64("abc") });
    expect(s.text).toBe("\x1bcscreenabc");
    const acks = fake.calls.filter(([m]) => m === "pty.ack").map(([, p]) => p);
    expect(acks).toEqual([{ stream: "pty_1", seq: 10 }, { stream: "pty_1", seq: 13 }]);
    session.input(enc.encode("ls\r"));
    expect(fake.calls.at(-1)).toEqual(["pty.input", { stream: "pty_1", data: b64("ls\r") }]);
  });

  it("keeps the start that comes before the answer is read, and hands it over in order", async () => {
    const fake = fakePort((method) => (method === "pty.attach" ? attachResult() : {}));
    const router = createPtyRouter(fake.port);
    const { s, scr } = screen();
    const session = createTerminalSession({ wire: router.wire(place), screen: scr, emit: () => undefined, frame: (fn) => { fn(); return () => undefined; } });
    session.fit({ cols: 80, rows: 24 });
    const attaching = session.attach("t_1", false);
    // Several frames in one task: the snapshot and its end, before the answer's continuation runs.
    fake.note("pty.data", { stream: "pty_1", seq: 10, data: b64("\x1bcearly"), snapshot: true });
    fake.note("pty.replayed", { stream: "pty_1", seq: 10 });
    fake.note("pty.data", { stream: "pty_9", seq: 0, data: b64("not mine") });
    await attaching;
    await settle();
    expect(session.state.phase).toBe("live");
    expect(s.text).toBe("\x1bcearly");
  });

  it("lets go of a stream whose start passed the early cap, and attaches again", async () => {
    let streams = 0;
    const fake = fakePort((method) => (method === "pty.attach" ? attachResult({ stream: `pty_${++streams}` }) : {}));
    const router = createPtyRouter(fake.port);
    const { s, scr } = screen();
    const session = createTerminalSession({ wire: router.wire(place), screen: scr, emit: () => undefined, frame: (fn) => { fn(); return () => undefined; } });
    session.fit({ cols: 80, rows: 24 });
    const attaching = session.attach("t_1", false);
    // More than 16 MiB before the answer is read: the start is cut, `replayed` with it.
    fake.note("pty.data", { stream: "pty_1", seq: 10, data: "QUFB".repeat(4 * 1024 * 1024 + 1), snapshot: true });
    fake.note("pty.replayed", { stream: "pty_1", seq: 10 });
    await settle();
    const methods = fake.calls.map(([m, p]) => [m, (p as { stream?: string }).stream]);
    expect(methods).toContainEqual(["pty.detach", "pty_1"]);
    expect(fake.calls.filter(([m]) => m === "pty.attach")).toHaveLength(2);
    fake.note("pty.data", { stream: "pty_2", seq: 10, data: b64("\x1bcagain"), snapshot: true });
    fake.note("pty.replayed", { stream: "pty_2", seq: 10 });
    await attaching;
    expect(session.state.phase).toBe("live");
    expect(s.text).toBe("\x1bcagain");
  });

  it("after a dropped socket it waits, then resumes from what it received", async () => {
    const { fake, router, s, session } = await attached();
    fake.note("pty.data", { stream: "pty_1", seq: 10, data: b64("\x1bc"), snapshot: true });
    fake.note("pty.replayed", { stream: "pty_1", seq: 10 });
    fake.note("pty.data", { stream: "pty_1", seq: 10, data: b64("12345") });
    fake.drop();
    expect(session.state.phase).toBe("detached");
    expect(router.size).toBe(0);
    fake.back();
    await settle();
    const resume = fake.calls.filter(([m]) => m === "pty.attach")[1];
    expect(resume?.[1]).toMatchObject({ from: 15 });
    fake.note("pty.data", { stream: "pty_2", seq: 15, data: b64("6") });
    fake.note("pty.replayed", { stream: "pty_2", seq: 16 });
    expect(session.state.phase).toBe("live");
    expect(s.text).toBe("\x1bc123456");
  });

  it("a drop during the snapshot asks for the snapshot again", async () => {
    const { fake } = await attached();
    fake.note("pty.data", { stream: "pty_1", seq: 10, data: b64("\x1bcpart"), snapshot: true });
    fake.drop();
    fake.back();
    await settle();
    expect(fake.calls.filter(([m]) => m === "pty.attach")[1]?.[1]).not.toHaveProperty("from");
  });

  it("an attach waits until the view's open is answered", async () => {
    const fake = fakePort((method) => (method === "pty.attach" ? attachResult() : {}));
    let told: (() => void) | null = null;
    const router = createPtyRouter({ ...fake.port, viewTold: () => new Promise<void>((r) => { told = r; }) });
    const { scr } = screen();
    const session = createTerminalSession({ wire: router.wire(place), screen: scr, emit: () => undefined, frame: (fn) => { fn(); return () => undefined; } });
    session.fit({ cols: 80, rows: 24 });
    const attaching = session.attach("t_1", false);
    await settle();
    expect(fake.calls).toEqual([]);
    (told as (() => void) | null)?.();
    await attaching;
    expect(fake.calls[0]?.[0]).toBe("pty.attach");
  });

  it("pty.detached ends the stream for good: no resume", async () => {
    const { fake, session } = await attached();
    fake.note("pty.detached", { stream: "pty_1" });
    expect(session.state.phase).toBe("detached");
    fake.back();
    await settle();
    expect(fake.calls.filter(([m]) => m === "pty.attach")).toHaveLength(1);
  });

  it("a viewer follows the holder's size, shows held elsewhere, and takes the hold", async () => {
    const { fake, s, session, events } = await attached({ holder: false, heldElsewhere: true, cols: 120, rows: 40 });
    fake.note("pty.replayed", { stream: "pty_1", seq: 10 });
    expect(session.state).toMatchObject({ holder: false, heldElsewhere: true, cols: 120, rows: 40 });
    expect(s.size).toEqual({ cols: 120, rows: 40 });
    fake.note("pty.state", { stream: "pty_1", state: "running", cols: 100, rows: 30 });
    expect(s.size).toEqual({ cols: 100, rows: 30 });
    session.input(enc.encode("x"));
    expect(fake.calls.some(([m]) => m === "pty.input")).toBe(false);
    session.hold();
    expect(fake.calls.at(-1)).toEqual(["pty.hold", { stream: "pty_1" }]);
    fake.note("pty.state", { stream: "pty_1", state: "running", holder: true, heldElsewhere: false });
    expect(session.state).toMatchObject({ holder: true, heldElsewhere: false });
    expect(events).toContainEqual(["holder", { holding: true }]);
    // Holding, its own box sets the size.
    expect(s.size).toEqual({ cols: 80, rows: 24 });
    expect(fake.calls.at(-1)).toEqual(["pty.resize", { stream: "pty_1", cols: 80, rows: 24 }]);
  });

  it("a holder told it lost the hold becomes a viewer and sends nothing", async () => {
    const { fake, session } = await attached();
    fake.note("pty.replayed", { stream: "pty_1", seq: 10 });
    fake.note("pty.state", { stream: "pty_1", state: "running", holder: false, heldElsewhere: true });
    session.input(enc.encode("x"));
    expect(fake.calls.some(([m]) => m === "pty.input")).toBe(false);
    expect(session.state.heldElsewhere).toBe(true);
  });

  it("an attach refused by the core shows its words; one with no socket waits", async () => {
    const fake = fakePort(() => { throw Object.assign(new Error("not this plugin's session"), { code: -32001 }); });
    const router = createPtyRouter(fake.port);
    const { scr } = screen();
    const session = createTerminalSession({ wire: router.wire(place), screen: scr, emit: () => undefined, frame: (fn) => { fn(); return () => undefined; } });
    session.fit({ cols: 80, rows: 24 });
    await session.attach("t_9", false);
    expect(session.state).toMatchObject({ phase: "refused", message: "not this plugin's session" });
    fake.drop();
    await session.attach("t_9", false);
    expect(session.state.phase).toBe("detached");
  });

  it("detaching sends pty.detach once and ignores later notes", async () => {
    const { fake, s, session } = await attached();
    session.detach();
    expect(fake.calls.filter(([m]) => m === "pty.detach")).toEqual([["pty.detach", { stream: "pty_1" }]]);
    fake.note("pty.data", { stream: "pty_1", seq: 10, data: b64("late") });
    expect(s.text).toBe("");
  });
});
