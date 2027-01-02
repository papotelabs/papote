// The Git tab's Review page while no review is open (views/reviewPick.ts, reviewDiff.ts): what the
// pane is for and its keys, Continue on the newest started review (never a pull request's), counted
// here or by the pane, "counting" until then and said by its marks when it cannot be, passed over
// once counted all viewed, a read that failed said with Retry, and an earlier folder's late answer
// dropped.

import { describe, expect, it, vi } from "vitest";
import type { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, preload, type Handler, type Node } from "./fakeShell.ts";
import { PR_12, backend, review } from "./reviewPaneFixtures.ts";
import { initView } from "./worktreeFixtures.ts";

await preload(() => import("../views/tab.ts"));

const CONV = { kind: "branches", base: "main", head: "papote/fix-runner", uncommitted: true, folder: "fix-runner" };
const MAIN = { kind: "folder", base: "main" };
const PICK = { view: "review" };
const CONV_KEY = "branches:main...papote/fix-runner+uncommitted:fix-runner";
const begun = (source: unknown, key: string, at: number | null = 1_700_000_000): unknown => ({ key, source, viewed: 1, last: { path: "src/a.rs", at } });

let shell: FakeShell;

async function startTab(b: FakeBackend, extra: Record<string, Handler> = {}): Promise<void> {
  shell = new FakeShell({ ...b.handlers(), ...extra });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init([], "wide", PICK);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(n: Node, name: string): Promise<void> {
  shell.event(n, name);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const texts = (): string[] => shell.all("ui-text").map((n) => shell.textOf(n));
const opened = (b: FakeBackend): unknown[] => b.reviewCalls.filter((c) => c.handler === "review.open").map((c) => c.source);
const shares = (b: FakeBackend): unknown[] => b.reviewCalls.filter((c) => c.handler === "review.share");

describe("the tab while no review is open", () => {
  it("says what the Review pane is for, with its keys, and offers nothing to continue when no review was begun", async () => {
    await startTab(backend());
    expect(shell.one("ui-empty").props).toMatchObject({ title: "Pick what to review", icon: "file-check" });
    expect(String(shell.one("ui-empty").props.text)).toContain("nothing is written to GitHub");
    expect(texts()).toContain("↑ ↓ move in the list · Enter open · / filter");
    expect(shell.all("ui-card")).toEqual([]);
    expect(shell.all("ui-button").map((n) => shell.textOf(n))).not.toContain("Continue");
  });

  it("offers to continue the newest review begun, never a pull request's, then passes over one the pane counted all viewed", async () => {
    const b = backend();
    b.started = { state: "ok", more: false, reviews: [begun(PR_12, "pr:12"), begun(MAIN, "folder::main"), begun(CONV, CONV_KEY)] };
    await startTab(b);
    // Only the review offered is opened here, for its count: never a pull request's, so GitHub is never asked.
    expect(opened(b)).toEqual([MAIN]);
    expect(shares(b)).toEqual([{ handler: "review.share", kind: "askStarted", review: {} }]);
    expect(shell.textOf(shell.one("ui-card"))).toContain("main ← Uncommitted changes (main checkout): 1 of 3 files viewed.");
    shell.viewEvent("review.shared", { kind: "started", review: {}, filled: { "folder::main": { total: 3, viewed: 3, edited: 0, editedPath: null }, [CONV_KEY]: { total: 3, viewed: 1, edited: 1, editedPath: "src/b.rs" } } });
    await shell.settle();
    const card = shell.one("ui-card");
    expect(card.props.title).toBe("Continue the review already started");
    const said = shell.textOf(card);
    expect(said).toContain("Fix the runner: 1 of 3 files viewed.");
    expect(said).toContain("b.rs was edited since it was viewed.");
    expect(said).toContain("Left on src/a.rs, ");
    await act(shell.byText("ui-button", "Continue"), "press");
    const to = String((shell.sent("navigate").at(-1) as { route?: unknown }).route);
    for (const part of ["view=review", "kind=branches", "folder=fix-runner", "uncommitted=1", "pane=git%3Areview"]) expect(to).toContain(part);
  });

  it("names a review by its pair when it is no conversation's, says no time when the mark kept none, and its marks when it could not be counted", async () => {
    const b = backend();
    b.started = { state: "ok", more: false, reviews: [begun(MAIN, "folder::main", null)] };
    await startTab(b, { "review.open": () => { throw new Error("timed out"); } });
    const said = shell.textOf(shell.one("ui-card"));
    expect(said).toContain("main ← Uncommitted changes (main checkout): 1 file marked viewed.");
    expect(said).toContain("Left on src/a.rs.");
    expect(said).not.toContain("edited since");
  });

  it("says it is counting the files viewed until the count is in, never the marks' count first", async () => {
    const b = backend();
    b.started = { state: "ok", more: false, reviews: [begun(MAIN, "folder::main")] };
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => { release = resolve; });
    const open = b.handlers()["review.open"]!;
    shell = new FakeShell({ ...b.handlers(), "review.open": async (args) => { await gate; return open(args); } });
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.holdCalls();
    shell.init([], "wide", PICK);
    await vi.waitFor(() => expect(shell.all("ui-card")).toHaveLength(1));
    // The marks count a file edited since it was viewed: no number until the count is in.
    expect(shell.textOf(shell.one("ui-card"))).toContain("main ← Uncommitted changes (main checkout): counting the files viewed…");
    expect(shell.textOf(shell.one("ui-card"))).not.toContain("1 file");
    release();
    await vi.waitFor(() => expect(shell.textOf(shell.one("ui-card"))).toContain("1 of 3 files viewed."));
  });

  it("says the reviews begun could not be read, with Retry, rather than nothing", async () => {
    const b = backend();
    b.reviews.set(JSON.stringify(CONV), review(CONV));
    let fail = true;
    await startTab(b, { "review.started": () => { if (fail) throw new Error("timed out"); return { state: "ok", more: false, reviews: [begun(CONV, "k")] }; } });
    expect(texts()).toContain("Started reviews not loaded");
    expect(shell.all("ui-card")).toEqual([]);
    fail = false;
    await act(shell.byText("ui-button", "Retry"), "press");
    expect(texts()).not.toContain("Started reviews not loaded");
    expect(shell.all("ui-card")).toHaveLength(1);
  });

  it("offers nothing once the pane counted every review begun all viewed", async () => {
    const b = backend();
    b.started = { state: "ok", more: false, reviews: [begun(MAIN, "folder::main")] };
    await startTab(b);
    expect(shell.all("ui-card")).toHaveLength(1);
    shell.viewEvent("review.shared", { kind: "started", review: {}, filled: { "folder::main": { total: 2, viewed: 2, edited: 0, editedPath: null } } });
    await shell.settle();
    expect(shell.all("ui-card")).toEqual([]);
  });
});

describe("another folder looked at from the tab", () => {
  it("drops what the earlier folder answered, late", async () => {
    const b = backend();
    b.reviews.set(JSON.stringify(CONV), review(CONV));
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => { release = resolve; });
    let calls = 0;
    let lateDone = false;
    shell = new FakeShell({
      ...b.handlers(),
      "review.started": async () => {
        calls += 1;
        if (calls > 1) return { state: "ok", more: false, reviews: [] };
        await gate;
        lateDone = true;
        return { state: "ok", more: false, reviews: [begun(CONV, "k")] };
      },
    });
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.holdCalls();
    shell.init([], "wide", PICK);
    await vi.waitFor(() => expect(calls).toBe(1));
    initView(shell, "shell.tab", { tab: "git", path: [], query: PICK }, "fix-runner", "wide");
    await vi.waitFor(() => expect(calls).toBe(2));
    release();
    await vi.waitFor(() => expect(lateDone).toBe(true));
    await vi.waitFor(async () => {
      await shell.settle();
      expect(shell.all("ui-empty", { title: "Pick what to review" })).toHaveLength(1);
    });
    expect(shell.all("ui-card")).toEqual([]);
    expect(opened(b)).toEqual([]);
  });
});
