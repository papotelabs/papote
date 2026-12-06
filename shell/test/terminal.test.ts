// The terminal widget's logic without a DOM (wiki: Terminal widget, "Tests (planned)", step 12):
// the fit to cells and the settled resize, input as bytes in 64 KiB pieces, the zoom keys and
// props in range, the per-frame write queue and its acks, and a session over the fake wire.

import { TERMINAL_INPUT_MAX_BYTES } from "@papote/plugin";
import { describe, expect, it } from "vitest";
import { createFakeWire } from "../src/terminal/fakeWire";
import { RESIZE_SETTLE_MS, createResizeSettler, fitCells, type SettleTimers } from "../src/terminal/fit";
import { binaryBytes, fontSizeOf, inputPieces, isLeaveKey, scrollbackOf, textBytes, zoomArgsOf, zoomKeyOf, zoomed } from "../src/terminal/input";
import { runCommand } from "../src/terminal/commands";
import { createTerminalSession, type TermScreen } from "../src/terminal/session";
import { createWriteQueue } from "../src/terminal/writeQueue";
import { NO_WIRE, unavailableWire, refusalOf } from "../src/terminal/wire";
import type { TerminalApi } from "../src/terminal/TerminalWidget";

/** Timers a test runs by hand. */
function manualTimers() {
  let now = 0;
  const due: { at: number; fn: () => void; id: number }[] = [];
  let ids = 0;
  const timers: SettleTimers = {
    later: (fn, ms) => { ids += 1; due.push({ at: now + ms, fn, id: ids }); return ids; },
    cancel: (handle) => { const i = due.findIndex((d) => d.id === handle); if (i >= 0) due.splice(i, 1); },
  };
  const advance = (ms: number) => {
    now += ms;
    for (const d of due.filter((x) => x.at <= now)) {
      due.splice(due.indexOf(d), 1);
      d.fn();
    }
  };
  return { timers, advance };
}

/** A queue of callbacks run by `drain`: the fake wire's `later` and the frames. */
function manualQueue() {
  const q: (() => void)[] = [];
  return {
    later: (fn: () => void) => { q.push(fn); },
    frame: (fn: () => void) => { q.push(fn); return () => { const i = q.indexOf(fn); if (i >= 0) q.splice(i, 1); }; },
    async drain() {
      for (let n = 0; n < 1000 && q.length > 0; n += 1) {
        q.shift()?.();
        await Promise.resolve();
      }
    },
  };
}

/** A screen that keeps what xterm would have been asked. */
function fakeScreen() {
  const decoder = new TextDecoder();
  const s = { text: "", size: { cols: 0, rows: 0 }, writes: 0 };
  const screen: TermScreen = {
    write: (data, parsed) => { s.writes += 1; s.text += decoder.decode(data); parsed(); },
    resize: (cols, rows) => { s.size = { cols, rows }; },
  };
  return { s, screen };
}

describe("the fit to cells", () => {
  it("fits whole cells in the box less the scroll bar, at least 20 × 5", () => {
    expect(fitCells({ width: 814, height: 400 }, { width: 8, height: 16 })).toEqual({ cols: 100, rows: 25 });
    expect(fitCells({ width: 100, height: 40 }, { width: 8, height: 16 })).toEqual({ cols: 20, rows: 5 });
  });

  it("gives no size for a hidden box or an unmeasured cell", () => {
    expect(fitCells({ width: 0, height: 400 }, { width: 8, height: 16 })).toBeNull();
    expect(fitCells({ width: 800, height: 400 }, { width: 0, height: 0 })).toBeNull();
  });

  it("sends a size once it has held still, and only when it changed", () => {
    const { timers, advance } = manualTimers();
    const sent: { cols: number; rows: number }[] = [];
    const settler = createResizeSettler((c) => sent.push(c), timers);
    settler.known({ cols: 80, rows: 24 });
    settler.update({ cols: 90, rows: 24 });
    advance(RESIZE_SETTLE_MS - 1);
    settler.update({ cols: 100, rows: 30 });
    advance(RESIZE_SETTLE_MS - 1);
    expect(sent).toEqual([]);
    advance(1);
    expect(sent).toEqual([{ cols: 100, rows: 30 }]);
    settler.update({ cols: 100, rows: 30 });
    advance(RESIZE_SETTLE_MS);
    expect(sent).toHaveLength(1);
  });
});

describe("input", () => {
  it("is UTF-8 for text and one byte a character for binary", () => {
    expect([...textBytes("é\r")]).toEqual([0xc3, 0xa9, 0x0d]);
    expect([...binaryBytes("\x1b[M\xff")]).toEqual([0x1b, 0x5b, 0x4d, 0xff]);
  });

  it("is cut into pieces of at most 64 KiB, never inside a character", () => {
    const big = textBytes("é".repeat(TERMINAL_INPUT_MAX_BYTES));
    const pieces = inputPieces(big);
    expect(pieces.every((p) => p.length <= TERMINAL_INPUT_MAX_BYTES)).toBe(true);
    expect(pieces.reduce((n, p) => n + p.length, 0)).toBe(big.length);
    const decoder = new TextDecoder("utf-8", { fatal: true });
    for (const p of pieces) expect(() => decoder.decode(p)).not.toThrow();
    expect(inputPieces(textBytes("ls\r"))).toHaveLength(1);
  });

  it("keeps the zoom keys and F6; plain Ctrl C goes to the program", () => {
    const key = (k: string, mods: Partial<KeyboardEvent> = {}) => ({ type: "keydown", key: k, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...mods });
    expect(zoomKeyOf(key("+", { ctrlKey: true }))).toEqual({ delta: 1 });
    expect(zoomKeyOf(key("=", { ctrlKey: true }))).toEqual({ delta: 1 });
    expect(zoomKeyOf(key("-", { metaKey: true }))).toEqual({ delta: -1 });
    expect(zoomKeyOf(key("0", { ctrlKey: true }))).toEqual({ reset: true });
    expect(zoomKeyOf(key("c", { ctrlKey: true }))).toBeNull();
    expect(zoomKeyOf({ ...key("+", { ctrlKey: true }), type: "keyup" })).toBeNull();
    expect(isLeaveKey(key("F6"))).toBe(true);
    expect(isLeaveKey(key("F6", { shiftKey: true }))).toBe(true);
    expect(isLeaveKey(key("F6", { ctrlKey: true }))).toBe(false);
  });

  it("reads font size, scrollback and zoom in their ranges", () => {
    expect(fontSizeOf(undefined)).toBe(13);
    expect(fontSizeOf(4)).toBe(8);
    expect(fontSizeOf(99)).toBe(32);
    expect(scrollbackOf(5)).toBe(100);
    expect(scrollbackOf(1e9)).toBe(100_000);
    expect(scrollbackOf("x")).toBe(10_000);
    expect(zoomed(32, { delta: 1 }, 13)).toBe(32);
    expect(zoomed(20, { reset: true }, 13)).toBe(13);
    expect(zoomArgsOf({ delta: 2 })).toEqual({ delta: 2 });
    expect(zoomArgsOf({ reset: true })).toEqual({ reset: true });
    expect(zoomArgsOf({ delta: 0 })).toBeNull();
    expect(zoomArgsOf({})).toBeNull();
  });
});

describe("the write queue", () => {
  it("writes once a frame and acks the offset reached once parsed", () => {
    const q = manualQueue();
    const writes: number[] = [];
    const acks: number[] = [];
    let parse: (() => void) | null = null;
    const queue = createWriteQueue({ write: (d, parsed) => { writes.push(d.length); parse = parsed; }, ack: (s) => acks.push(s), frame: q.frame });
    queue.push({ seq: 0, data: new Uint8Array(3) });
    queue.push({ seq: 3, data: new Uint8Array(4) });
    expect(writes).toEqual([]);
    q.later(() => undefined);
    void q.drain();
    expect(writes).toEqual([7]);
    expect(acks).toEqual([]);
    (parse as (() => void) | null)?.();
    expect(acks).toEqual([7]);
  });
});

describe("a session over the fake wire", () => {
  async function started(readOnly = false) {
    const q = manualQueue();
    const { timers, advance } = manualTimers();
    const wire = createFakeWire({ later: q.later, banner: "hello\r\n" });
    const { s, screen } = fakeScreen();
    const events: [string, unknown][] = [];
    const session = createTerminalSession({ wire, screen, emit: (n, p) => events.push([n, p]), frame: q.frame, timers });
    session.fit({ cols: 100, rows: 30 });
    const attaching = session.attach("t_1", readOnly);
    await q.drain();
    await attaching;
    await q.drain();
    return { q, wire, s, session, events, advance };
  }

  it("attaches at the box's size, paints the snapshot, then goes live and says ready", async () => {
    const { wire, s, session, events } = await started();
    expect(wire.session.attaches).toEqual([{ session: "t_1", cols: 100, rows: 30, mode: "hold" }]);
    // No reset of the widget's own: the snapshot begins with `ESC c`.
    expect(s.text.startsWith("c")).toBe(true);
    expect(s.text).toContain("hello");
    expect(session.state.phase).toBe("live");
    expect(events.filter(([n]) => n === "state").map(([, p]) => p)).toEqual([{ phase: "attaching" }, { phase: "replaying" }, { phase: "live" }]);
    expect(events.find(([n]) => n === "ready")?.[1]).toEqual({ stream: "fake-1", holder: true, cols: 100, rows: 30, seq: 0 });
    expect(wire.session.acked).toBe(wire.session.sent);
  });

  it("sends what is typed as bytes and draws the echo", async () => {
    const { q, wire, s, session } = await started();
    session.input(textBytes("echo hi\r"));
    await q.drain();
    expect(wire.session.inputs.map((b) => new TextDecoder().decode(b))).toEqual(["echo hi\r"]);
    expect(s.text).toContain("echo hi\r\nhi\r\n");
    expect(wire.session.acked).toBe(wire.session.sent);
  });

  it("sends the holder's resize once settled, and tells the view", async () => {
    const { wire, session, events, advance } = await started();
    session.fit({ cols: 120, rows: 40 });
    session.fit({ cols: 121, rows: 40 });
    advance(RESIZE_SETTLE_MS);
    expect(wire.session.sizes).toEqual([{ cols: 121, rows: 40 }]);
    expect(events.filter(([n]) => n === "resize").map(([, p]) => p)).toEqual([{ cols: 121, rows: 40 }]);
  });

  it("a viewer sends no input and no size, and draws the holder's size", async () => {
    const { q, wire, s, session, advance } = await started(true);
    expect(wire.session.attaches[0]?.mode).toBe("view");
    session.input(textBytes("ls\r"));
    session.fit({ cols: 60, rows: 20 });
    advance(RESIZE_SETTLE_MS);
    await q.drain();
    expect(wire.session.inputs).toEqual([]);
    expect(wire.session.sizes).toEqual([]);
    expect(s.size).toEqual({ cols: 100, rows: 30 });
    expect(session.state.holder).toBe(false);
  });

  it("ends with the exit code", async () => {
    const { q, session, events } = await started();
    session.input(textBytes("exit 3\r"));
    await q.drain();
    expect(session.state.phase).toBe("ended");
    expect(events.find(([n]) => n === "exit")?.[1]).toEqual({ code: 3 });
    session.input(textBytes("ls\r"));
  });

  it("is refused with the wire's words", async () => {
    const { screen } = fakeScreen();
    const events: [string, unknown][] = [];
    const session = createTerminalSession({ wire: unavailableWire("No wire yet."), screen, emit: (n, p) => events.push([n, p]), frame: (fn) => { fn(); return () => undefined; } });
    session.fit({ cols: 80, rows: 24 });
    await session.attach("t_1", false);
    expect(session.state).toMatchObject({ phase: "refused", message: "No wire yet." });
    expect(events).toContainEqual(["error", { code: "refused", message: "No wire yet." }]);
    expect(refusalOf(new Error("boom"))).toEqual({ code: -32000, message: "boom" });
    expect(NO_WIRE).toBeLessThan(-32000);
  });

  it("shows the placeholder without a session or a size", async () => {
    const { screen } = fakeScreen();
    const session = createTerminalSession({ wire: createFakeWire(), screen, emit: () => undefined, frame: () => () => undefined });
    await session.attach("t_1", false);
    expect(session.state.phase).toBe("idle");
  });

  it("attaches once the size arrives when the attach came first", async () => {
    const q = manualQueue();
    const wire = createFakeWire({ later: q.later, banner: "hello\r\n" });
    const { screen } = fakeScreen();
    const session = createTerminalSession({ wire, screen, emit: () => undefined, frame: q.frame });
    await session.attach("t_1", false);
    expect(session.state.phase).toBe("idle");
    expect(wire.session.attaches).toEqual([]);
    session.fit({ cols: 80, rows: 24 });
    session.fit({ cols: 81, rows: 24 });
    await q.drain();
    expect(wire.session.attaches).toEqual([{ session: "t_1", cols: 80, rows: 24, mode: "hold" }]);
  });
});

describe("a view's commands", () => {
  it("runs the built ones, find among them, and refuses unknown names", () => {
    const called: string[] = [];
    const api: TerminalApi = {
      focus: () => called.push("focus"),
      clear: () => called.push("clear"),
      scroll: (to) => called.push(`scroll:${to}`),
      selectAll: () => called.push("selectAll"),
      clearSelection: () => called.push("clearSelection"),
      zoom: (z) => called.push(`zoom:${JSON.stringify(z)}`),
      refit: () => called.push("refit"),
      openFind: (q, o) => called.push(`find.open:${q ?? ""}:${JSON.stringify(o)}`),
      closeFind: () => called.push("find.close"),
      findGo: (forward) => called.push(`find.go:${forward}`),
    };
    const errors: unknown[] = [];
    const emit = (_n: string, p: unknown) => errors.push(p);
    expect(runCommand(api, "scroll", { to: "top" }, emit)).toBe(true);
    expect(runCommand(api, "zoom", { delta: -1 }, emit)).toBe(true);
    expect(runCommand(api, "zoom", {}, emit)).toBe(true);
    expect(runCommand(api, "find.open", { query: "x", options: { regexp: true, wholeWord: "yes" } }, emit)).toBe(true);
    expect(runCommand(api, "find.open", { query: 3 }, emit)).toBe(true);
    expect(runCommand(api, "find.next", {}, emit)).toBe(true);
    expect(runCommand(api, "find.prev", {}, emit)).toBe(true);
    expect(runCommand(api, "find.close", {}, emit)).toBe(true);
    expect(runCommand(api, "find.all", {}, emit)).toBe(false);
    expect(runCommand(api, "write", { data: "x" }, emit)).toBe(false);
    expect(called).toEqual(["scroll:top", "zoom:{\"delta\":-1}", "find.open:x:{\"regexp\":false}", "find.go:true", "find.go:false", "find.close"]);
    expect(errors).toEqual([{ code: "bad-args", message: "zoom: give delta or reset." }, { code: "bad-args", message: "find.open: query is a string." }]);
  });
});
