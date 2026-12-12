// The log store and its ways in (wiki: Log widget): `append` arguments checked and refused when too
// large, the view's `maxLines` clamped to the person's setting, a settings change applied at
// once, the 64 MiB ceiling over every log, `feed` notices routed past the views (and waiting for a
// log no node has drawn), the Settings parsing, and `ui-log`'s commands and props in a running view.

import { describe, expect, it } from "vitest";
import { LOG_APPEND_MAX_BYTES } from "@papote/plugin";
import { appendOpOf, dividerOf } from "../src/log/args";
import { FEED_WAITING_PER_LOG, linesCap, logKey, LOGS_KEPT, LogStore, TOTAL_MAX_BYTES } from "../src/log/store";
import { ViewEvents } from "../src/plugins/viewEvents";
import { ViewRuntime } from "../src/plugins/runtime";
import { ViewTree } from "../src/plugins/tree";
import { DEFAULT_LOG_PREFS, linesOf, parseLogPrefs, type LogPrefs } from "../src/state/logPrefs";
import { FakeWorker } from "./fakes";

const prefs = (p: Partial<LogPrefs> = {}) => {
  let value: LogPrefs = { ...DEFAULT_LOG_PREFS, ...p };
  return { get: () => value, set: (next: LogPrefs) => { value = next; } };
};

describe("the logs kept", () => {
  it("forgets the logs of a removed workspace or plugin, but one a node shows", () => {
    const store = new LogStore(prefs().get);
    const gone = store.open(logKey("old", "p", "run"));
    const shown = store.open(logKey("old", "q", "run"));
    shown.emit = () => undefined;
    const kept = store.open(logKey("dev", "p", "run"));
    store.feed("old", "p", { log: "later", text: "x\n" });
    store.forget((workspace) => workspace === "old");
    expect(store.get(gone.key)).toBeUndefined();
    expect(store.get(shown.key)).toBe(shown);
    expect(store.get(kept.key)).toBe(kept);
    expect(store.open(logKey("old", "p", "later")).buffer.held).toBe(0); // its waiting notice went too
    store.forget((_, plugin) => plugin === "p");
    expect(store.get(kept.key)).toBeUndefined();
  });

  it("forgets the empty logs no node shows past the count, the longest idle first", () => {
    let now = 0;
    const store = new LogStore(prefs().get, () => now);
    const full = store.open(logKey("w", "p", "full"));
    store.append(full, { text: "kept\n" });
    for (let i = 0; i < LOGS_KEPT + 10; i += 1) {
      now += 1;
      store.open(logKey("w", "p", `run-${i}`));
    }
    expect(store.get(full.key)).toBe(full);
    expect(store.get(logKey("w", "p", "run-0"))).toBeUndefined();
    expect(store.get(logKey("w", "p", `run-${LOGS_KEPT + 9}`))).toBeDefined();
  });
});

describe("append's arguments", () => {
  it("reads a chunk, lines or close, keeping only known values", () => {
    expect(appendOpOf({ text: "a\n", stream: "stderr", level: "warn", ts: 3 })).toEqual({ kind: "chunk", text: "a\n", stream: "stderr", level: "warn", ts: 3 });
    expect(appendOpOf({ text: "a", stream: "pipe", level: "fatal", ts: "now" })).toEqual({ kind: "chunk", text: "a" });
    expect(appendOpOf({ lines: [{ text: "x", level: "error" }, { text: 3 }, "y"] })).toEqual({ kind: "lines", lines: [{ text: "x", level: "error" }] });
    expect(appendOpOf({ close: true, stream: "stdout" })).toEqual({ kind: "close", stream: "stdout" });
    expect(appendOpOf({})).toMatchObject({ code: "bad-args" });
    expect(appendOpOf("text")).toMatchObject({ code: "bad-args" });
  });

  it("refuses one over 256 KiB of JSON, adding nothing", () => {
    const store = new LogStore(prefs().get);
    const entry = store.open("w\np\nrun");
    expect(store.append(entry, { text: "x".repeat(LOG_APPEND_MAX_BYTES) })).toMatchObject({ code: "too-large" });
    expect(entry.buffer.held).toBe(0);
  });

  it("reads a divider's label and tone", () => {
    expect(dividerOf({ label: "Exited\n101", tone: "danger" })).toEqual({ label: "Exited 101", tone: "danger" });
    expect(dividerOf({ label: "x", tone: "loud" })).toEqual({ label: "x", tone: "neutral" });
    expect(dividerOf({})).toBeNull();
  });
});

describe("the caps", () => {
  it("clamps the view's maxLines to the setting, never under 100", () => {
    expect(linesCap(null, 10_000)).toBe(10_000);
    expect(linesCap(500, 10_000)).toBe(500);
    expect(linesCap(50_000, 10_000)).toBe(10_000);
    expect(linesCap(5, 10_000)).toBe(100);
  });

  it("applies a view's ask and a settings change to the logs held, at once", () => {
    const p = prefs();
    const store = new LogStore(p.get);
    const entry = store.open("w\np\nrun");
    store.append(entry, { text: Array.from({ length: 1000 }, (_, i) => `${i}\n`).join("") });
    store.setViewMax(entry, 300);
    expect(entry.buffer.held).toBe(300);
    p.set({ maxLines: 100, maxMib: 8 });
    store.prefsChanged();
    expect(entry.buffer.held).toBe(100);
    expect(entry.buffer.dropped).toBe(900);
  });

  it("keeps every log together under 64 MiB, emptying the longest idle first", () => {
    let now = 0;
    const store = new LogStore(prefs({ maxLines: 100_000, maxMib: 64 }).get, () => now);
    const line = `${"q".repeat(1000)}\n`.repeat(100);
    const old = store.open("w\np\nold");
    while (old.buffer.bytes < 40 * 1024 * 1024) store.append(old, { text: line });
    now = 10;
    const fresh = store.open("w\np\nfresh");
    while (fresh.buffer.bytes < 30 * 1024 * 1024) store.append(fresh, { text: line });
    expect(store.totalBytes()).toBeLessThanOrEqual(TOTAL_MAX_BYTES);
    expect(old.buffer.dropped).toBeGreaterThan(0);
    expect(fresh.buffer.dropped).toBe(0);
  });
});

describe("feed", () => {
  it("routes a named notice to the store instead of the views", () => {
    const notices = new ViewEvents();
    const heard: string[] = [];
    notices.add("w", "runner", { viewEvent: (name) => { heard.push(name); } });
    const store = new LogStore(prefs().get);
    const entry = store.open(logKey("w", "runner", "run-1"));
    notices.setFeed("w", "runner", "log.chunk", (data) => { store.feed("w", "runner", data); });
    notices.deliver({ workspace: "w", plugin: "runner", name: "log.chunk", data: { log: "run-1", text: "hello\n" } });
    notices.deliver({ workspace: "w", plugin: "runner", name: "other", data: {} });
    notices.deliver({ workspace: "w", plugin: "git", name: "log.chunk", data: { log: "run-1", text: "not mine\n" } });
    expect(entry.buffer.line(1)?.text).toBe("hello");
    expect(entry.buffer.held).toBe(1);
    expect(heard).toEqual(["other"]);
  });

  it("keeps notices for a log no node has opened, a few, and applies them when one does", () => {
    const store = new LogStore(prefs().get);
    for (let i = 0; i < FEED_WAITING_PER_LOG + 5; i += 1) store.feed("w", "runner", { log: "later", text: `${i}\n` });
    store.feed("w", "runner", { text: "no log id\n" });
    const entry = store.open(logKey("w", "runner", "later"));
    expect(entry.buffer.held).toBe(FEED_WAITING_PER_LOG);
  });

  it("tells the node of a refused notice", () => {
    const store = new LogStore(prefs().get);
    const entry = store.open(logKey("w", "runner", "r"));
    const events: [string, unknown][] = [];
    entry.emit = (name, payload) => { events.push([name, payload]); };
    store.feed("w", "runner", { log: "r", nothing: true });
    expect(events[0]?.[0]).toBe("error");
  });
});

describe("Settings › General › Logs", () => {
  it("reads typed line counts with group separators, in range only", () => {
    expect([linesOf("10,000"), linesOf("2 000"), linesOf("2 000"), linesOf(500)]).toEqual([10_000, 2000, 2000, 500]);
    expect([linesOf("99"), linesOf("500,000"), linesOf("1e3x"), linesOf(""), linesOf(150.5)]).toEqual([null, null, null, null, null]);
  });

  it("keeps a default for a stored value that does not read", () => {
    expect(parseLogPrefs({ maxLines: 2000, maxMib: 16 })).toEqual({ maxLines: 2000, maxMib: 16 });
    expect(parseLogPrefs({ maxLines: 5, maxMib: 3 })).toEqual(DEFAULT_LOG_PREFS);
    expect(parseLogPrefs("x")).toEqual(DEFAULT_LOG_PREFS);
  });
});

describe("ui-log in a view", () => {
  const el = (id: string, tag: string, props: Record<string, unknown> = {}) => ({ id, kind: "element", tag, props, events: [], children: [] });
  const insert = (node: unknown) => ({ op: "insert", parent: "~", index: 0, node });

  it("takes its props, and refuses one it does not know with bad-prop", () => {
    const tree = new ViewTree();
    expect(tree.apply([insert(el("l", "ui-log", { log: "run", label: "Log of dev", feed: "log.chunk", maxLines: 500, toolbar: ["follow"] }))])).toEqual([]);
    expect(tree.apply([insert(el("l2", "ui-log", { log: "run", label: "x", wrapLines: true }))])[0]).toMatchObject({ code: "bad-prop" });
  });

  it("waits for the widget, then takes its commands; refuses an unknown one with bad-command", async () => {
    const worker = new FakeWorker();
    const rt = new ViewRuntime(
      { load: () => Promise.resolve(""), spawn: () => worker, call: () => Promise.resolve(null), setTimer: () => 1, clearTimer: () => undefined, later: () => undefined },
      { slot: "shell.tab", context: {} },
    );
    await rt.start();
    worker.emit({ t: "mutations", records: [insert(el("l", "ui-log", { log: "run", label: "Log" }))] });
    worker.emit({ t: "command", node: "l", name: "append", args: { text: "a\n" } });
    const got: string[] = [];
    const off = rt.registerTarget("l", (name) => { got.push(name); return name !== "find.open"; });
    expect(got).toEqual(["append"]);
    worker.emit({ t: "command", node: "l", name: "find.open", args: {} });
    expect(worker.posted.at(-1)).toMatchObject({ t: "error", code: "bad-command", node: "l" });
    off();
  });
});
