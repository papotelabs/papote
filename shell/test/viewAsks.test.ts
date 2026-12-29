// A view's `propose`, `notify` and `watch-turns` (plugins/viewAsks.ts): read from what the worker
// posted, `propose` only within the person's press told to the view, one per press, `notify`'s
// route made a link of the view's workspace, and turn ends relayed only to a view that watches.

import { describe, expect, it, vi } from "vitest";
import type { NotifyAsk, ViewAskDeps } from "../src/plugins/viewAsks";
import { notifyLink } from "../src/plugins/viewAsks";
import { parseWorkerMessage } from "../src/plugins/protocol";
import { ViewRuntime } from "../src/plugins/runtime";
import { TurnEnds } from "../src/plugins/turnEnds";
import type { TurnEnd } from "@papote/plugin";
import { FakeWorker } from "./fakes";

/** A DOM event as the page dispatches it; jsdom cannot make a trusted one. */
const press = { type: "click", isTrusted: true } as unknown as Event;
const flush = () => new Promise((r) => setTimeout(r, 0));

function asks() {
  let heard: ((end: TurnEnd) => void) | null = null;
  const unwatch = vi.fn(() => { heard = null; });
  const deps = {
    propose: vi.fn<ViewAskDeps["propose"]>(() => Promise.resolve({ conversation: "c_new" })),
    notify: vi.fn<(ask: NotifyAsk) => Promise<void>>(() => Promise.resolve()),
    start: vi.fn<ViewAskDeps["start"]>(() => Promise.resolve({ started: [{ id: "c_1", title: "T" }] })),
    watchTurns: vi.fn<ViewAskDeps["watchTurns"]>((fn) => {
      heard = fn;
      return unwatch;
    }),
  };
  return { deps, unwatch, end: (e: TurnEnd) => heard?.(e) };
}

async function running(deps: ViewAskDeps | null, workspace: string | null = "dev") {
  const worker = new FakeWorker();
  let current: Event | undefined;
  const rt = new ViewRuntime(
    {
      load: () => Promise.resolve("// view"), spawn: () => worker, call: () => Promise.resolve(null), setTimer: () => 1, clearTimer: () => undefined, later: () => undefined,
      acts: { grant: () => [], currentEvent: () => current },
      asks: deps,
      workspace,
    },
    { slot: "shell.tab", context: {} },
  );
  await rt.start();
  worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node: { id: "b", kind: "element", tag: "ui-button", props: {}, events: ["press"], children: [] } }] });
  worker.posted = [];
  /** The person presses the view's button: the runtime tells the view, during the DOM event. */
  const pressed = () => {
    current = press;
    rt.event("b", "press");
    current = undefined;
  };
  return { rt, worker, pressed };
}

describe("reading the asks", () => {
  it("reads propose and notify with their fields only, a malformed one as refused, one without an id as nothing", () => {
    expect(parseWorkerMessage({ t: "propose", id: 1, agent: "assistant", task: "Go", extra: true })).toEqual({ t: "propose", id: 1, ask: { agent: "assistant", task: "Go" } });
    expect(parseWorkerMessage({ t: "propose", id: 2, agent: "assistant", task: "Go", title: "T", workingFolder: "C:\\w" }))
      .toEqual({ t: "propose", id: 2, ask: { agent: "assistant", task: "Go", title: "T", workingFolder: "C:\\w" } });
    expect(parseWorkerMessage({ t: "propose", id: 3, agent: 4, task: "Go" })).toMatchObject({ t: "propose", id: 3, ask: expect.stringContaining("agent") as string });
    expect(parseWorkerMessage({ t: "propose", agent: "assistant", task: "Go" })).toBeNull();
    expect(parseWorkerMessage({ t: "notify", id: 4, title: "Done", action: { label: "Open", route: "papote:runs", x: 1 } }))
      .toEqual({ t: "notify", id: 4, ask: { title: "Done", action: { label: "Open", route: "papote:runs" } } });
    expect(parseWorkerMessage({ t: "notify", id: 5, title: "" })).toMatchObject({ t: "notify", id: 5, ask: expect.any(String) as string });
    expect(parseWorkerMessage({ t: "watch-turns", on: true })).toEqual({ t: "watch-turns", on: true });
    expect(parseWorkerMessage({ t: "watch-turns", on: "yes" })).toBeNull();
  });

  it("makes a notification's route a link of the view's workspace", () => {
    expect(notifyLink("papote:runner/runs", "dev")).toBe("/w/dev/runner/runs");
    expect(notifyLink("/w/dev/files/a.rs", "dev")).toBe("/w/dev/files/a.rs");
    expect(notifyLink("show:/w/dev/runner#runs-list", "dev")).toBe("show:/w/dev/runner#runs-list");
    for (const bad of ["https://example.com", "papote:../x", "javascript:alert(1)", "runs"]) expect(notifyLink(bad, "dev")).toBeNull();
  });
});

describe("propose", () => {
  it("is refused without the person's press, then sent once per press with the view's ask, answering the conversation", async () => {
    const { deps } = asks();
    const { worker, pressed } = await running(deps);
    worker.emit({ t: "propose", id: 1, agent: "assistant", task: "Go" });
    await flush();
    expect(worker.posted).toContainEqual({ t: "result", id: 1, ok: false, error: { code: "no-gesture", message: expect.stringContaining("press") as string } });
    pressed();
    worker.emit({ t: "propose", id: 2, agent: "rust.writer", task: "Fix it", title: "Fix" });
    worker.emit({ t: "propose", id: 3, agent: "assistant", task: "Again" });
    await flush();
    expect(deps.propose.mock.calls).toEqual([[{ agent: "rust.writer", task: "Fix it", title: "Fix" }]]);
    expect(worker.posted).toContainEqual({ t: "result", id: 2, ok: true, value: { conversation: "c_new" } });
    expect(worker.posted).toContainEqual({ t: "result", id: 3, ok: false, error: { code: "no-gesture", message: expect.any(String) as string } });
  });

  it("passes the server's refusal on, its code and words kept, and answers a malformed one invalid", async () => {
    const { deps } = asks();
    const { RpcFailure } = await import("../src/api/rpc");
    deps.propose.mockImplementation(() => Promise.reject(new RpcFailure({ code: -32602, message: "workspace dev has no agent `x`; it has: assistant" })));
    const { worker, pressed } = await running(deps);
    pressed();
    worker.emit({ t: "propose", id: 1, agent: "x", task: "Go" });
    worker.emit({ t: "propose", id: 2, agent: "", task: "Go" });
    await flush();
    expect(worker.posted).toContainEqual({ t: "result", id: 1, ok: false, error: { code: -32602, message: "workspace dev has no agent `x`; it has: assistant" } });
    expect(worker.posted).toContainEqual({ t: "result", id: 2, ok: false, error: { code: "invalid", message: expect.stringContaining("agent") as string } });
  });

  it("is refused no-workspace for a view drawn in none", async () => {
    const { worker, pressed } = await running(null, null);
    pressed();
    worker.emit({ t: "propose", id: 1, agent: "assistant", task: "Go" });
    worker.emit({ t: "notify", id: 2, title: "Done" });
    await flush();
    expect(worker.posted).toContainEqual({ t: "result", id: 1, ok: false, error: { code: "no-workspace", message: expect.any(String) as string } });
    expect(worker.posted).toContainEqual({ t: "result", id: 2, ok: false, error: { code: "no-workspace", message: expect.any(String) as string } });
  });
});

describe("notify", () => {
  it("needs no press, and sends the button's route as a link of the workspace", async () => {
    const { deps } = asks();
    const { worker } = await running(deps);
    worker.emit({ t: "notify", id: 1, title: "Build finished", body: "3 warnings", action: { label: "Open runs", route: "papote:runner/runs" } });
    worker.emit({ t: "notify", id: 2, title: "Bad", action: { label: "Open", route: "https://example.com" } });
    await flush();
    expect(deps.notify.mock.calls).toEqual([[{ title: "Build finished", body: "3 warnings", action: { label: "Open runs", link: "/w/dev/runner/runs" } }]]);
    expect(worker.posted).toContainEqual({ t: "result", id: 1, ok: true, value: null });
    expect(worker.posted).toContainEqual({ t: "result", id: 2, ok: false, error: { code: "invalid", message: expect.stringContaining("action.route") as string } });
  });
});

describe("start", () => {
  it("reads the list with its fields only, a malformed one as refused", () => {
    expect(parseWorkerMessage({ t: "start", id: 1, conversations: [{ agent: "assistant", task: "Go", title: "T", extra: 1 }, { agent: "a", task: "B" }] }))
      .toEqual({ t: "start", id: 1, ask: [{ agent: "assistant", task: "Go", title: "T" }, { agent: "a", task: "B" }] });
    for (const conversations of [[], "x", undefined, [{ agent: "a", task: "B", workingFolder: "C:\\w" }], Array.from({ length: 11 }, () => ({ agent: "a", task: "B" })), [{ agent: 4, task: "B" }]]) {
      expect(parseWorkerMessage({ t: "start", id: 2, conversations })).toMatchObject({ t: "start", id: 2, ask: expect.any(String) as string });
    }
    expect(parseWorkerMessage({ t: "start", conversations: [{ agent: "a", task: "B" }] })).toBeNull();
  });

  it("needs no press, goes to the view's start dep and answers what started", async () => {
    const { deps } = asks();
    const { worker } = await running(deps);
    worker.emit({ t: "start", id: 1, conversations: [{ agent: "assistant", task: "Go" }] });
    worker.emit({ t: "start", id: 2, conversations: [] });
    await flush();
    expect(deps.start.mock.calls).toEqual([[[{ agent: "assistant", task: "Go" }], expect.any(AbortSignal) as AbortSignal]]);
    expect(worker.posted).toContainEqual({ t: "result", id: 1, ok: true, value: { started: [{ id: "c_1", title: "T" }] } });
    expect(worker.posted).toContainEqual({ t: "result", id: 2, ok: false, error: { code: "invalid", message: expect.any(String) as string } });
  });

  it("aborts the starts still waiting when the view ends, and takes none after", async () => {
    const { deps } = asks();
    const signals: AbortSignal[] = [];
    deps.start.mockImplementation((_list, signal) => {
      signals.push(signal);
      return new Promise(() => undefined);
    });
    const { rt, worker } = await running(deps);
    worker.emit({ t: "start", id: 1, conversations: [{ agent: "assistant", task: "Go" }] });
    await flush();
    expect(signals.map((s) => s.aborted)).toEqual([false]);
    rt.dispose();
    expect(signals.map((s) => s.aborted)).toEqual([true]);
    // Posting after the end does nothing: a late ask is refused without reaching the dep.
    worker.emit({ t: "start", id: 2, conversations: [{ agent: "assistant", task: "Go" }] });
    await flush();
    expect(deps.start).toHaveBeenCalledTimes(1);
  });

  it("only stops listening to turn ends on `watch-turns: false`, its starts stay", async () => {
    const { deps } = asks();
    let signal: AbortSignal | null = null;
    deps.start.mockImplementation((_list, s) => {
      signal = s;
      return new Promise(() => undefined);
    });
    const { worker } = await running(deps);
    worker.emit({ t: "start", id: 1, conversations: [{ agent: "assistant", task: "Go" }] });
    worker.emit({ t: "watch-turns", on: false });
    await flush();
    expect((signal as AbortSignal | null)?.aborted).toBe(false);
  });

  it("tells the view a Cancel apart, and refuses a view drawn in no workspace", async () => {
    const { deps } = asks();
    const { ViewActRefusal } = await import("../src/plugins/viewActs");
    deps.start.mockImplementation(() => Promise.reject(new ViewActRefusal("declined", "The person declined.")));
    const { worker } = await running(deps);
    worker.emit({ t: "start", id: 1, conversations: [{ agent: "assistant", task: "Go" }] });
    await flush();
    expect(worker.posted).toContainEqual({ t: "result", id: 1, ok: false, error: { code: "declined", message: "The person declined." } });
    const none = await running(null, null);
    none.worker.emit({ t: "start", id: 1, conversations: [{ agent: "assistant", task: "Go" }] });
    await flush();
    expect(none.worker.posted).toContainEqual({ t: "result", id: 1, ok: false, error: { code: "no-workspace", message: expect.any(String) as string } });
  });
});

describe("turn ends", () => {
  it("reach the view only while it watches, once whatever it repeats, and stop when it goes", async () => {
    const { deps, unwatch, end } = asks();
    const { rt, worker } = await running(deps);
    end({ conversation: "c_1", outcome: "completed" });
    expect(deps.watchTurns).not.toHaveBeenCalled();
    worker.emit({ t: "watch-turns", on: true });
    worker.emit({ t: "watch-turns", on: true });
    expect(deps.watchTurns).toHaveBeenCalledTimes(1);
    end({ conversation: "c_1", outcome: "closed" });
    expect(worker.posted).toContainEqual({ t: "turn-ended", conversation: "c_1", outcome: "closed" });
    worker.emit({ t: "watch-turns", on: false });
    expect(unwatch).toHaveBeenCalledTimes(1);
    worker.emit({ t: "watch-turns", on: true });
    rt.dispose();
    expect(unwatch).toHaveBeenCalledTimes(2);
  });

  it("are handed to the listeners of their own workspace, its topic held while one listens", () => {
    const released: string[] = [];
    const hold = vi.fn((ws: string) => () => { released.push(ws); });
    const ends = new TurnEnds(hold);
    const dev = vi.fn();
    const other = vi.fn();
    const stopA = ends.add("dev", dev);
    const stopB = ends.add("dev", vi.fn());
    ends.add("diet", other);
    expect(hold.mock.calls).toEqual([["dev"], ["diet"]]);
    ends.deliver({ workspace: "dev", conversation: "c_1", turn: "r_1", outcome: "stopped" });
    expect(dev).toHaveBeenCalledWith({ conversation: "c_1", outcome: "stopped" });
    expect(other).not.toHaveBeenCalled();
    stopA();
    stopA();
    expect(released).toEqual([]);
    stopB();
    expect(released).toEqual(["dev"]);
    expect(ends.count("dev")).toBe(0);
    ends.deliver({ workspace: "dev", conversation: "c_2", turn: "r_2", outcome: "completed" });
    expect(dev).toHaveBeenCalledTimes(1);
  });
});
