// @vitest-environment jsdom
// A view's acts on its plugin's automations (plugins/viewAutomation.ts; wiki: Automated notes, "On
// which computer it runs"): read from what the worker posted and checked again, honoured only
// within the person's press (one act per press), sent by the shell itself with the view's own
// workspace and plugin, and answered with the result or a recognisable refusal.

import { describe, expect, it, vi } from "vitest";
import { ACT_GESTURE_MS } from "@papote/plugin";
import type { AutomationState } from "@bindings/AutomationState";
import { RpcFailure, codes } from "../src/api/rpc";

type Handler = (params: Record<string, unknown>) => unknown;
const handlers = vi.hoisted(() => new Map<string, Handler>());
const request = vi.hoisted(() => vi.fn((method: string, params: Record<string, unknown>) => {
  const h = handlers.get(method);
  return h ? Promise.resolve().then(() => h(params)) : Promise.reject(new Error(`no ${method}`));
}));
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.assign(real.connection, { request });
  return real;
});

import { parseWorkerMessage } from "../src/plugins/protocol";
import { ViewRuntime } from "../src/plugins/runtime";
import { ViewActs } from "../src/plugins/viewActs";
import { AUTOMATION_NO_GESTURE, answerAutomation, parseAutomation, type ReadAutomation, type ViewAutomationDeps } from "../src/plugins/viewAutomation";
import { viewAutomationDeps } from "../src/state/viewAsks";
import { FakeWorker } from "./fakes";

const HASH = "c".repeat(64);
const STATE: AutomationState = { key: "p1", approved: true, hash: HASH };
const flush = () => new Promise((r) => setTimeout(r, 0));
/** A DOM event as the page dispatches it; jsdom cannot make a trusted one. */
const press = (type = "click", isTrusted = true) => ({ type, isTrusted }) as unknown as Event;

function deps() {
  return {
    approve: vi.fn<ViewAutomationDeps["approve"]>(() => Promise.resolve({ state: STATE })),
    runNow: vi.fn<ViewAutomationDeps["runNow"]>(() => Promise.resolve({ state: STATE, started: true })),
    revoke: vi.fn<ViewAutomationDeps["revoke"]>(() => Promise.resolve()),
  };
}

/** The presses a view was told, on a clock the test moves. */
function acts() {
  let now = 1000;
  let current: Event | undefined;
  const a = new ViewActs({ grant: () => [], currentEvent: () => current, now: () => now });
  const told = (e: Event | null = press()) => {
    current = e ?? undefined;
    a.note();
    current = undefined;
  };
  return { a, told, later: (ms: number) => { now += ms; } };
}

/** A worker's message once read; a revoke names no hash. */
const read = (act: string, key = "p1"): ReadAutomation => {
  const message = parseAutomation({ t: "automation", id: 1, act, key, ...(act === "revoke" ? {} : { hash: HASH }) });
  if (message === null) throw new Error("not read");
  return message;
};

describe("reading an automation message", () => {
  it("reads the three acts, the key and the hash", () => {
    expect(parseWorkerMessage({ t: "automation", id: 1, act: "approve", key: "p1", hash: HASH })).toEqual({ t: "automation", id: 1, act: "approve", key: "p1", hash: HASH, problem: null });
    expect(parseWorkerMessage({ t: "automation", id: 2, act: "run", key: "p1", hash: HASH })).toMatchObject({ act: "run", problem: null });
    expect(parseWorkerMessage({ t: "automation", id: 3, act: "revoke", key: "p1" })).toEqual({ t: "automation", id: 3, act: "revoke", key: "p1", hash: "", problem: null });
  });

  it("reads a malformed one as refused, one without an id as nothing", () => {
    for (const bad of [
      { act: "stop", key: "p1", hash: HASH }, { act: "approve", key: "", hash: HASH }, { act: "approve", key: 7, hash: HASH },
      { act: "approve", key: "p1" }, { act: "run", key: "p1", hash: 9 }, { act: "run", key: "p1", hash: "" },
      { act: "revoke", key: "p1", hash: HASH }, { act: "approve", key: "k".repeat(201), hash: HASH },
    ]) {
      expect(parseWorkerMessage({ t: "automation", id: 4, ...bad })).toMatchObject({ id: 4, problem: expect.any(String) as string });
    }
    expect(parseWorkerMessage({ t: "automation", act: "approve", key: "p1", hash: HASH })).toBeNull();
    expect(parseWorkerMessage({ t: "automation", id: 1.5, act: "approve", key: "p1", hash: HASH })).toBeNull();
  });
});

describe("the press", () => {
  it("is needed by each of the three acts: none is sent outside one", async () => {
    const d = deps();
    const { a } = acts();
    for (const act of ["approve", "run", "revoke"]) {
      const refused = answerAutomation(read(act), d, a);
      await expect(refused).rejects.toMatchObject({ code: "no-gesture", message: AUTOMATION_NO_GESTURE });
    }
    expect(d.approve).not.toHaveBeenCalled();
    expect(d.runNow).not.toHaveBeenCalled();
    expect(d.revoke).not.toHaveBeenCalled();
  });

  it("allows each act within its window, with the key and the hash asked", async () => {
    const d = deps();
    const { a, told, later } = acts();
    told();
    later(ACT_GESTURE_MS - 1);
    await expect(answerAutomation(read("approve"), d, a)).resolves.toEqual({ state: STATE });
    expect(d.approve).toHaveBeenCalledWith("p1", HASH);
    told(press("keydown"));
    await expect(answerAutomation(read("run"), d, a)).resolves.toEqual({ state: STATE, started: true });
    expect(d.runNow).toHaveBeenCalledWith("p1", HASH);
    told(press("pointerdown"));
    await expect(answerAutomation(read("revoke"), d, a)).resolves.toBeNull();
    expect(d.revoke).toHaveBeenCalledWith("p1");
  });

  it("is too old after the window, and does one act: a second needs another press", async () => {
    const d = deps();
    const { a, told, later } = acts();
    told();
    later(ACT_GESTURE_MS + 1);
    await expect(answerAutomation(read("approve"), d, a)).rejects.toMatchObject({ code: "no-gesture" });
    told();
    await answerAutomation(read("approve", "p1"), d, a);
    await expect(answerAutomation(read("approve", "p2"), d, a)).rejects.toMatchObject({ code: "no-gesture" });
    await expect(answerAutomation(read("run", "p2"), d, a)).rejects.toMatchObject({ code: "no-gesture" });
    expect(d.approve).toHaveBeenCalledTimes(1);
    expect(d.runNow).not.toHaveBeenCalled();
    later(ACT_GESTURE_MS + 1);
    told();
    await answerAutomation(read("run", "p2"), d, a);
    expect(d.runNow).toHaveBeenCalledWith("p2", HASH);
  });

  it("is not an untrusted event, nor one that is no press (a scroll, a view event)", async () => {
    const d = deps();
    const { a, told } = acts();
    for (const e of [press("click", false), press("scroll"), press("message"), null]) {
      told(e);
      await expect(answerAutomation(read("approve"), d, a)).rejects.toMatchObject({ code: "no-gesture" });
    }
    expect(d.approve).not.toHaveBeenCalled();
  });

  it("is not taken by a request that is refused before it: malformed, or in no workspace", async () => {
    const d = deps();
    const { a, told } = acts();
    told();
    await expect(answerAutomation(read("approve", ""), d, a)).rejects.toMatchObject({ code: "invalid" });
    await expect(answerAutomation(read("approve"), null, a)).rejects.toMatchObject({ code: "no-workspace" });
    await expect(answerAutomation(read("approve"), d, a)).resolves.toEqual({ state: STATE });
  });
});

describe("the server's answer", () => {
  it("is a recognisable refusal for a hash that is no longer the automation's", async () => {
    const d = deps();
    const stale = new RpcFailure({ code: codes.conflict, message: "the automation changed since it was shown", data: { reason: "changed-since-shown" } });
    d.approve.mockRejectedValueOnce(stale);
    d.runNow.mockRejectedValueOnce(stale);
    const { a, told } = acts();
    told();
    await expect(answerAutomation(read("approve"), d, a)).rejects.toMatchObject({ name: "ViewActRefusal", code: "changed-since-shown" });
    // The press was spent on the stale panel: the person presses again on what is shown now.
    await expect(answerAutomation(read("approve"), d, a)).rejects.toMatchObject({ code: "no-gesture" });
    told(press("pointerdown"));
    await expect(answerAutomation(read("run"), d, a)).rejects.toMatchObject({ code: "changed-since-shown" });
  });

  it("keeps any other failure as the server said it", async () => {
    const d = deps();
    const unknown = new RpcFailure({ code: codes.notFound, message: "no automation gone" });
    d.revoke.mockRejectedValueOnce(unknown);
    const { a, told } = acts();
    told();
    await expect(answerAutomation(read("revoke", "gone"), d, a)).rejects.toBe(unknown);
  });
});

describe("the workspace and the plugin", () => {
  it("are the shell's own in each of the three methods", async () => {
    handlers.set("automation.approve", () => ({ state: STATE }));
    handlers.set("automation.runNow", () => ({ state: STATE, started: false }));
    handlers.set("automation.revoke", () => ({}));
    const bound = viewAutomationDeps("dev", "dashboard");
    if (bound === null) throw new Error("no deps in a workspace");
    await expect(bound.approve("p1", HASH)).resolves.toEqual({ state: STATE });
    expect(request).toHaveBeenLastCalledWith("automation.approve", { workspace: "dev", plugin: "dashboard", key: "p1", hash: HASH });
    await expect(bound.runNow("p1", HASH)).resolves.toEqual({ state: STATE, started: false });
    expect(request).toHaveBeenLastCalledWith("automation.runNow", { workspace: "dev", plugin: "dashboard", key: "p1", hash: HASH });
    await expect(bound.revoke("p1")).resolves.toBeUndefined();
    expect(request).toHaveBeenLastCalledWith("automation.revoke", { workspace: "dev", plugin: "dashboard", key: "p1" });
    expect(viewAutomationDeps("", "dashboard")).toBeNull();
  });

  it("are never taken from what the worker posted, and the view is answered with a result", async () => {
    request.mockClear();
    handlers.set("automation.approve", () => ({ state: STATE }));
    const worker = new FakeWorker();
    let current: Event | undefined;
    const rt = new ViewRuntime(
      {
        load: () => Promise.resolve("// view"), spawn: () => worker, call: () => Promise.resolve(null), setTimer: () => 1, clearTimer: () => undefined, later: () => undefined,
        workspace: "dev",
        acts: { grant: () => [], currentEvent: () => current },
        automation: viewAutomationDeps("dev", "dashboard"),
      },
      { slot: "shell.tab", context: {} },
    );
    await rt.start();
    worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node: { id: "b", kind: "element", tag: "ui-button", props: {}, events: ["press"], children: [] } }] });
    worker.posted = [];
    // No press told to the view yet: refused, nothing sent.
    worker.emit({ t: "automation", id: 1, act: "approve", key: "p1", hash: HASH });
    await flush();
    expect(worker.posted).toContainEqual(expect.objectContaining({ t: "result", id: 1, ok: false, error: expect.objectContaining({ code: "no-gesture" }) as unknown }));
    expect(request).not.toHaveBeenCalled();
    // The person presses the view's button; the worker then names another workspace and plugin.
    current = press();
    rt.event("b", "press");
    current = undefined;
    worker.emit({ t: "automation", id: 2, act: "approve", key: "p1", hash: HASH, workspace: "other", plugin: "evil" });
    await flush();
    expect(request).toHaveBeenCalledTimes(1);
    expect(request).toHaveBeenCalledWith("automation.approve", { workspace: "dev", plugin: "dashboard", key: "p1", hash: HASH });
    expect(worker.posted).toContainEqual({ t: "result", id: 2, ok: true, value: { state: STATE } });
  });

  it("answer a stale hash to the view as changed-since-shown, and no-workspace without deps", async () => {
    request.mockClear();
    handlers.set("automation.runNow", () => { throw new RpcFailure({ code: codes.conflict, message: "changed", data: { reason: "changed-since-shown" } }); });
    const worker = new FakeWorker();
    let current: Event | undefined;
    const make = (automation: ViewAutomationDeps | null) => new ViewRuntime(
      {
        load: () => Promise.resolve("// view"), spawn: () => worker, call: () => Promise.resolve(null), setTimer: () => 1, clearTimer: () => undefined, later: () => undefined,
        workspace: "dev", acts: { grant: () => [], currentEvent: () => current }, automation,
      },
      { slot: "shell.tab", context: {} },
    );
    const rt = make(viewAutomationDeps("dev", "dashboard"));
    await rt.start();
    worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node: { id: "b", kind: "element", tag: "ui-button", props: {}, events: ["press"], children: [] } }] });
    current = press();
    rt.event("b", "press");
    current = undefined;
    worker.emit({ t: "automation", id: 3, act: "run", key: "p1", hash: HASH });
    await flush();
    expect(worker.posted).toContainEqual(expect.objectContaining({ t: "result", id: 3, ok: false, error: expect.objectContaining({ code: "changed-since-shown" }) as unknown }));
    const none = make(null);
    await none.start();
    worker.emit({ t: "automation", id: 4, act: "revoke", key: "p1" });
    await flush();
    expect(worker.posted).toContainEqual(expect.objectContaining({ t: "result", id: 4, ok: false, error: expect.objectContaining({ code: "no-workspace" }) as unknown }));
  });
});
