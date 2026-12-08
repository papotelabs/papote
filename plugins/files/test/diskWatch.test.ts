// The look at the disk that stands in for a watcher (views/diskWatch.ts): a change of the version
// of the file shown asks one rebase; the editor's own versions and a failed look do not.

import { describe, expect, it } from "vitest";
import { DiskWatch, KNOWN_MAX, POLL_MS, SAFETY_MS } from "../views/diskWatch.ts";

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

/** The same, with Papote's watch on the file: `fire` is the server telling a change. */
function pushRig(options: { refuse?: boolean } = {}) {
  const disk = new Map<string, string>();
  const changed: string[] = [];
  const timers: { fn: () => void; ms: number; live: boolean }[] = [];
  const watches: { path: string; fire: () => void; stopped: boolean }[] = [];
  const watch = new DiskWatch({
    version: (path) => Promise.resolve(disk.has(path) ? { version: disk.get(path) } : { gone: true }),
    changed: (path) => changed.push(path),
    watchFiles: (path, onChange) => {
      if (options.refuse) return Promise.reject(new Error("outside the granted folders"));
      const w = { path, fire: onChange, stopped: false };
      watches.push(w);
      return Promise.resolve({ stop: () => { w.stopped = true; return Promise.resolve(); } });
    },
    schedule: (fn, ms) => {
      const t = { fn, ms, live: true };
      timers.push(t);
      return t;
    },
    cancel: (t) => { (t as { live: boolean }).live = false; },
  });
  const settle = async () => { for (let i = 0; i < 8; i++) await Promise.resolve(); };
  const live = () => timers.filter((t) => t.live).map((t) => t.ms);
  return { disk, changed, watch, watches, settle, live };
}

describe("check (the Refresh button)", () => {
  it("looks at once and says whether the file shown changed, rebasing only when it did", async () => {
    const r = pushRig();
    r.disk.set("a.txt", "v1");
    r.watch.watch("a.txt");
    await r.settle();
    r.watch.seen("a.txt", "v1");
    expect(await r.watch.check("a.txt")).toBe(false);
    expect(r.changed).toEqual([]);
    r.disk.set("a.txt", "v2");
    expect(await r.watch.check("a.txt")).toBe(true);
    expect(r.changed).toEqual(["a.txt"]);
    expect(await r.watch.check("a.txt")).toBe(false);
    expect(await r.watch.check("other.txt")).toBe(false);
  });
});

describe("the disk watch under Papote's watch", () => {
  it("looks quickly until the watch is up, then only as a net, and a change looks at once", async () => {
    const r = pushRig();
    r.disk.set("a.txt", "v1");
    r.watch.watch("a.txt");
    expect(r.live()).toEqual([POLL_MS]);
    await r.settle();
    expect(r.watches.map((w) => w.path)).toEqual(["a.txt"]);
    expect(r.live()).toEqual([SAFETY_MS]);
    r.watch.seen("a.txt", "v1");
    r.disk.set("a.txt", "v2");
    r.watches[0]?.fire();
    await r.settle();
    expect(r.changed).toEqual(["a.txt"]);
  });

  it("stops the watch of the file left, and watches the next", async () => {
    const r = pushRig();
    r.watch.watch("a.txt");
    await r.settle();
    r.watch.watch("b.txt");
    expect(r.watches[0]?.stopped).toBe(true);
    expect(r.live()).toEqual([POLL_MS]);
    await r.settle();
    expect(r.watches.map((w) => w.path)).toEqual(["a.txt", "b.txt"]);
    r.watch.watch(null);
    expect(r.watches[1]?.stopped).toBe(true);
  });

  it("stops a watch that came up after the file was left", async () => {
    const r = pushRig();
    r.watch.watch("a.txt");
    r.watch.watch("b.txt");
    await r.settle();
    expect(r.watches.map((w) => [w.path, w.stopped])).toEqual([["a.txt", true], ["b.txt", false]]);
  });

  it("keeps the quick look when the watch is refused", async () => {
    const r = pushRig({ refuse: true });
    r.disk.set("a.txt", "v1");
    r.watch.watch("a.txt");
    await r.settle();
    expect(r.live()).toEqual([POLL_MS]);
  });
});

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

describe("the versions kept", () => {
  it("keeps the most recently seen files only, never more than KNOWN_MAX", async () => {
    const r = rig();
    for (let i = 0; i < KNOWN_MAX * 3; i++) r.watch.seen(`f${String(i)}.txt`, "v1");
    expect(r.watch.knownCount).toBe(KNOWN_MAX);
    // The newest is still known: a change of it asks a rebase.
    const last = `f${String(KNOWN_MAX * 3 - 1)}.txt`;
    r.disk.set(last, "v2");
    r.watch.watch(last);
    await r.tick();
    expect(r.changed).toEqual([last]);
  });
});
