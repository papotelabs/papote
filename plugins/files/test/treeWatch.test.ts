// The Explorer's watch on its open folders (views/treeWatch.ts): the paths it asks, how it follows
// the folders, gathers a burst of changes, and goes on without "." or without a watch when refused.

import { describe, expect, it } from "vitest";
import { WATCH_MAX_PATHS } from "@papote/plugin/view";
import { DEBOUNCE_MS, TreeWatch } from "../views/treeWatch.ts";

function rig(refuse: (paths: string[]) => boolean = () => false) {
  const asked: string[][] = [];
  const told: string[][] = [];
  let fire: (changed: string[]) => void = () => {};
  const timers: { fn: () => void; ms: number; live: boolean }[] = [];
  const watch = new TreeWatch({
    watch: (paths, onChange) => {
      asked.push(paths);
      if (refuse(paths)) return Promise.reject(new Error("refused"));
      fire = onChange;
      return Promise.resolve({});
    },
    changed: (dirs) => told.push(dirs),
    schedule: (fn, ms) => {
      const t = { fn, ms, live: true };
      timers.push(t);
      return t;
    },
    cancel: (t) => { (t as { live: boolean }).live = false; },
  });
  const settle = async () => { for (let i = 0; i < 5; i++) await Promise.resolve(); };
  const run = () => { for (const t of timers.splice(0)) if (t.live) t.fn(); };
  return { watch, asked, told, fire: (c: string[]) => fire(c), timers, settle, run };
}

describe("TreeWatch", () => {
  it("asks for the workspace folder and the open folders, latest first, once per change of them", () => {
    const r = rig();
    r.watch.update([""]);
    r.watch.update([""]);
    r.watch.update(["", "a"]);
    r.watch.update(["", "a", "b"]);
    r.watch.update(["", "b"]);
    expect(r.asked).toEqual([["."], [".", "a"], [".", "b", "a"], [".", "b"]]);
  });

  it("keeps to the server's paths a watch, dropping the folders opened longest ago", () => {
    const r = rig();
    const many = Array.from({ length: 20 }, (_, i) => `d${String(i)}`);
    for (let i = 1; i <= many.length; i++) r.watch.update(["", ...many.slice(0, i)]);
    const last = r.asked.at(-1) ?? [];
    expect(last).toHaveLength(WATCH_MAX_PATHS);
    expect(last.slice(0, 3)).toEqual([".", "d19", "d18"]);
  });

  it("gathers a burst of changes and tells the folders once, '.' as the workspace folder", () => {
    const r = rig();
    r.watch.update(["", "src"]);
    r.fire(["src"]);
    r.fire(["."]);
    r.fire(["src/"]);
    expect(r.timers.map((t) => t.ms)).toEqual([DEBOUNCE_MS]);
    r.run();
    expect(r.told).toEqual([["src", ""]]);
    r.fire(["src"]);
    r.watch.stop();
    r.run();
    expect(r.told).toHaveLength(1);
  });

  it("goes on without the workspace folder when the server refuses '.', and without a watch when it refuses that too", async () => {
    const dotless = rig((paths) => paths.includes("."));
    dotless.watch.update(["", "src"]);
    await dotless.settle();
    expect(dotless.asked).toEqual([[".", "src"], ["src"]]);
    expect(dotless.watch.refused).toBe(false);

    const none = rig(() => true);
    none.watch.update(["", "src"]);
    await none.settle();
    none.watch.update(["", "src", "lib"]);
    expect(none.watch.refused).toBe(true);
    expect(none.asked).toEqual([[".", "src"], ["src"]]);
  });
});

describe("TreeWatch at another root", () => {
  it("asks again after a reset, even for the same folder names, and drops what it gathered", async () => {
    const r = rig();
    r.watch.update(["", "a"]);
    r.fire(["a"]);
    r.watch.reset();
    r.run();
    expect(r.told).toEqual([]);
    // The same names are other folders now: asked again.
    r.watch.update(["", "a"]);
    await r.settle();
    expect(r.asked).toEqual([
      [".", "a"],
      [".", "a"],
    ]);
  });
});
