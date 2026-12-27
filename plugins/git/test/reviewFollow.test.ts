// The Review screen's address under the shell's limits (views/reviewAddress.ts, views/reviewDiff.ts):
// the shell drops a view's navigations above 10 a second without a word, so a write must never
// hide a later link to the same file; and once the tab left the screen, no late answer may write
// its address and bring the person back.

import { afterEach, describe, expect, it, vi } from "vitest";
import type { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, preload } from "./fakeShell.ts";
import { BRANCHES, NO_MODS, QUERY, act, fileCalls, range, reviewOf, rowOf, shown, startScreen, texts } from "./reviewScreenFixtures.ts";
import type { ReviewTarget } from "../views/reviewModel.ts";

await preload(() => import("../views/tab.ts"));

const FLAT = [rowOf("a.ts"), rowOf("b.ts"), rowOf("c.ts")];
const opens = (b: FakeBackend): number => b.reviewCalls.filter((c) => c.handler === "review.open").length;
/** The files the screen wrote into the address, in order. */
const written = (s: FakeShell): string[] => s.sent("navigate").map((m) => ((m as { path?: string[] }).path ?? []).join("/"));

/** The shell tells the tab an address: its own write coming back, or a link the person followed. */
async function at(s: FakeShell, path: string[], query: Record<string, string> = QUERY): Promise<void> {
  s.context(path, query);
  await s.settle();
  expect(s.refused).toEqual([]);
  await range(s);
}

async function select(s: FakeShell, path: string): Promise<void> {
  await act(s, s.one("ui-tree"), "select", { key: `file:unstaged:${path}`, via: "click" });
}

/** An answer a test holds until it calls `release`; `answered` once it went. */
function held(): { wait: () => Promise<void>; release: () => void; answered: () => boolean } {
  let release: () => void = () => undefined;
  let done = false;
  const gate = new Promise<void>((resolve) => { release = resolve; });
  return { wait: async () => { await gate; done = true; }, release: () => release(), answered: () => done };
}

afterEach(() => { vi.useRealTimers(); });

describe("the Review screen's writes of its address", () => {
  it("go one at a time, and nothing is read for them when they come back late", async () => {
    const { shell: s, backend: b } = await startScreen(FLAT);
    await at(s, ["a.ts"]);
    await select(s, "b.ts");
    await select(s, "c.ts");
    // b.ts is under way: c.ts waits for it, so the shell never has two to drop one of.
    expect(written(s)).toEqual(["a.ts", "b.ts"]);
    await at(s, ["b.ts"]);
    expect([shown(s), written(s)]).toEqual(["c.ts", ["a.ts", "b.ts", "c.ts"]]);
    await at(s, ["c.ts"]);
    expect([shown(s), opens(b), fileCalls(b).map((c) => c.path)]).toEqual(["c.ts", 1, ["a.ts", "b.ts", "c.ts"]]);
    expect(written(s)).toHaveLength(3);
  });

  it("do not hide a link to a file whose write the shell dropped", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    const { LOST_MS } = await import("../views/reviewAddress.ts");
    const { shell: s, backend: b } = await startScreen(FLAT);
    await at(s, ["a.ts"]);
    // The shell drops the write of b.ts: it tells nothing back. The person moves on to c.ts.
    await select(s, "b.ts");
    await select(s, "c.ts");
    vi.setSystemTime(Date.now() + LOST_MS);
    // A card's See diff on b.ts: the address says b.ts, so the screen shows b.ts.
    await at(s, ["b.ts"]);
    expect([shown(s), opens(b)]).toEqual(["b.ts", 2]);
    // The address is not left behind either: the next file shown is written, and read once.
    await select(s, "c.ts");
    expect(written(s)).toEqual(["a.ts", "b.ts", "c.ts"]);
    await at(s, ["c.ts"]);
    expect([shown(s), opens(b)]).toEqual(["c.ts", 2]);
  });

  it("stay under the shell's limit, the latest file written once a second has passed", async () => {
    vi.useFakeTimers();
    const s = new FakeShell();
    s.install();
    vi.resetModules();
    const { FollowedAddress, MOST } = await import("../views/reviewAddress.ts");
    const address = new FollowedAddress();
    const target: ReviewTarget = { source: { kind: "branches", base: "main", head: "feature/x" }, folder: null };
    /** The screen shows a file; the shell tells back the address it was sent, if it was sent one. */
    const show = (name: string): void => {
      const before = written(s).length;
      address.want(target, name);
      if (written(s).length > before) expect(address.told(true, name, name)).toBe(true);
    };
    for (let n = 0; n < MOST + 3; n += 1) show(`f${n}.ts`);
    expect(written(s)).toEqual(Array.from({ length: MOST }, (_, n) => `f${n}.ts`));
    vi.advanceTimersByTime(999);
    expect(written(s)).toHaveLength(MOST);
    vi.advanceTimersByTime(1);
    expect(written(s).slice(MOST)).toEqual([`f${MOST + 2}.ts`]);
    expect(address.told(true, `f${MOST + 2}.ts`, `f${MOST + 2}.ts`)).toBe(true);
    // The screen left meanwhile: what waited is not written.
    for (let n = 0; n < MOST; n += 1) show(`g${n}.ts`);
    const sent = written(s).length;
    address.forget();
    vi.advanceTimersByTime(5_000);
    expect(written(s)).toHaveLength(sent);
    // An address of another review is always read.
    expect(address.told(false, "g0.ts", "g0.ts")).toBe(false);
  });
});

describe("the Review screen once the tab left it", () => {
  it("writes no address for a review that answers late", async () => {
    const open = held();
    let hold = false;
    const handler = async (): Promise<unknown> => {
      if (hold) await open.wait();
      return reviewOf(BRANCHES, FLAT.map((f) => ({ ...f })));
    };
    const { shell: s } = await startScreen(FLAT, { handlers: { "review.open": handler } });
    await at(s, ["a.ts"]);
    hold = true;
    s.holdCalls();
    // A link to the review's list is being read (the screen will write the file it opens on) when the person leaves for the overview.
    s.context([], QUERY);
    await s.settle();
    s.context([], {});
    await s.settle();
    open.release();
    await vi.waitFor(() => expect(open.answered()).toBe(true));
    await s.settle();
    expect(written(s)).toEqual(["a.ts"]);
    expect(s.all("ui-tree")).toEqual([]);
  });

  it("writes no address for the last file's mark that answers late, and shows the mark on return", async () => {
    const mark = held();
    let backend: FakeBackend | null = null;
    const handler = async (args: Record<string, unknown>): Promise<unknown> => {
      await mark.wait();
      return backend?.handlers()["review.mark"]?.(args);
    };
    const started = await startScreen([rowOf("a.ts", "reviewed"), rowOf("b.ts")], { handlers: { "review.mark": handler } });
    const s = started.shell;
    backend = started.backend;
    await at(s, ["b.ts"]);
    s.holdCalls();
    // The last file is marked, and the person leaves for the overview before the backend answers.
    s.event(s.one("ui-tree"), "key", { name: "v", mods: NO_MODS });
    await s.settle();
    s.context([], {});
    await s.settle();
    mark.release();
    await vi.waitFor(() => expect(mark.answered()).toBe(true));
    await s.settle();
    // Every file is viewed now: the screen would write its list's address, were it still shown.
    expect(written(s)).toEqual(["b.ts"]);
    expect(s.all("ui-tree")).toEqual([]);
    // Back on the review: the backend kept the mark.
    await at(s, ["b.ts"]);
    await vi.waitFor(() => expect(texts(s)).toContain("2 / 2 viewed"));
    expect(shown(s)).toBe("b.ts");
  });
});
