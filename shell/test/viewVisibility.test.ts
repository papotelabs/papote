import { describe, expect, it } from "vitest";
import { HIDDEN_PING_MS, PING_MS, ViewRuntime } from "../src/plugins/runtime";
import { HIDDEN_AFTER_MS, createShownGate } from "../src/ui/plugins/viewShown";
import { FakeWorker } from "./fakes";

function setup() {
  const worker = new FakeWorker();
  let now = 0;
  let tick: (() => void) | null = null;
  const rt = new ViewRuntime(
    {
      load: () => Promise.resolve("// view"),
      spawn: () => worker,
      call: () => Promise.resolve(null),
      setTimer: (fn) => { tick = fn; return 1; },
      clearTimer: () => { tick = null; },
      later: () => undefined,
      now: () => now,
    },
    { slot: "dashboard.panel", context: {} },
  );
  return { rt, worker, advance(ms: number) { now += ms; tick?.(); } };
}

describe("hidden and visible", () => {
  it("tells a running view each change once", async () => {
    const t = setup();
    await t.rt.start();
    t.worker.posted = [];
    t.rt.setVisible(false);
    t.rt.setVisible(false);
    t.rt.setVisible(true);
    expect(t.worker.posted).toEqual([{ t: "hidden" }, { t: "visible" }, { t: "focus" }]);
  });

  it("tells focus to a running, shown view when the window is back in front", async () => {
    const t = setup();
    await t.rt.start();
    t.worker.posted = [];
    t.rt.focus();
    expect(t.worker.posted).toEqual([{ t: "focus" }]);
  });

  it("tells focus to no hidden view, and none before it runs", async () => {
    const t = setup();
    t.rt.focus();
    await t.rt.start();
    t.worker.posted = [];
    t.rt.setVisible(false);
    t.worker.posted = [];
    t.rt.focus();
    expect(t.worker.posted).toEqual([]);
  });

  it("tells a view hidden before it started right after its init", async () => {
    const t = setup();
    t.rt.setVisible(false);
    expect(t.worker.posted).toEqual([]);
    await t.rt.start();
    expect(t.worker.kinds()).toEqual(["init", "hidden"]);
  });

  it("still applies what a hidden view sends", async () => {
    const t = setup();
    await t.rt.start();
    t.rt.setVisible(false);
    t.worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node: { id: "a", kind: "text", data: "hi" } }] });
    expect(t.rt.tree.rootChildren).toEqual(["a"]);
  });

  it("pings a hidden view every 30 s, and stops it when one of those goes unanswered", async () => {
    const t = setup();
    await t.rt.start();
    t.rt.setVisible(false);
    t.worker.posted = [];
    for (let ms = 0; ms < HIDDEN_PING_MS; ms += PING_MS) t.advance(PING_MS);
    expect(t.worker.kinds()).toEqual(["ping"]);
    t.worker.emit({ t: "pong" });
    // Silent 30 s more: no ping is due before then, so it is not stopped.
    for (let ms = PING_MS; ms < HIDDEN_PING_MS; ms += PING_MS) t.advance(PING_MS);
    expect(t.rt.state().kind).toBe("running");
    t.advance(PING_MS);
    expect(t.worker.kinds()).toEqual(["ping", "ping"]);
    t.advance(PING_MS);
    t.advance(PING_MS);
    expect(t.rt.state().kind).toBe("running");
    t.advance(PING_MS);
    expect(t.rt.state()).toEqual({ kind: "failed", reason: "The view stopped answering for 10 s." });
  });

  it("gives a view shown again a fresh 10 s, then pings it every 5 s", async () => {
    const t = setup();
    await t.rt.start();
    t.rt.setVisible(false);
    t.advance(PING_MS);
    t.worker.emit({ t: "pong" });
    for (let i = 0; i < 4; i += 1) t.advance(PING_MS);
    t.rt.setVisible(true);
    t.worker.posted = [];
    t.advance(PING_MS);
    expect(t.rt.state().kind).toBe("running");
    expect(t.worker.kinds()).toEqual(["ping"]);
  });
});

describe("the shown gate", () => {
  function gate() {
    const told: boolean[] = [];
    let pending: (() => void) | null = null;
    const g = createShownGate((shown) => { told.push(shown); }, {
      later: (fn, ms) => { expect(ms).toBe(HIDDEN_AFTER_MS); pending = fn; return 1; },
      cancel: () => { pending = null; },
    });
    return { g, told, fire: () => { const fn = pending; pending = null; fn?.(); } };
  }

  it("tells hidden only once it has lasted, and shown at once", () => {
    const t = gate();
    t.g.update(false);
    expect(t.told).toEqual([]);
    t.fire();
    expect(t.told).toEqual([false]);
    t.g.update(true);
    expect(t.told).toEqual([false, true]);
  });

  it("tells nothing for a view that left sight briefly, or was shown all along", () => {
    const t = gate();
    t.g.update(true);
    t.g.update(false);
    t.g.update(true);
    t.fire();
    expect(t.told).toEqual([]);
  });
});
