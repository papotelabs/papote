// What the Monitor tab keeps past a tab switch (its worker is stopped) and a restart (shared/kept.ts):
// the Memory chart's kinds hidden through the legend and its scale, and the Processes tree's
// collapsed parents. Each test leaves the tab and starts a new one on the same kept values.

import { afterEach, describe, expect, it, vi } from "vitest";
import "./loadTab.ts";
import type { Point } from "../views/shared/answers.ts";
import { readKinds, readPids } from "../views/shared/kept.ts";
import { FakeShell, type Handler } from "./fakeShell.ts";
import { AT, backend } from "./fixtures.ts";

const MB = 1024 ** 2;
const GB = 1024 ** 3;
const pt = (t: number, rss: number): Point => [t, 0, rss, 0, rss];

let shell: FakeShell | null = null;

function handlers(): Record<string, Handler> {
  const kinds = { server: [pt(AT - 300, 180 * MB), pt(AT, 182 * MB)], lsp: [pt(AT - 300, GB), pt(AT, 1.24 * GB)] };
  return backend({ history: (args) => ({ range: String(args.range ?? "10m"), total: [], kinds }) });
}

async function stop(): Promise<Map<string, unknown>> {
  if (!shell) return new Map();
  shell.post({ t: "dispose" });
  await shell.settle();
  const kept = new Map(shell.kept);
  shell = null;
  return kept;
}

/** Opens the tab at `path` on `kept`. */
async function open(path: string[], kept = new Map<string, unknown>()): Promise<FakeShell> {
  await stop();
  const s = new FakeShell(handlers());
  for (const [k, v] of kept) s.kept.set(k, v);
  shell = s;
  s.install();
  vi.resetModules();
  await import("../views/tab.ts");
  s.init(path, {}, "wide");
  await s.settle();
  expect(s.refused).toEqual([]);
  return s;
}

afterEach(async () => {
  await stop();
});

describe("the Memory chart", () => {
  it("comes back with its kinds hidden and its scale, after a restart", async () => {
    let s = await open(["memory"]);
    s.event(s.one("ui-chip", { label: "Language servers" }), "press");
    await s.settle();
    s.event(s.one("ui-segmented", { label: "Scale" }), "change", { value: "alert" });
    await s.settle();
    expect([s.kept.get("memory.hidden"), s.kept.get("memory.toAlert")]).toEqual([["lsp"], true]);
    s = await open(["memory"], await stop());
    expect(s.one("ui-chip", { label: "Language servers" }).props.selected).toBe(false);
    expect(s.one("ui-segmented", { label: "Scale" }).props.value).toBe("alert");
    expect(s.text()).toMatch(/Peak 182 MB · /);
  });
});

describe("the Processes tree", () => {
  it("comes back with its parents collapsed", async () => {
    let s = await open(["processes"]);
    const rows = () => s.all("ui-table-row").length;
    const before = rows();
    s.event(s.one("ui-table"), "toggle", { key: "18244" });
    await s.settle();
    const folded = rows();
    expect(folded).toBeLessThan(before);
    expect(s.kept.get("processes.collapsed")).toEqual([18244]);
    s = await open(["processes"], await stop());
    expect(rows()).toBe(folded);
  });
});

describe("what is read back", () => {
  it("takes kinds and process ids, and nothing else", () => {
    expect(readKinds(["lsp", "lsp", "agent"])).toEqual(["lsp", "agent"]);
    expect(readKinds(["gpu"])).toBeUndefined();
    expect(readPids([1, 2])).toEqual([1, 2]);
    expect(readPids([-1])).toBeUndefined();
    expect(readPids(Array.from({ length: 101 }, (_, i) => i))).toBeUndefined();
  });
});
