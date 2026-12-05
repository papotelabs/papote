// The look at the disk that stands in for a watcher (views/diskWatch.ts): a change of the version
// of the file shown asks one rebase; the editor's own versions and a failed look do not.

import { describe, expect, it } from "vitest";
import { DiskWatch, POLL_MS } from "../views/diskWatch.ts";

/** A watcher on fake timers and a fake disk. */
function rig() {
  const disk = new Map<string, string>();
  const changed: string[] = [];
  const timers: { fn: () => void; ms: number; live: boolean }[] = [];
  let failing = false;
  const watch = new DiskWatch({
    version: (path) => (failing ? Promise.reject(new Error("down")) : Promise.resolve(disk.has(path) ? { version: disk.get(path) } : { gone: true })),
    changed: (path) => changed.push(path),
    schedule: (fn, ms) => {
      const t = { fn, ms, live: true };
      timers.push(t);
      return t;
    },
    cancel: (t) => {
      (t as { live: boolean }).live = false;
    },
  });
  /** Runs the timers due, then lets the looks answer. */
  const tick = async () => {
    for (const t of timers.splice(0)) if (t.live) t.fn();
    for (let i = 0; i < 5; i++) await Promise.resolve();
  };
  return { disk, changed, timers, watch, tick, fail: (f: boolean) => (failing = f) };
}

describe("the disk watch", () => {
  it("asks a rebase once when the version moves from the one known", async () => {
    const r = rig();
    r.disk.set("a.txt", "v1");
    r.watch.watch("a.txt");
    expect(r.timers.map((t) => t.ms)).toEqual([POLL_MS]);
    r.watch.seen("a.txt", "v1");
    await r.tick();
    expect(r.changed).toEqual([]);
    r.disk.set("a.txt", "v2");
    await r.tick();
    expect(r.changed).toEqual(["a.txt"]);
    // The same version again is not a change.
    await r.tick();
    expect(r.changed).toEqual(["a.txt"]);
  });

  it("says nothing before the editor reported a version, nor for its own saves", async () => {
    const r = rig();
    r.disk.set("a.txt", "v1");
    r.watch.watch("a.txt");
    await r.tick();
    expect(r.changed).toEqual([]);
    r.watch.seen("a.txt", "v1");
    r.disk.set("a.txt", "v2");
    r.watch.seen("a.txt", "v2"); // the editor saved it
    await r.tick();
    expect(r.changed).toEqual([]);
  });

  it("looks at once when poked for the file shown, not for another", async () => {
    const r = rig();
    r.disk.set("a.txt", "v1");
    r.watch.watch("a.txt");
    r.watch.seen("a.txt", "v1");
    r.disk.set("a.txt", "v2");
    r.watch.poke("b.txt");
    for (let i = 0; i < 5; i++) await Promise.resolve();
    expect(r.changed).toEqual([]);
    r.watch.poke("a.txt");
    for (let i = 0; i < 5; i++) await Promise.resolve();
    expect(r.changed).toEqual(["a.txt"]);
  });

  it("drops the answer for a file no longer shown, and keeps looking after a failure", async () => {
    const r = rig();
    r.disk.set("a.txt", "v1");
    r.watch.watch("a.txt");
    r.watch.seen("a.txt", "v0");
    r.fail(true);
    await r.tick();
    expect(r.changed).toEqual([]);
    expect(r.timers).toHaveLength(1);
    r.fail(false);
    r.watch.watch("b.txt");
    await r.tick();
    expect(r.changed).toEqual([]);
    r.watch.watch(null);
    expect(r.timers.every((t) => !t.live)).toBe(true);
  });
});
