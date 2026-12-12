// The dev loop's restart, its pure parts: the app action read off the wire and as a button's
// target, `dev_loop_status` read defensively, the pre-flight's decision, the controller's phases
// against a fake Tauri bridge, the failed rebuild told once, and the shell's own toast.

import { describe, expect, it } from "vitest";
import { actionOf } from "../src/api/notificationWire";
import { notifyTarget } from "../src/state/cardOutcomes";
import { buildFailedDetail, createBuildFailedNotice, createDevLoop, devLoopStatusOf, rejectionText, restartNoteOf } from "../src/state/devLoop";
import { preflightDecision } from "../src/state/updates";
import type { TauriBridge } from "../src/state/tauriBridge";
import { createToastList, type ToastTimers } from "../src/state/toastList";

describe("the app action: narrowing", () => {
  it("reads { label, app: dev-restart } off the wire, and nothing else as an app action", () => {
    expect(actionOf({ label: "Rebuild and restart", app: "dev-restart" })).toEqual({ label: "Rebuild and restart", app: "dev-restart" });
    // An app this shell does not know (a newer core): no button.
    expect(actionOf({ label: "Go", app: "launch-rockets" })).toBeNull();
    // Exactly one of link, command and app.
    expect(actionOf({ label: "Go", app: "dev-restart", link: "/w/dev" })).toBeNull();
    expect(actionOf({ label: "Go", app: "dev-restart", command: "git.pull" })).toBeNull();
    expect(actionOf({ app: "dev-restart" })).toBeNull();
    // The other two still read.
    expect(actionOf({ label: "Open", link: "/w/dev" })).toEqual({ label: "Open", link: "/w/dev" });
    expect(actionOf({ label: "Pull", command: "git.pull" })).toEqual({ label: "Pull", command: "git.pull" });
  });

  it("makes dev-restart an app target, and refuses an unknown app with why", () => {
    expect(notifyTarget({ label: "Rebuild and restart", app: "dev-restart" })).toEqual({ kind: "app", app: "dev-restart", label: "Rebuild and restart" });
    // Card data is not parsed by the wire: a newer core's value can reach it.
    const newer = JSON.parse('{"label":"Go","app":"launch-rockets"}') as { label: string; app: "dev-restart" };
    const target = notifyTarget(newer);
    expect(target.kind).toBe("unsupported");
    expect(target.kind === "unsupported" ? target.why : "").toMatch(/does not know this action/);
  });
});

describe("dev_loop_status, read defensively", () => {
  it("is active only for active: true, and keeps a non-empty log only then", () => {
    expect(devLoopStatusOf({ active: true })).toEqual({ active: true });
    expect(devLoopStatusOf({ active: true, buildFailedLog: "C:\\p\\target\\papote-dev-loop\\build-failed.log" }))
      .toEqual({ active: true, buildFailedLog: "C:\\p\\target\\papote-dev-loop\\build-failed.log" });
    expect(devLoopStatusOf({ active: true, buildFailedLog: "  " })).toEqual({ active: true });
    expect(devLoopStatusOf({ active: true, buildFailedLog: "b.log", firstError: "error: x" }))
      .toEqual({ active: true, buildFailedLog: "b.log", firstError: "error: x" });
    expect(devLoopStatusOf({ active: true, buildFailedLog: "b.log", firstError: " " })).toEqual({ active: true, buildFailedLog: "b.log" });
    expect(devLoopStatusOf({ active: true, firstError: "error: x" })).toEqual({ active: true });
    expect(devLoopStatusOf({ active: false, buildFailedLog: "x.log" })).toEqual({ active: false });
    expect(devLoopStatusOf({ active: "yes" })).toEqual({ active: false });
    expect(devLoopStatusOf(null)).toEqual({ active: false });
    expect(devLoopStatusOf("active")).toEqual({ active: false });
  });

  it("puts a rejection in words", () => {
    expect(rejectionText("Papote is not running in its dev loop, so it cannot restart itself.")).toBe("Papote is not running in its dev loop, so it cannot restart itself.");
    expect(rejectionText(new Error("boom"))).toBe("boom");
    expect(rejectionText(undefined)).toBe("the app gave no reason.");
  });
});

describe("the pre-flight's decision", () => {
  it("waits while loading, goes when clear, asks when turns work or a workspace is unreadable", () => {
    expect(preflightDecision({ kind: "loading" })).toBe("wait");
    expect(preflightDecision({ kind: "clear" })).toBe("go");
    expect(preflightDecision({ kind: "running", conversations: [{ id: "c", title: "t", workspace: "dev", workspaceName: "Dev", updatedAt: 0 }] })).toBe("ask");
    expect(preflightDecision({ kind: "unknown", workspaces: ["Dev"] })).toBe("ask");
  });
});

/** A bridge whose commands answer from `answers`; a function rejects with what it throws. */
function fakeBridge(answers: Record<string, () => unknown>) {
  const calls: string[] = [];
  const bridge: TauriBridge = {
    invoke: <T,>(command: string) => {
      calls.push(command);
      const answer = answers[command];
      if (answer === undefined) return Promise.reject(new Error(`unknown command ${command}`));
      try {
        return Promise.resolve(answer() as T);
      } catch (err) {
        return Promise.reject(err instanceof Error ? err : new Error(String(err)));
      }
    },
    listen: () => Promise.resolve(() => {}),
  };
  return { calls, bridge: () => Promise.resolve(bridge) };
}

describe("createDevLoop: the controller", () => {
  it("is inactive in a browser: no command sent, a press does nothing", async () => {
    const loop = createDevLoop(null);
    expect(await loop.load()).toEqual({ active: false });
    loop.request();
    expect(loop.state.phase).toBe("idle");
    await loop.restartNow();
    expect(loop.state.phase).toBe("idle");
  });

  it("asks the app once, and counts a failed command as inactive", async () => {
    const ok = fakeBridge({ dev_loop_status: () => ({ active: true, buildFailedLog: "b.log" }) });
    const loop = createDevLoop(ok.bridge);
    await loop.load();
    await loop.load();
    expect(ok.calls).toEqual(["dev_loop_status"]);
    expect(loop.state.active).toBe(true);
    expect(loop.state.buildFailedLog).toBe("b.log");

    const none = createDevLoop(fakeBridge({}).bridge);
    expect(await none.load()).toEqual({ active: false });
    expect(none.state.active).toBe(false);
  });

  it("goes checking on a press, waiting on Restart when they finish, idle on Cancel", async () => {
    const loop = createDevLoop(fakeBridge({ dev_loop_status: () => ({ active: true }) }).bridge);
    await loop.load();
    loop.request();
    expect(loop.state.phase).toBe("checking");
    loop.waitForClear();
    expect(loop.state.phase).toBe("waiting");
    // A second press while waiting reopens the pre-flight; Cancel there ends the wait.
    loop.request();
    expect(loop.state.phase).toBe("checking");
    loop.cancel();
    expect(loop.state.phase).toBe("idle");
    // Without a press first, Restart when they finish does nothing.
    loop.waitForClear();
    expect(loop.state.phase).toBe("idle");
  });

  it("keeps a refused restart's message, and a new press clears it", async () => {
    const refused = "The restart request C:\\x could not be written (denied).";
    const fake = fakeBridge({ dev_loop_status: () => ({ active: true }), dev_restart: () => { throw new Error(refused); } });
    const loop = createDevLoop(fake.bridge);
    await loop.load();
    await loop.restartNow();
    expect(fake.calls).toEqual(["dev_loop_status", "dev_restart"]);
    expect(loop.state.phase).toBe("idle");
    expect(loop.state.error).toBe(refused);
    loop.request();
    expect(loop.state.error).toBeNull();
  });

  it("tells the phase and the refusal on the pressed card only", async () => {
    const refused = "denied";
    const fake = fakeBridge({ dev_loop_status: () => ({ active: true }), dev_restart: () => { throw new Error(refused); } });
    const loop = createDevLoop(fake.bridge);
    await loop.load();
    loop.request("card-a");
    expect(loop.state.origin).toBe("card-a");
    loop.waitForClear();
    expect(restartNoteOf(loop.state, "card-a")).toEqual({ phase: "waiting", error: null });
    expect(restartNoteOf(loop.state, "card-b")).toEqual({ phase: null, error: null });
    expect(restartNoteOf(loop.state, null)).toEqual({ phase: null, error: null });
    await loop.restartNow();
    expect(restartNoteOf(loop.state, "card-a")).toEqual({ phase: null, error: refused });
    expect(restartNoteOf(loop.state, "card-b")).toEqual({ phase: null, error: null });
    // A press on the other card moves the note there, and clears the refusal.
    loop.request("card-b");
    loop.waitForClear();
    expect(restartNoteOf(loop.state, "card-a")).toEqual({ phase: null, error: null });
    expect(restartNoteOf(loop.state, "card-b")).toEqual({ phase: "waiting", error: null });
  });

  it("shows restarting on the pressed card once the app accepted", async () => {
    const loop = createDevLoop(fakeBridge({ dev_loop_status: () => ({ active: true }), dev_restart: () => null }).bridge);
    await loop.load();
    loop.request("card-a");
    await loop.restartNow();
    expect(restartNoteOf(loop.state, "card-a").phase).toBe("restarting");
    expect(restartNoteOf(loop.state, "card-b").phase).toBeNull();
  });

  it("stays restarting once the app accepted (it exits)", async () => {
    const loop = createDevLoop(fakeBridge({ dev_loop_status: () => ({ active: true }), dev_restart: () => null }).bridge);
    await loop.load();
    await loop.restartNow();
    expect(loop.state.phase).toBe("restarting");
    loop.request();
    loop.cancel();
    expect(loop.state.phase).toBe("restarting");
  });
});

describe("the failed rebuild, told once per launch", () => {
  it("tells the first status with a log, never again, nor a log this session saw", () => {
    const told: Array<[string, string | undefined]> = [];
    const seen = new Set<string>();
    const notice = createBuildFailedNotice((log, err) => told.push([log, err]), (log) => seen.has(log), (log) => seen.add(log));
    expect(notice({ active: true })).toBe(false);
    expect(notice({ active: true, buildFailedLog: "b.log", firstError: "error[E0308]: x" })).toBe(true);
    expect(notice({ active: true, buildFailedLog: "b.log" })).toBe(false);
    expect(told).toEqual([["b.log", "error[E0308]: x"]]);
    expect(seen.has("b.log")).toBe(true);

    // A reload of the window in the same launch: its session remembers.
    const again: string[] = [];
    const reloaded = createBuildFailedNotice((log) => again.push(log), (log) => seen.has(log), (log) => seen.add(log));
    expect(reloaded({ active: true, buildFailedLog: "b.log" })).toBe(false);
    expect(again).toEqual([]);
  });

  it("shows the first error as the detail, else the log's path", () => {
    const path = (p: string) => `in ${p}`;
    expect(buildFailedDetail("b.log", "error: x", path)).toBe("error: x");
    expect(buildFailedDetail("b.log", undefined, path)).toBe("in b.log");
    expect(buildFailedDetail("b.log", "  ", path)).toBe("in b.log");
  });
});

describe("createToastList: the shell's own toast", () => {
  const timers: ToastTimers = { set: () => 0, clear: () => {}, now: () => 0 };

  it("stays (no timer), is replaced by its key, and runs its action once", () => {
    const armed: number[] = [];
    const list = createToastList(3, { ...timers, set: (_fn, ms) => { armed.push(ms); return 0; } });
    const owner = {};
    let opened = 0;
    list.pushApp(owner, "build-failed", { title: "The rebuild failed", detail: "b.log", tone: "danger", action: "Open log" }, () => { opened += 1; });
    const id = list.pushApp(owner, "build-failed", { title: "The rebuild failed", detail: "c.log", tone: "danger", action: "Open log" }, () => { opened += 1; });
    expect(armed).toEqual([]);
    expect(list.list).toHaveLength(1);
    const shown = list.list[0];
    expect(shown?.kind === "app" ? shown.app : null).toEqual({ title: "The rebuild failed", detail: "c.log", tone: "danger", action: "Open log" });
    list.hold(id, true);
    list.act(id);
    list.act(id);
    expect(opened).toBe(1);
    expect(list.list).toHaveLength(0);
  });
});
