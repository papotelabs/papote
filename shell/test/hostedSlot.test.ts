// Hosting a view a plugin lends to another plugin's view slot (a Dashboard panel): which lent view
// a `ui-slot` runs (plugins/slotViews.ts), the `config` write-back relayed to the host and back
// (plugins/slotConfig.ts), and the runtime's side of it: the `config` message read, answered as a
// `result`, and the host's `config-result` command on its `ui-slot`.

import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { describe, expect, it } from "vitest";
import { parseWorkerMessage } from "../src/plugins/protocol";
import { ConfigRefusal, NOT_HOSTED, ViewRuntime } from "../src/plugins/runtime";
import { CONFIG_TEXT, CONFIG_TIMEOUT_MS, ConfigRelay, MAX_WAITING_CONFIGS } from "../src/plugins/slotConfig";
import { hostedViewOf, ownsSlot } from "../src/plugins/slotViews";
import { FakeWorker } from "./fakes";

const grant = { plugin: "x" } as unknown as PluginGrant;

function plugin(id: string, over: Partial<PluginView> = {}): PluginView {
  return {
    id, name: id, version: "0.1.0", description: "", added: grant, state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {}, ...over,
  };
}
const snapshot = (...plugins: PluginView[]): PluginsSnapshot => ({ plugins: Object.fromEntries(plugins.map((p) => [p.id, p])) });

const runs = { slot: "dashboard.panel", id: "runs", title: "Runs", view: "panels/runs.js" };
const runner = plugin("runner", { name: "Runner", slotViews: [runs, { slot: "other.panel", id: "runs", view: "x.js" }] });

describe("which lent view a ui-slot runs", () => {
  it("runs the contributor's entry for the slot, inside a view of the slot's owner only", () => {
    expect(hostedViewOf(snapshot(runner), "dashboard", "dashboard.panel", "runner.runs")).toEqual({ kind: "found", plugin: runner, entry: runs });
    expect(hostedViewOf(snapshot(runner), "files", "dashboard.panel", "runner.runs")).toEqual({ kind: "not-owner" });
    expect(hostedViewOf(snapshot(runner), "dash", "dashboard.panel", "runner.runs")).toEqual({ kind: "not-owner" });
    expect([ownsSlot("dashboard", "dashboard."), ownsSlot("", ".panel"), ownsSlot("dashboard", "dashboard.panel")]).toEqual([false, false, true]);
  });

  it("finds nothing for a plugin not added, an entry of another slot, or a malformed name", () => {
    const missing = { kind: "missing" };
    expect(hostedViewOf(snapshot({ ...runner, added: null }), "dashboard", "dashboard.panel", "runner.runs")).toEqual(missing);
    expect(hostedViewOf(snapshot(runner), "dashboard", "dashboard.panel", "runner.other")).toEqual(missing);
    expect(hostedViewOf(snapshot(runner), "dashboard", "dashboard.panel", "git.branch")).toEqual(missing);
    for (const bad of ["", "runner", ".runs", "runner.", "constructor.runs", "__proto__.runs"]) {
      expect(hostedViewOf(snapshot(runner), "dashboard", "dashboard.panel", bad)).toEqual(missing);
    }
    expect(hostedViewOf(undefined, "dashboard", "dashboard.panel", "runner.runs")).toEqual(missing);
  });
});

/** A relay with a clock the test runs. */
function relayWith(listens = true) {
  const sent: { request: string; config: Record<string, unknown> }[] = [];
  const timers = new Map<number, () => void>();
  let next = 0;
  const relay = new ConfigRelay({
    listens: () => listens,
    send: (p) => { sent.push(p); },
    setTimer: (fn) => { next += 1; timers.set(next, fn); return next; },
    clearTimer: (h) => { timers.delete(h as number); },
  });
  return { relay, sent, timers };
}

describe("the config write-back", () => {
  it("sends the host the config with a request id, and settles on its answer", async () => {
    const { relay, sent, timers } = relayWith();
    const saved = relay.request({ text: "Hi" });
    expect(sent).toEqual([{ request: "c1", config: { text: "Hi" } }]);
    expect(relay.answer({ request: "c1" })).toBe(true);
    await expect(saved).resolves.toBeUndefined();
    expect(timers.size).toBe(0);
    const refused = relay.request({ text: "x" });
    relay.answer({ request: "c2", error: "  Too large: at most 16 KB.  " });
    await expect(refused).rejects.toEqual(new ConfigRefusal("refused", "Too large: at most 16 KB."));
    // Answered twice, or never asked: ignored. A malformed answer is refused.
    expect(relay.answer({ request: "c2" })).toBe(true);
    expect(relay.answer({ request: 3 })).toBe(false);
    expect(relay.answer({ request: "c9", error: 4 })).toBe(false);
  });

  it("refuses at once when the host does not listen, and when too many wait", async () => {
    await expect(relayWith(false).relay.request({})).rejects.toEqual(new ConfigRefusal("no-host", CONFIG_TEXT.noHost));
    const { relay } = relayWith();
    for (let i = 0; i < MAX_WAITING_CONFIGS; i += 1) void relay.request({}).catch(() => undefined);
    await expect(relay.request({})).rejects.toMatchObject({ code: "refused", message: CONFIG_TEXT.busy });
  });

  it("fails a request the host leaves unanswered, and every one still waiting when the slot goes", async () => {
    const { relay, timers } = relayWith();
    const late = relay.request({});
    // The clock fires the one timer, which is then gone.
    for (const [id, fire] of [...timers]) { timers.delete(id); fire(); }
    await expect(late).rejects.toMatchObject({ code: "timeout" });
    expect(CONFIG_TIMEOUT_MS).toBe(15_000);
    const waiting = relay.request({});
    relay.dispose();
    await expect(waiting).rejects.toMatchObject({ code: "no-host", message: CONFIG_TEXT.gone });
    expect(timers.size).toBe(0);
  });
});

function runtime(config?: (c: Record<string, unknown>) => Promise<void>) {
  const worker = new FakeWorker();
  const rt = new ViewRuntime(
    { load: () => Promise.resolve(""), spawn: () => worker, call: () => Promise.resolve(null), setTimer: () => 1, clearTimer: () => undefined, later: () => undefined, ...(config ? { config } : {}) },
    { slot: "dashboard.panel", context: { instance: "p_1", config: {} } },
  );
  return { rt, worker };
}
const flush = () => new Promise((r) => setTimeout(r, 0));

describe("the runtime's config message", () => {
  it("reads a config only as an object with an integer id", () => {
    expect(parseWorkerMessage({ t: "config", id: 2, config: { a: 1 } })).toEqual({ t: "config", id: 2, config: { a: 1 } });
    for (const bad of [{ t: "config", id: 2, config: [1] }, { t: "config", id: "2", config: {} }, { t: "config", id: 1.5, config: {} }, { t: "config", id: 1, config: null }]) {
      expect(parseWorkerMessage(bad)).toBeNull();
    }
  });

  it("answers a result of the same id: ok once saved, the refusal's code otherwise, no-host when nobody hosts it", async () => {
    let answer: Promise<void> = Promise.resolve();
    const { rt, worker } = runtime(() => answer);
    await rt.start();
    worker.emit({ t: "config", id: 7, config: { text: "Hi" } });
    await flush();
    expect(worker.posted.at(-1)).toEqual({ t: "result", id: 7, ok: true, value: null });
    answer = Promise.reject(new ConfigRefusal("refused", "Too large"));
    worker.emit({ t: "config", id: 8, config: {} });
    await flush();
    expect(worker.posted.at(-1)).toEqual({ t: "result", id: 8, ok: false, error: { code: "refused", message: "Too large" } });
    const alone = runtime();
    await alone.rt.start();
    alone.worker.emit({ t: "config", id: 1, config: {} });
    await flush();
    expect(alone.worker.posted.at(-1)).toEqual({ t: "result", id: 1, ok: false, error: { code: "no-host", message: NOT_HOSTED } });
  });

  it("takes config-result on a ui-slot the view placed, as a command", async () => {
    const { rt, worker } = runtime();
    await rt.start();
    worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node: { id: "s", kind: "element", tag: "ui-slot", props: { slot: "dashboard.panel", contribution: "runner.runs" }, events: ["config"], children: [] } }] });
    const got: unknown[] = [];
    rt.registerTarget("s", (name, args) => { got.push([name, args]); return name === "config-result"; });
    worker.emit({ t: "command", node: "s", name: "config-result", args: { request: "c1" } });
    worker.emit({ t: "command", node: "s", name: "reveal", args: {} });
    expect(got).toEqual([["config-result", { request: "c1" }], ["reveal", {}]]);
    expect(worker.posted.at(-1)).toMatchObject({ t: "error", code: "bad-command", node: "s" });
  });
});

/** A worker that clones what it is posted, as the real one does: a proxy cannot be cloned. */
class CloningWorker extends FakeWorker {
  override postMessage(message: unknown): void { super.postMessage(structuredClone(message)); }
}

describe("the context posted to a lent view", () => {
  const nested = () => new Proxy({ instance: "p_1", config: new Proxy({ text: "Hi", deep: { n: 1 } }, {}) }, {});
  const build = (worker: FakeWorker, context: Record<string, unknown>) =>
    new ViewRuntime(
      { load: () => Promise.resolve(""), spawn: () => worker, call: () => Promise.resolve(null), setTimer: () => 1, clearTimer: () => undefined, later: () => undefined },
      { slot: "dashboard.panel", context },
    );

  it("sends a plain copy: a nested store proxy in context does not break init or a later context", async () => {
    const worker = new CloningWorker();
    const rt = build(worker, nested());
    await rt.start();
    expect(rt.state()).toEqual({ kind: "running", drawn: false });
    expect(worker.posted[0]).toMatchObject({ t: "init", context: { instance: "p_1", config: { text: "Hi", deep: { n: 1 } } } });
    rt.setContext({ instance: "p_1", config: new Proxy({ text: "Yo" }, {}) });
    expect(worker.posted.at(-1)).toEqual({ t: "context", context: { instance: "p_1", config: { text: "Yo" } } });
    expect(rt.state().kind).toBe("running");
  });

  it("shows the view as failed, not loading, when the worker cannot take a message", async () => {
    const worker = new FakeWorker();
    worker.postMessage = () => { throw new DOMException("could not be cloned", "DataCloneError"); };
    const rt = build(worker, { instance: "p_1" });
    await rt.start();
    expect(rt.state()).toMatchObject({ kind: "failed" });
    expect(worker.terminated).toBe(true);
  });
});
