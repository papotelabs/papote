// The bell's toasts in the toast list: at most three, the oldest pushed out; one per entry; a
// timed one goes after its time, which stops under the pointer and while Papote is not in front.

import type { NotificationParams } from "@bindings/NotificationParams";
import { describe, expect, it } from "vitest";
import { createToastList, type ToastTimers } from "../src/state/toastList";

function fakeTimers() {
  let now = 0;
  let next = 1;
  const pending = new Map<number, { at: number; fn: () => void }>();
  const timers: ToastTimers = {
    set: (fn, ms) => { const id = next++; pending.set(id, { at: now + ms, fn }); return id; },
    clear: (handle) => { pending.delete(handle as number); },
    now: () => now,
  };
  const advance = (ms: number) => {
    now += ms;
    for (const [id, t] of [...pending]) if (t.at <= now) { pending.delete(id); t.fn(); }
  };
  return { timers, advance };
}

const entry = (id: string, kind: NotificationParams["kind"] = "needs-you"): NotificationParams => ({ id, kind, title: id, at: 0, read: false });
const shown = (list: ReturnType<typeof createToastList>) => list.list.map((t) => (t.kind === "bell" ? t.bell.entry.id : t.kind === "view" ? t.view.text : t.app.title));

describe("createToastList: the bell's toasts", () => {
  it("keeps at most three, a fourth pushing the oldest out, and one per entry", () => {
    const { timers } = fakeTimers();
    const list = createToastList(3, timers);
    for (const id of ["a", "b", "c", "d"]) list.pushBell(entry(id), null);
    expect(shown(list)).toEqual(["b", "c", "d"]);
    list.pushBell(entry("c"), null);
    expect(shown(list)).toEqual(["b", "c", "d"]);
    list.dismissEntry("c");
    expect(shown(list)).toEqual(["b", "d"]);
  });

  it("a timed toast goes after its time; the pointer stops it", () => {
    const { timers, advance } = fakeTimers();
    const list = createToastList(3, timers);
    const id = list.pushBell(entry("t", "turn-finished"), 6000);
    advance(4000);
    list.hold(id, true);
    expect(list.list[0]?.kind === "bell" && list.list[0].bell.paused).toBe(true);
    advance(10_000);
    expect(shown(list)).toEqual(["t"]);
    list.hold(id, false);
    advance(1999);
    expect(shown(list)).toEqual(["t"]);
    advance(1);
    expect(shown(list)).toEqual([]);
  });

  it("counts only while Papote is in front, under the pointer or not", () => {
    const { timers, advance } = fakeTimers();
    const list = createToastList(3, timers);
    list.setAway(true);
    const id = list.pushBell(entry("t", "turn-finished"), 6000);
    advance(60_000);
    expect(shown(list)).toEqual(["t"]);
    list.setAway(false);
    list.hold(id, true);
    advance(60_000);
    expect(shown(list)).toEqual(["t"]);
    list.setAway(true);
    list.hold(id, false);
    advance(60_000);
    expect(shown(list)).toEqual(["t"]);
    list.setAway(false);
    expect(list.list[0]?.kind === "bell" && list.list[0].bell.paused).toBe(false);
    advance(6000);
    expect(shown(list)).toEqual([]);
  });

  it("a toast that stays until closed has no timer, and views' toasts share the stack", () => {
    const { timers, advance } = fakeTimers();
    const list = createToastList(3, timers);
    list.pushBell(entry("n"), null);
    list.pushView({}, null, "Files", { text: "saved" }, null);
    advance(600_000);
    expect(shown(list)).toEqual(["n"]);
  });
});
