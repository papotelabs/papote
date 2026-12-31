// The tracker of this connection's own background activities (api/backgroundTracker.ts): a begin,
// changes made before its answer, their pacing, the end, a new connection, and its silence when
// the server refuses or the ports break.

import { describe, expect, it } from "vitest";
import { BackgroundTracker, UPDATE_GAP_MS, type BackgroundPorts } from "../src/api/backgroundTracker";
import { RpcFailure, codes } from "../src/api/rpc";
import { fakeClock, fakePorts } from "./backgroundFakes";
import { settle } from "./fakes";

function tracker() {
  const p = fakePorts();
  const clock = fakeClock();
  return { ...p, clock, made: new BackgroundTracker(p.ports, clock.deps) };
}

describe("declaring an activity", () => {
  it("begins it as given, and ends it by the id the server answered", async () => {
    const t = tracker();
    const handle = t.made.begin({ label: "Downloading", part: "app", progress: 0.1 });
    expect(t.sent).toHaveLength(1);
    expect(t.sent[0]).toMatchObject({ method: "begin", params: { label: "Downloading", part: "app", progress: 0.1 } });
    expect(t.made.running).toBe(1);
    t.sent[0]?.resolve({ id: "bg_1" });
    await settle();
    handle.end();
    handle.end();
    expect(t.of("end").map((s) => s.params)).toEqual([{ id: "bg_1" }]);
    expect(t.made.running).toBe(0);
  });

  it("sends a change made before the begin was answered once it is", async () => {
    const t = tracker();
    const handle = t.made.begin({ label: "Cloning" });
    handle.update({ detail: "papote" });
    handle.update({ progress: 0.5 });
    expect(t.of("update")).toHaveLength(0);
    t.sent[0]?.resolve({ id: "bg_1" });
    await settle();
    expect(t.of("update").map((s) => s.params)).toEqual([{ id: "bg_1", detail: "papote", progress: 0.5 }]);
  });

  it("ends an activity whose begin was still on its way when its answer comes", async () => {
    const t = tracker();
    const handle = t.made.begin({ label: "Brief" });
    handle.end();
    expect(t.of("end")).toHaveLength(0);
    t.sent[0]?.resolve({ id: "bg_9" });
    await settle();
    expect(t.of("end").map((s) => s.params)).toEqual([{ id: "bg_9" }]);
    handle.update({ progress: 1 });
    expect(t.of("update")).toHaveLength(0);
  });

  it("merges changes that come faster than the gap, the latest winning, and clears with null", async () => {
    const t = tracker();
    const handle = t.made.begin({ label: "Downloading", detail: "0 MB" });
    t.sent[0]?.resolve({ id: "bg_1" });
    await settle();
    handle.update({ progress: 0.1 });
    expect(t.of("update")).toHaveLength(1);
    handle.update({ progress: 0.2 });
    handle.update({ progress: 0.3, detail: null });
    // One is on its way: the others wait for its answer, then for the gap.
    expect(t.of("update")).toHaveLength(1);
    t.of("update")[0]?.resolve({});
    await settle();
    expect(t.of("update")).toHaveLength(1);
    t.clock.advance(UPDATE_GAP_MS - 1);
    expect(t.of("update")).toHaveLength(1);
    t.clock.advance(1);
    expect(t.of("update")[1]?.params).toEqual({ id: "bg_1", progress: 0.3, detail: null });
  });

  it("an end drops the change that waited for the gap", async () => {
    const t = tracker();
    const handle = t.made.begin({ label: "Downloading" });
    t.sent[0]?.resolve({ id: "bg_1" });
    await settle();
    handle.update({ progress: 0.1 });
    t.of("update")[0]?.resolve({});
    await settle();
    handle.update({ progress: 0.2 });
    expect(t.clock.waiting()).toBe(1);
    handle.end();
    expect(t.clock.waiting()).toBe(0);
    t.clock.advance(UPDATE_GAP_MS);
    expect(t.of("update")).toHaveLength(1);
  });

  it("a failed update is dropped and the next one goes", async () => {
    const t = tracker();
    const handle = t.made.begin({ label: "Indexing" });
    t.sent[0]?.resolve({ id: "bg_1" });
    await settle();
    handle.update({ label: "" });
    handle.update({ label: "Indexing the wiki" });
    t.of("update")[0]?.reject(new RpcFailure({ code: codes.invalidParams, message: "a background activity needs a label" }));
    await settle();
    t.clock.advance(UPDATE_GAP_MS);
    expect(t.of("update")[1]?.params).toEqual({ id: "bg_1", label: "Indexing the wiki" });
    expect(t.of("begin")).toHaveLength(1);
  });
});

describe("a declaration the server does not take", () => {
  it("shows nothing and breaks nothing: no update, no end", async () => {
    const t = tracker();
    const handle = t.made.begin({ label: "One too many" });
    t.sent[0]?.reject(new RpcFailure({ code: codes.conflict, message: "too many background activities at once" }));
    await settle();
    handle.update({ progress: 0.5 });
    handle.end();
    expect(t.sent).toHaveLength(1);
  });

  it("is silent when a port throws, answers nothing, or answers no id", async () => {
    const broken: BackgroundPorts = {
      begin: () => { throw new Error("no socket"); },
      update: () => undefined as unknown as Promise<unknown>,
      end: () => { throw new Error("no socket"); },
    };
    const made = new BackgroundTracker(broken);
    const handle = made.begin({ label: "Unlucky" });
    handle.update({ progress: 0.5 });
    handle.end();
    const odd = fakePorts();
    const other = new BackgroundTracker(odd.ports).begin({ label: "Odd" });
    odd.sent[0]?.resolve({});
    await settle();
    other.end();
    expect(odd.of("end")).toHaveLength(0);
  });

  it("an update that throws is dropped like one refused, and a refused end stays quiet", async () => {
    const p = fakePorts();
    const clock = fakeClock();
    let breaks = true;
    const ports: BackgroundPorts = {
      ...p.ports,
      update: (params) => {
        if (!breaks) return p.ports.update(params);
        breaks = false;
        throw new Error("no socket");
      },
    };
    const handle = new BackgroundTracker(ports, clock.deps).begin({ label: "Syncing" });
    p.sent[0]?.resolve({ id: "bg_1" });
    await settle();
    handle.update({ progress: 0.1 });
    handle.update({ progress: 0.2 });
    await settle();
    clock.advance(UPDATE_GAP_MS);
    // The throw was taken as an answer: the next change waited for the gap, then went.
    expect(p.of("update").map((s) => s.params)).toEqual([{ id: "bg_1", progress: 0.2 }]);
    handle.end();
    p.of("end")[0]?.reject(new RpcFailure({ code: codes.disconnected, message: "Not connected" }));
    await settle();
    // A rejection left unhandled would fail the run.
    expect(p.of("end").map((s) => s.params)).toEqual([{ id: "bg_1" }]);
  });
});

describe("track", () => {
  it("declares the work while it runs and passes its result on", async () => {
    const t = tracker();
    let finish: (value: number) => void = () => undefined;
    const result = t.made.track({ label: "Detecting", workspace: "dev" }, () => new Promise<number>((resolve) => { finish = resolve; }));
    expect(t.of("begin")[0]?.params).toEqual({ label: "Detecting", workspace: "dev" });
    t.sent[0]?.resolve({ id: "bg_1" });
    await settle();
    expect(t.of("end")).toHaveLength(0);
    finish(7);
    await expect(result).resolves.toBe(7);
    expect(t.of("end").map((s) => s.params)).toEqual([{ id: "bg_1" }]);
  });

  it("ends it when the work fails, and passes the error on untouched", async () => {
    const t = tracker();
    const error = new Error("refused");
    const result = t.made.track({ label: "Installing" }, (handle) => {
      handle.update({ detail: "step 1" });
      return Promise.reject(error);
    });
    t.sent[0]?.resolve({ id: "bg_2" });
    await expect(result).rejects.toBe(error);
    await settle();
    expect(t.of("end").map((s) => s.params)).toEqual([{ id: "bg_2" }]);
    expect(t.made.running).toBe(0);
  });

  it("the work runs all the same when the begin is refused", async () => {
    const t = tracker();
    const result = t.made.track({ label: "Detecting" }, () => "done");
    t.sent[0]?.reject(new RpcFailure({ code: codes.disconnected, message: "Not connected" }));
    await expect(result).resolves.toBe("done");
    expect(t.of("end")).toHaveLength(0);
  });
});

describe("a new connection", () => {
  it("declares again what still runs, as it stands, with what is left of its estimate", async () => {
    const t = tracker();
    const handle = t.made.begin({ label: "Downloading", estimate: { remainingMs: 60_000 }, progress: 0 });
    const done = t.made.begin({ label: "Done before" });
    t.sent[0]?.resolve({ id: "bg_1" });
    t.sent[1]?.resolve({ id: "bg_2" });
    await settle();
    done.end();
    handle.update({ progress: 0.5, detail: "46 of 92 MB" });
    t.clock.advance(20_000);
    t.made.redeclare();
    expect(t.of("begin")).toHaveLength(3);
    expect(t.of("begin")[2]?.params).toEqual({ label: "Downloading", detail: "46 of 92 MB", progress: 0.5, estimate: { remainingMs: 40_000 } });
    t.of("begin")[2]?.resolve({ id: "bg_7" });
    await settle();
    handle.end();
    expect(t.of("end").at(-1)?.params).toEqual({ id: "bg_7" });
  });

  it("declares what a lost connection refused, and ends the answer of a begin it overtook", async () => {
    const t = tracker();
    const handle = t.made.begin({ label: "Early", estimate: { endAt: 99_000 } });
    t.made.redeclare();
    expect(t.of("begin")[1]?.params).toEqual({ label: "Early", estimate: { endAt: 99_000 } });
    // The first begin's late answer is not this activity any more.
    t.of("begin")[0]?.resolve({ id: "bg_old" });
    await settle();
    expect(t.of("end").map((s) => s.params)).toEqual([{ id: "bg_old" }]);
    t.of("begin")[1]?.resolve({ id: "bg_new" });
    await settle();
    handle.update({ estimate: null });
    expect(t.of("update")[0]?.params).toEqual({ id: "bg_new", estimate: null });
  });

  it("an update the server no longer knows declares the activity again", async () => {
    const t = tracker();
    const handle = t.made.begin({ label: "Downloading" });
    t.sent[0]?.resolve({ id: "bg_1" });
    await settle();
    handle.update({ progress: 0.4, estimate: { remainingMs: 5_000 } });
    expect(t.of("update")[0]?.params).toEqual({ id: "bg_1", progress: 0.4, estimate: { remainingMs: 5_000 } });
    t.of("update")[0]?.reject(new RpcFailure({ code: codes.notFound, message: "no such background activity" }));
    await settle();
    expect(t.of("begin")[1]?.params).toEqual({ label: "Downloading", progress: 0.4, estimate: { remainingMs: 5_000 } });
  });
});

describe("a port's rejection is handled", () => {
  it("takes a begin, an update and an end that reject as refusals, never unhandled", async () => {
    // A rejection nobody handled would fail the whole run (vitest reports it), so reaching the end proves they were.
    const refuse = () => Promise.reject(new RpcFailure({ code: codes.disconnected, message: "Not connected" }));
    const rejecting: BackgroundPorts = { begin: refuse, update: refuse, end: refuse };
    const made = new BackgroundTracker(rejecting);
    const refused = made.begin({ label: "Refused" });
    refused.update({ progress: 0.5 });
    refused.end();
    const p = fakePorts();
    const okBegin: BackgroundPorts = { begin: (params) => p.ports.begin(params), update: refuse, end: refuse };
    const accepted = new BackgroundTracker(okBegin).begin({ label: "Accepted" });
    p.sent[0]?.resolve({ id: "bg_1" });
    await settle();
    accepted.update({ progress: 0.2 });
    await settle();
    accepted.end();
    await settle();
    expect(made.running).toBe(0);
  });
});
