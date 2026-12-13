import { describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { ViewEvents } from "../src/plugins/viewEvents";
import type { ShellMessage } from "../src/plugins/protocol";
import { PING_MS, ViewRuntime } from "../src/plugins/runtime";
import { FakeWorker } from "./fakes";

interface Call { handler: string; args: Record<string, unknown>; resolve: (v: unknown) => void; reject: (e: unknown) => void }

function setup(opts: { load?: () => Promise<string> } = {}) {
  const worker = new FakeWorker();
  const calls: Call[] = [];
  let now = 0;
  let tick: (() => void) | null = null;
  const later: (() => void)[] = [];
  const sources: string[] = [];
  const rt = new ViewRuntime(
    {
      load: opts.load ?? (() => Promise.resolve("// view")),
      spawn: (source) => { sources.push(source); return worker; },
      call: (handler, args) => new Promise((resolve, reject) => { calls.push({ handler, args, resolve, reject }); }),
      setTimer: (fn) => { tick = fn; return 1; },
      clearTimer: () => { tick = null; },
      later: (fn) => { later.push(fn); },
      now: () => now,
    },
    { slot: "conversation.card", context: { data: { total: 8 } } },
  );
  return {
    rt, worker, calls, sources, later,
    /** Moves the clock and fires the watchdog once. */
    advance(ms: number) { now += ms; tick?.(); },
    hasTimer: () => tick !== null,
  };
}

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("ViewRuntime", () => {
  it("loads the source, starts the worker and sends init with the context", async () => {
    const t = setup();
    expect(t.rt.state()).toEqual({ kind: "loading" });
    await t.rt.start();
    expect(t.sources).toEqual(["// view"]);
    expect(t.worker.posted[0]).toMatchObject({ t: "init", api: 1, slot: "conversation.card", context: { data: { total: 8 } } });
    expect(t.rt.state()).toEqual({ kind: "running", drawn: false });
  });

  it("shows a load failure in place", async () => {
    const t = setup({ load: () => Promise.reject(new RpcFailure({ code: codes.notFound, message: "no such view" })) });
    await t.rt.start();
    expect(t.rt.state()).toEqual({ kind: "failed", reason: "The view could not be loaded: no such view" });
  });

  it("applies mutations, marks the view drawn, and answers refusals with error", async () => {
    const t = setup();
    await t.rt.start();
    t.worker.emit({ t: "mutations", records: [
      { op: "insert", parent: "~", index: 0, node: { id: "a", kind: "element", tag: "ui-text", props: {}, events: [], children: [] } },
      { op: "insert", parent: "~", index: 1, node: { id: "b", kind: "element", tag: "ui-blink", props: {}, events: [], children: [] } },
    ] });
    expect(t.rt.tree.rootChildren).toEqual(["a"]);
    expect(t.rt.state()).toEqual({ kind: "running", drawn: true });
    expect(t.worker.posted.at(-1)).toMatchObject({ t: "error", code: "bad-tag", node: "b" });
  });

  it("sends events only for what the view listens to; input carries a rising seq", async () => {
    const t = setup();
    await t.rt.start();
    t.worker.emit({ t: "mutations", records: [
      { op: "insert", parent: "~", index: 0, node: { id: "b", kind: "element", tag: "ui-button", props: {}, events: ["press"], children: [] } },
      { op: "insert", parent: "~", index: 1, node: { id: "f", kind: "element", tag: "ui-text-field", props: {}, events: ["input"], children: [] } },
    ] });
    t.worker.posted = [];
    t.rt.event("b", "press");
    t.rt.event("b", "focus");
    t.rt.event("gone", "press");
    t.rt.input("f", "a");
    t.rt.input("f", "ab");
    expect(t.worker.posted).toEqual([
      { t: "event", node: "b", name: "press", payload: null },
      { t: "event", node: "f", name: "input", payload: { value: "a" }, seq: 1 },
      { t: "event", node: "f", name: "input", payload: { value: "ab" }, seq: 2 },
    ]);
  });

  it("shows a selection the view sets on its own after the person's click, and drops one that raced it", async () => {
    const t = setup();
    await t.rt.start();
    t.worker.emit({ t: "mutations", records: [
      { op: "insert", parent: "~", index: 0, node: { id: "l", kind: "element", tag: "ui-tree", props: { count: 3, label: "Files" }, events: ["select"], children: [] } },
      { op: "insert", parent: "~", index: 1, node: { id: "m", kind: "element", tag: "ui-list", props: { count: 3, label: "Quiet" }, events: [], children: [] } },
    ] });
    t.worker.posted = [];
    const selected = (id: string) => { const n = t.rt.tree.nodes[id]; return n?.kind === "element" ? n.props.selected : undefined; };
    // The person clicks a.txt: shown at once, sent with seq 1 and how it was made.
    t.rt.select("l", ["a.txt"], { key: "a.txt", index: 0, via: "click", mods: { ctrl: false, shift: false, alt: false } });
    expect(t.worker.posted).toEqual([{ t: "event", node: "l", name: "select", payload: { key: "a.txt", index: 0, via: "click", mods: { ctrl: false, shift: false, alt: false }, selected: ["a.txt"] }, seq: 1 }]);
    // Then opens c.txt with Ctrl P: the view, having had select 1, selects it on its own.
    t.worker.emit({ t: "mutations", records: [{ op: "prop", id: "l", name: "selected", value: ["sub/c.txt"], seq: 1 }] });
    expect(selected("l")).toEqual(["sub/c.txt"]);
    // A selection the view sent before hearing of a newer click is dropped.
    t.rt.select("l", ["b.txt"], { key: "b.txt", index: 1, via: "key", mods: { ctrl: false, shift: false, alt: false } });
    t.worker.emit({ t: "mutations", records: [{ op: "prop", id: "l", name: "selected", value: ["sub/c.txt"], seq: 1 }] });
    expect(selected("l")).toEqual(["b.txt"]);
    // A list that does not listen to select gets no seq: whatever the view sets is shown.
    t.rt.select("m", ["x"], { key: "x", index: 0, via: "click", mods: { ctrl: false, shift: false, alt: false } });
    t.worker.emit({ t: "mutations", records: [{ op: "prop", id: "m", name: "selected", value: ["y"] }] });
    expect(selected("m")).toEqual(["y"]);
    expect(t.worker.posted).toHaveLength(2);
  });

  it("relays a call to the core and answers the worker", async () => {
    const t = setup();
    await t.rt.start();
    t.worker.emit({ t: "call", id: 7, handler: "roll", args: { count: 2 } });
    expect(t.calls.map((c) => [c.handler, c.args])).toEqual([["roll", { count: 2 }]]);
    t.calls[0]?.resolve({ total: 9 });
    await flush();
    expect(t.worker.posted.at(-1)).toEqual({ t: "result", id: 7, ok: true, value: { total: 9 } });
  });

  it("answers a failed call with the handler's own error, or the core's", async () => {
    const t = setup();
    await t.rt.start();
    t.worker.emit({ t: "call", id: 1, handler: "roll", args: {} });
    t.worker.emit({ t: "call", id: 2, handler: "roll", args: {} });
    t.calls[0]?.reject(new RpcFailure({ code: codes.pluginError, message: "handler failed", data: { code: -32602, message: "count must be 1 to 10" } }));
    t.calls[1]?.reject(new RpcFailure({ code: codes.pluginUnavailable, message: "demo is not running", data: { reason: "timeout" } }));
    await flush();
    expect(t.worker.posted.slice(-2)).toEqual([
      { t: "result", id: 1, ok: false, error: { code: -32602, message: "count must be 1 to 10" } },
      { t: "result", id: 2, ok: false, error: { code: codes.pluginUnavailable, message: "demo is not running" } },
    ]);
  });

  it("pings every interval and stops a worker that stops answering", async () => {
    const t = setup();
    await t.rt.start();
    t.advance(PING_MS);
    expect(t.worker.kinds().filter((k) => k === "ping")).toHaveLength(1);
    t.worker.emit({ t: "pong" });
    t.advance(PING_MS);
    t.advance(PING_MS);
    expect(t.rt.state().kind).toBe("running");
    // No pong for more than 10 s.
    t.advance(PING_MS);
    expect(t.rt.state()).toEqual({ kind: "failed", reason: "The view stopped answering for 10 s." });
    expect(t.worker.terminated).toBe(true);
    expect(t.hasTimer()).toBe(false);
  });

  it("stops at once on an uncaught error or an error message", async () => {
    const a = setup();
    await a.rt.start();
    a.worker.onerror?.({ message: "x is not defined" });
    expect(a.rt.state()).toEqual({ kind: "failed", reason: "The view stopped on an error: x is not defined" });
    expect(a.worker.terminated).toBe(true);

    const b = setup();
    await b.rt.start();
    b.worker.emit({ t: "error", code: "exception", message: "boom" });
    expect(b.rt.state().kind).toBe("failed");
    // Nothing more reaches a stopped worker.
    const before = b.worker.posted.length;
    b.rt.event("any", "press");
    expect(b.worker.posted).toHaveLength(before);
  });

  it("disposes: sends dispose, stops the watchdog, terminates after the grace", async () => {
    const t = setup();
    await t.rt.start();
    t.rt.dispose();
    expect(t.worker.posted.at(-1)).toEqual({ t: "dispose" });
    expect(t.hasTimer()).toBe(false);
    expect(t.worker.terminated).toBe(false);
    expect(t.later).toHaveLength(1); // run after DISPOSE_GRACE_MS
    t.later[0]?.();
    expect(t.worker.terminated).toBe(true);
  });

  it("never starts a worker for a view disposed while it loaded", async () => {
    let release: (s: string) => void = () => undefined;
    const t = setup({ load: () => new Promise((resolve) => { release = resolve; }) });
    const started = t.rt.start();
    t.rt.dispose();
    release("// view");
    await started;
    expect(t.sources).toEqual([]);
  });
});

describe("plugin events to views", () => {
  const event = (workspace: string, plugin: string, name = "rolled", data: unknown = { count: 3 }) =>
    ({ workspace, plugin, name, data });
  const notices = (w: FakeWorker) => w.posted.filter((m) => (m as { t: string }).t === "view-event");

  it("posts notice only while running: not before the worker starts, not after dispose", async () => {
    const t = setup();
    t.rt.viewEvent("rolled", { count: 1 });
    await t.rt.start();
    t.rt.viewEvent("rolled", { count: 2 });
    t.rt.dispose();
    t.rt.viewEvent("rolled", { count: 3 });
    expect(notices(t.worker)).toEqual([{ t: "view-event", name: "rolled", data: { count: 2 } }]);

    const failed = setup();
    await failed.rt.start();
    failed.worker.emit({ t: "error", code: "exception", message: "boom" });
    failed.rt.viewEvent("rolled", null);
    expect(notices(failed.worker)).toEqual([]);
  });

  it("reaches every view of the plugin in the workspace, whatever its slot, and no other", async () => {
    const registry = new ViewEvents();
    const [tab, card, otherPlugin, otherWorkspace] = [setup(), setup(), setup(), setup()];
    for (const v of [tab, card, otherPlugin, otherWorkspace]) await v.rt.start();
    registry.add("dev", "demo", tab.rt);
    registry.add("dev", "demo", card.rt);
    registry.add("dev", "wiki", otherPlugin.rt);
    registry.add("ops", "demo", otherWorkspace.rt);

    registry.deliver(event("dev", "demo"));
    const expected = [{ t: "view-event", name: "rolled", data: { count: 3 } }];
    expect(notices(tab.worker)).toEqual(expected);
    expect(notices(card.worker)).toEqual(expected);
    expect(notices(otherPlugin.worker)).toEqual([]);
    expect(notices(otherWorkspace.worker)).toEqual([]);
  });

  it("gives a disposed view nothing once it has left the registry", async () => {
    const registry = new ViewEvents();
    const kept = setup();
    const gone = setup();
    await kept.rt.start();
    await gone.rt.start();
    registry.add("dev", "demo", kept.rt);
    const leave = registry.add("dev", "demo", gone.rt);
    leave();
    gone.rt.dispose();
    registry.deliver(event("dev", "demo"));
    expect(notices(kept.worker)).toHaveLength(1);
    expect(notices(gone.worker)).toEqual([]);
    expect(registry.count("dev", "demo")).toBe(1);
    leave(); // twice is harmless
    expect(registry.count("dev", "demo")).toBe(1);
  });

  it("delivers nothing when no view of the plugin runs", () => {
    const registry = new ViewEvents();
    const leave = registry.add("dev", "demo", setup().rt);
    leave();
    expect(registry.count("dev", "demo")).toBe(0);
    expect(() => { registry.deliver(event("dev", "demo")); }).not.toThrow();
  });
});

describe("ViewRuntime: environment (a repeated init)", () => {
  const make = () => {
    const worker = new FakeWorker();
    const rt = new ViewRuntime(
      {
        load: () => Promise.resolve("// view"),
        spawn: () => worker,
        call: () => Promise.resolve(null),
        setTimer: () => 1,
        clearTimer: () => undefined,
        later: () => undefined,
        now: () => 0,
      },
      { slot: "shell.tab", context: { tab: "t" }, size: "regular", theme: { mode: "light", tokens: {} }, locale: "en-GB" },
    );
    const inits = () => worker.posted.filter((m): m is ShellMessage & { t: "init" } => (m as { t: string }).t === "init");
    return { rt, worker, inits };
  };

  it("values set before the worker starts go in the first init, sent once", async () => {
    const { rt, inits } = make();
    rt.setEnvironment({ size: "wide", theme: { mode: "dark", tokens: {} }, locale: "fr-FR" });
    await rt.start();
    expect(inits()).toEqual([
      expect.objectContaining({ t: "init", size: "wide", theme: { mode: "dark", tokens: {} }, locale: "fr-FR", context: { tab: "t" } }),
    ]);
  });

  it("resends init when the class changes while running, never for the same class or once ended", async () => {
    const { rt, inits } = make();
    await rt.start();
    rt.setEnvironment({ size: "regular" });
    rt.setEnvironment({ size: "compact" });
    rt.setEnvironment({ size: "compact" });
    expect(inits().map((m) => m.size)).toEqual(["regular", "compact"]);
    rt.dispose();
    rt.setEnvironment({ size: "wide" });
    expect(inits()).toHaveLength(2);
  });

  it("resends init with the new theme, keeping the size, locale, slot and context", async () => {
    const { rt, inits } = make();
    await rt.start();
    rt.setEnvironment({ theme: { mode: "dark", tokens: {} } });
    expect(inits()).toHaveLength(2);
    expect(inits()[1]).toEqual({
      t: "init", api: 1, slot: "shell.tab", context: { tab: "t" },
      theme: { mode: "dark", tokens: {} }, locale: "en-GB", size: "regular", worktree: null,
    });
  });

  it("resends init when the worktree shown changes, back to the main checkout too", async () => {
    const { rt, inits } = make();
    await rt.start();
    rt.setEnvironment({ worktree: null });
    expect(inits()).toHaveLength(1);
    rt.setEnvironment({ worktree: "fix-runner" });
    rt.setEnvironment({ worktree: "fix-runner" });
    rt.setEnvironment({ size: "regular" });
    expect(inits()).toHaveLength(2);
    expect(inits()[1]).toMatchObject({ worktree: "fix-runner", size: "regular", locale: "en-GB" });
    rt.setEnvironment({ worktree: null });
    expect(inits()).toHaveLength(3);
    expect(inits()[2]).toMatchObject({ worktree: null });
  });

  it("an equal theme, even as a fresh object or with tokens in another order, sends nothing", async () => {
    const { rt, inits } = make();
    rt.setEnvironment({ theme: { mode: "light", tokens: { a: "1", b: "2" } } });
    await rt.start();
    rt.setEnvironment({ theme: { mode: "light", tokens: { b: "2", a: "1" } } });
    rt.setEnvironment({ size: "regular", locale: "en-GB", theme: { mode: "light", tokens: { a: "1", b: "2" } } });
    rt.setEnvironment({});
    expect(inits()).toHaveLength(1);
    rt.setEnvironment({ theme: { mode: "light", tokens: { a: "1", b: "3" } } });
    expect(inits()).toHaveLength(2);
  });

  it("resends init on a locale change, once for several values changed together", async () => {
    const { rt, inits } = make();
    await rt.start();
    rt.setEnvironment({ locale: "fr-FR" });
    rt.setEnvironment({ locale: "de-DE", size: "wide", theme: { mode: "dark", tokens: {} } });
    expect(inits().map((m) => [m.locale, m.size, m.theme.mode])).toEqual([
      ["en-GB", "regular", "light"],
      ["fr-FR", "regular", "light"],
      ["de-DE", "wide", "dark"],
    ]);
  });
});
