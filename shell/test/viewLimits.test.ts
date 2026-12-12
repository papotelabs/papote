// Row 115: the limits a view's worker must keep, each just under, at and just over its value,
// through the runtime with fake timers (Date.now and the watchdog's interval are faked).

import { afterEach, beforeEach, describe, expect, it, vi, type MockInstance } from "vitest";
import {
  MAX_MESSAGE_BYTES,
  MAX_MESSAGES_PER_SECOND,
  MAX_RECORDS_PER_BATCH,
  SUSTAINED_MS,
  jsonByteLength,
} from "../src/plugins/limits";
import { ViewRuntime } from "../src/plugins/runtime";
import { FakeWorker } from "./fakes";

async function running() {
  const worker = new FakeWorker();
  const calls: string[] = [];
  const rt = new ViewRuntime(
    {
      load: () => Promise.resolve("// view"),
      spawn: () => worker,
      call: (handler) => { calls.push(handler); return new Promise(() => undefined); },
      later: () => undefined,
    },
    { slot: "shell.tab", context: { tab: "dice" } },
  );
  await rt.start();
  expect(rt.state().kind).toBe("running");
  return { rt, worker, calls };
}

/** A `call` whose JSON text is exactly `bytes` long. */
function callOfSize(bytes: number) {
  const base = JSON.stringify({ t: "call", id: 1, handler: "h", args: { s: "" } }).length;
  return { t: "call", id: 1, handler: "h", args: { s: "x".repeat(bytes - base) } };
}

const batch = (records: number) => ({
  t: "mutations",
  records: Array.from({ length: records }, () => ({ op: "text", id: "nowhere", data: "" })),
});

let warn: MockInstance<typeof console.warn>;
beforeEach(() => {
  vi.useFakeTimers();
  warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
});
afterEach(() => {
  vi.useRealTimers();
  warn.mockRestore();
});

describe("jsonByteLength", () => {
  it("counts what JSON.stringify writes, in UTF-8 bytes", () => {
    const values: unknown[] = [
      null, true, false, 0, -1.5e-7, Number.NaN, "", "plain", "é", "日本", "😀", "\ud800", "\udc00x",
      "\"\\\n\r\t\b\f\u0001", [], [1, "a", null, undefined, () => 1], {}, { a: 1, b: undefined, c: [{ d: "e" }] },
      { t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node: { id: "n1", kind: "text", data: "hi" } }] },
    ];
    for (const v of values) {
      expect(jsonByteLength(v, 1e9), JSON.stringify(v)).toBe(new TextEncoder().encode(JSON.stringify(v)).length);
    }
  });

  it("gives up past the limit, and counts a cycle and binary data as large", () => {
    expect(jsonByteLength("x".repeat(10_000_000), 100)).toBeGreaterThan(100);
    const cyclic: Record<string, unknown> = { t: "call" };
    cyclic.self = cyclic;
    expect(jsonByteLength(cyclic, MAX_MESSAGE_BYTES)).toBeGreaterThan(MAX_MESSAGE_BYTES);
    expect(jsonByteLength({ t: "pong", b: new ArrayBuffer(2_000_000) }, MAX_MESSAGE_BYTES)).toBeGreaterThan(MAX_MESSAGE_BYTES);
    expect(jsonByteLength(new Map([["k", "x".repeat(2_000_000)]]), MAX_MESSAGE_BYTES)).toBeGreaterThan(MAX_MESSAGE_BYTES);
    // Shared, not cyclic: the JSON text repeats it, so it is counted each time.
    const shared = { s: "x".repeat(600_000) };
    expect(jsonByteLength({ a: shared, b: shared }, MAX_MESSAGE_BYTES)).toBeGreaterThan(MAX_MESSAGE_BYTES);
  });
});

describe("ViewRuntime: one message over 1 MB", () => {
  it("lets through a message just under and at 1 MB", async () => {
    const { rt, calls, worker } = await running();
    worker.emit(callOfSize(MAX_MESSAGE_BYTES - 1));
    worker.emit(callOfSize(MAX_MESSAGE_BYTES));
    expect(rt.state().kind).toBe("running");
    expect(calls).toEqual(["h", "h"]);
  });

  it("stops the view at once, without applying it, for a message 1 byte over", async () => {
    const { rt, calls, worker } = await running();
    worker.emit(callOfSize(MAX_MESSAGE_BYTES + 1));
    expect(rt.state()).toMatchObject({ kind: "failed", reason: expect.stringContaining("batch-too-large") as unknown });
    expect(worker.terminated).toBe(true);
    expect(calls).toEqual([]);
    expect(warn).toHaveBeenCalledOnce();
  });

  it("stops the view for a mutations batch over 1 MB and draws none of it", async () => {
    const { rt, worker } = await running();
    const big = "x".repeat(MAX_MESSAGE_BYTES);
    worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node: { id: "n1", kind: "text", data: big } }] });
    expect(rt.state()).toMatchObject({ kind: "failed" });
    expect(rt.tree.rootChildren).toEqual([]);
  });
});

/** `perSecond` pongs at the start of each of `seconds` seconds. */
function pongs(worker: FakeWorker, perSecond: number, seconds: number) {
  for (let s = 0; s < seconds; s++) {
    for (let i = 0; i < perSecond; i++) worker.emit({ t: "pong" });
    vi.advanceTimersByTime(1_000);
  }
}

describe("ViewRuntime: over 120 messages a second for 5 s", () => {
  it("keeps a view at 119 and at 120 messages a second, for long", async () => {
    for (const rate of [MAX_MESSAGES_PER_SECOND - 1, MAX_MESSAGES_PER_SECOND]) {
      const { rt, worker } = await running();
      pongs(worker, rate, 12);
      expect(rt.state().kind, `${rate}/s`).toBe("running");
    }
  });

  it("stops a view at 121 messages a second once it has lasted 5 s, not before", async () => {
    const { rt, worker } = await running();
    pongs(worker, MAX_MESSAGES_PER_SECOND + 1, 5); // seconds 0 to 4: 4 s of it
    expect(rt.state().kind).toBe("running");
    for (let i = 0; i <= MAX_MESSAGES_PER_SECOND; i++) worker.emit({ t: "pong" }); // second 5
    expect(rt.state()).toMatchObject({ kind: "failed", reason: expect.stringContaining("rate-limited") as unknown });
    expect(worker.terminated).toBe(true);
  });

  it("counts every kind of message, calls and errors with pongs", async () => {
    const { rt, worker } = await running();
    for (let s = 0; s <= SUSTAINED_MS / 1000; s++) {
      for (let i = 0; i < 60; i++) worker.emit({ t: "pong" });
      for (let i = 0; i < 60; i++) worker.emit({ t: "call", id: i, handler: "h", args: {} });
      worker.emit({ t: "nonsense" });
      vi.advanceTimersByTime(1_000);
    }
    expect(rt.state()).toMatchObject({ kind: "failed", reason: expect.stringContaining("rate-limited") as unknown });
  });

  it("keeps a view through bursts of thousands that never last 5 s", async () => {
    const { rt, worker } = await running();
    for (let round = 0; round < 3; round++) {
      pongs(worker, 2_000, 5); // 4 s of flood…
      vi.advanceTimersByTime(1_500); // …then a pause longer than a second
    }
    expect(rt.state().kind).toBe("running");
  });
});

/** One batch of `records` every 100 ms for `ms`. */
function batches(worker: FakeWorker, records: number, ms: number) {
  for (let t = 0; t < ms; t += 100) {
    worker.emit(batch(records));
    vi.advanceTimersByTime(100);
  }
}

describe("ViewRuntime: over 1,000 records a frame for 5 s", () => {
  it("keeps a view sending 999 and 1,000 records a batch, for long", async () => {
    for (const records of [MAX_RECORDS_PER_BATCH - 1, MAX_RECORDS_PER_BATCH]) {
      const { rt, worker } = await running();
      batches(worker, records, 7_000);
      expect(rt.state().kind, `${records} records`).toBe("running");
    }
  });

  it("stops a view sending 1,001 records a batch once it has lasted 5 s, not before", async () => {
    const { rt, worker } = await running();
    batches(worker, MAX_RECORDS_PER_BATCH + 1, SUSTAINED_MS); // t = 0 … 4,900
    expect(rt.state().kind).toBe("running");
    worker.emit(batch(MAX_RECORDS_PER_BATCH + 1)); // t = 5,000
    expect(rt.state()).toMatchObject({ kind: "failed", reason: expect.stringContaining("rate-limited") as unknown });
  });

  it("keeps a view whose large batches come in bursts under 5 s", async () => {
    const { rt, worker } = await running();
    for (let round = 0; round < 3; round++) {
      batches(worker, 1_500, 4_000);
      vi.advanceTimersByTime(1_500);
      worker.emit({ t: "pong" });
    }
    expect(rt.state().kind).toBe("running");
  });
});
