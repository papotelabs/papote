// A toast's Retry outlives the page and the folder it was told in (the shell keeps the toast on
// screen while the person moves). These tests press it after the person changed worktree, or while
// the next folder's read is still on its way: it must act on the folder where the action failed, or
// do nothing, and never leave the next folder's page loading for ever. Pressed at once in the same
// folder, it still does what it says.

import { describe, expect, it, vi } from "vitest";
import { FakeBackend, fileDiff, ok } from "./fakeBackend.ts";
import { FakeShell, preload, type Handler, type Node } from "./fakeShell.ts";
import { BRANCHES, QUERY as REVIEW, held, range, rowOf, reviewOf, sidesOf, startScreen } from "./reviewScreenFixtures.ts";
import { initView } from "./worktreeFixtures.ts";

await preload(() => import("../views/tab.ts"));

const WT = "fix-runner";
const MARKED = "one\n<<<<<<< ours\nfrom main\n=======\nfrom side\n>>>>>>> side\nthree\n";

let shell: FakeShell;

async function startTab(handlers: Record<string, Handler>, path: string[], query: Record<string, string>): Promise<void> {
  shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(path, "wide", query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The shell looks at the worktree `slug` (null: the main checkout), on the same address. */
function lookAt(slug: string | null, path: string[], query: Record<string, string>): void {
  initView(shell, "shell.tab", { tab: "git", path, query }, slug, "wide");
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const inWorktree = (args: Record<string, unknown>): boolean => args.folder === WT;
const calls = (handler: string): Record<string, unknown>[] => shell.calls.filter((c) => c.handler === handler).map((c) => c.args);
const spinners = (): Node[] => shell.all("ui-spinner");

describe("Retry of a stage that failed (Mark as resolved)", () => {
  const CONFLICT = ["a.txt"];
  const SIDE = { side: "conflict" };

  function backend(): FakeBackend {
    const b = new FakeBackend();
    b.changes = ok({ conflicts: [{ path: "a.txt", letter: "UU" }] });
    b.conflicts.set("a.txt", { state: "ok", path: "a.txt", text: MARKED });
    return b;
  }

  async function failedStage(b: FakeBackend, handlers: Record<string, Handler> = b.handlers()): Promise<void> {
    await startTab(handlers, CONFLICT, SIDE);
    await act(shell.one("ui-conflict"), "change", { text: "done", resolved: 2, total: 2 });
  }

  it("stages nothing in the worktree the person moved to", async () => {
    const b = backend();
    await failedStage(b);
    b.queued.stage = [{ ok: false, reason: "locked", message: "another git is writing in this repository" }];
    await act(shell.byText("ui-button", "Mark as resolved"), "press");
    expect(shell.toasts().at(-1)).toMatchObject({ id: "git-conflict-stage", action: { label: "Retry" } });
    lookAt(WT, CONFLICT, SIDE);
    await shell.settle();
    expect(calls("changes").at(-1)).toEqual({ folder: WT });
    // The toast is still on screen: its Retry belongs to the main checkout.
    shell.pressToast("git-conflict-stage");
    await shell.settle();
    expect(b.writes("stage")).toEqual([{ paths: ["a.txt"] }]);
  });

  it("does not offer a Retry on the next folder, nor turn its Mark as resolved on, when the failure comes after the move", async () => {
    const b = backend();
    const gate = held();
    const handlers = b.handlers();
    const stage = handlers.stage!;
    handlers.stage = async (args) => {
      await gate.wait();
      return stage(args);
    };
    await failedStage(b, handlers);
    b.queued.stage = [{ ok: false, reason: "locked", message: "another git is writing in this repository" }];
    shell.holdCalls();
    await act(shell.byText("ui-button", "Mark as resolved"), "press");
    lookAt(WT, CONFLICT, SIDE);
    await shell.settle();
    // The worktree's own conflict page: nothing chosen yet, Mark as resolved off.
    expect(shell.byText("ui-button", "Mark as resolved").props.disabled).toBe(true);
    gate.release();
    await shell.settle();
    expect(shell.byText("ui-button", "Mark as resolved").props.disabled).toBe(true);
    shell.pressToast("git-conflict-stage");
    await shell.settle();
    expect(b.writes("stage")).toEqual([{ paths: ["a.txt"] }]);
    expect(b.writes("stage").some(inWorktree)).toBe(false);
  });

  it("still stages again when pressed in the same folder, after a Refresh of the page too", async () => {
    const b = backend();
    await failedStage(b);
    b.queued.stage = [{ ok: false, reason: "locked", message: "another git is writing in this repository" }];
    await act(shell.byText("ui-button", "Mark as resolved"), "press");
    await act(shell.one("ui-page-toolbar", { label: "File actions" }), "press", { key: "refresh" });
    shell.pressToast("git-conflict-stage");
    await shell.settle();
    expect(b.writes("stage")).toEqual([{ paths: ["a.txt"] }, { paths: ["a.txt"] }]);
  });

  it("never stages in the worktree when pressed back in the main checkout after a trip there", async () => {
    const b = backend();
    await failedStage(b);
    b.queued.stage = [{ ok: false, reason: "locked", message: "another git is writing in this repository" }];
    await act(shell.byText("ui-button", "Mark as resolved"), "press");
    lookAt(WT, CONFLICT, SIDE);
    await shell.settle();
    lookAt(null, CONFLICT, SIDE);
    await shell.settle();
    shell.pressToast("git-conflict-stage");
    await shell.settle();
    // Whether Retry stages again or does nothing, a stage sent is the main checkout's.
    expect(b.writes("stage").length).toBeGreaterThan(0);
    expect(b.writes("stage").every((args) => args.folder === undefined)).toBe(true);
  });
});

describe("Retry of a diff that could not be read", () => {
  const PATH = ["a.txt"];
  const SIDE = { side: "unstaged" };

  /** The diff of a.txt fails in the main checkout and reads in the worktree, whose `changes` waits for `gate`. */
  function handlers(gate: ReturnType<typeof held>): Record<string, Handler> {
    const b = new FakeBackend();
    b.changes = ok({ unstaged: [{ path: "a.txt", letter: "M", added: 1, removed: 0 }] });
    const all = b.handlers();
    const changes = all.changes!;
    return {
      ...all,
      changes: async (args) => {
        if (inWorktree(args)) await gate.wait();
        return changes(args);
      },
      file: (args) => {
        if (!inWorktree(args)) throw new Error("index.lock is held");
        return fileDiff("a.txt");
      },
    };
  }

  it("shows the next folder's diff when pressed while that folder is still being read", async () => {
    const gate = held();
    await startTab(handlers(gate), PATH, SIDE);
    expect(shell.toasts().at(-1)).toMatchObject({ id: "git-file", action: { label: "Retry" } });
    shell.holdCalls();
    lookAt(WT, PATH, SIDE);
    await shell.settle();
    shell.pressToast("git-file");
    await shell.settle();
    gate.release();
    await shell.settle();
    expect(shell.all("ui-diff")).toHaveLength(1);
    expect(spinners()).toEqual([]);
    expect(calls("file").at(-1)).toMatchObject({ folder: WT });
  });

  it("reads the diff again when pressed at once in the same folder", async () => {
    let broken = true;
    const b = new FakeBackend();
    b.changes = ok({ unstaged: [{ path: "a.txt", letter: "M", added: 1, removed: 0 }] });
    await startTab({ ...b.handlers(), file: () => { if (broken) throw new Error("index.lock is held"); return fileDiff("a.txt"); } }, PATH, SIDE);
    const reads = calls("file").length;
    broken = false;
    shell.pressToast("git-file");
    await shell.settle();
    expect(calls("file")).toHaveLength(reads + 1);
    expect(shell.all("ui-diff")).toHaveLength(1);
  });
});

describe("Retry of a compared file that could not be read", () => {
  const MB = "a".repeat(40);
  const HEAD = "b".repeat(40);
  const PATH = ["src", "a.rs"];
  const QUERY = { view: "compare", base: "main", head: "feature/x" };
  const compared = {
    state: "ok",
    base: { ref: "main", commit: "c".repeat(40), short: "ccccccc" },
    head: { ref: "feature/x", commit: HEAD, short: "bbbbbbb" },
    mergeBase: MB,
    files: [{ path: "src/a.rs", letter: "M", added: 3, removed: 1 }],
    total: 1, listed: 1, max: 5000, truncated: false, more: false, added: 3, removed: 1,
  };
  const file = {
    path: "src/a.rs", base: MB, head: HEAD,
    a: { ref: "commit", commit: MB, path: "src/a.rs", size: 10 },
    b: { ref: "commit", commit: HEAD, path: "src/a.rs", size: 12 },
    added: 3, removed: 1, binary: false, submodule: false, tooLarge: false, maxDiffKB: 512, whitespace: "all", noChange: false,
  };

  /** `compare.file` fails while `broken.on` in the main checkout, and always reads in the worktree, whose `compare` waits for `gate`. */
  function handlers(gate: ReturnType<typeof held>, broken: { on: boolean }): Record<string, Handler> {
    return {
      ...new FakeBackend().handlers(),
      compare: async (args) => {
        if (inWorktree(args)) await gate.wait();
        return compared;
      },
      "compare.file": (args) => {
        if (!inWorktree(args) && broken.on) throw new Error("git timed out");
        return file;
      },
    };
  }

  it("shows the next folder's comparison when pressed while it is still being read", async () => {
    const gate = held();
    await startTab(handlers(gate, { on: true }), PATH, QUERY);
    expect(shell.toasts().at(-1)).toMatchObject({ id: "git-compare-file", action: { label: "Retry" } });
    shell.holdCalls();
    lookAt(WT, PATH, QUERY);
    await shell.settle();
    shell.pressToast("git-compare-file");
    await shell.settle();
    gate.release();
    await shell.settle();
    expect(shell.all("ui-diff")).toHaveLength(1);
    expect(spinners()).toEqual([]);
  });

  it("reads the file again when pressed at once in the same folder", async () => {
    const broken = { on: true };
    await startTab(handlers(held(), broken), PATH, QUERY);
    const reads = calls("compare.file").length;
    broken.on = false;
    shell.pressToast("git-compare-file");
    await shell.settle();
    expect(calls("compare.file")).toHaveLength(reads + 1);
    expect(shell.all("ui-diff")).toHaveLength(1);
  });
});

describe("Retry of a review's file that could not be read", () => {
  const OTHER = { kind: "branches", base: "main", head: "other" };

  it("does not swap the file of another review for one it lacks", async () => {
    const reviewFile: Handler = (args) => {
      if (args.path === "a.ts") throw new Error("a.ts broke");
      return sidesOf(String(args.path), { whitespace: "all" });
    };
    const { shell: s, backend } = await startScreen([rowOf("a.ts"), rowOf("b.ts")], { handlers: { "review.file": reviewFile } });
    shell = s;
    expect(shell.toasts().at(-1)).toMatchObject({ id: "git-review-file", action: { label: "Retry" } });
    backend.reviews.set(JSON.stringify(OTHER), reviewOf(OTHER, [rowOf("c.ts")]));
    shell.context([], { view: "review", kind: "branches", base: "main", head: "other" });
    await shell.settle();
    expect(shell.all("ui-diff")).toHaveLength(1);
    const before = shell.sent("navigate").length;
    shell.pressToast("git-review-file");
    await shell.settle();
    expect(shell.text()).not.toContain("a.ts is not in this review.");
    expect(shell.all("ui-diff")).toHaveLength(1);
    expect(shell.sent("navigate")).toHaveLength(before);
  });

  it("reads the file again when pressed at once on the same review", async () => {
    let broken = true;
    const reviewFile: Handler = (args) => {
      if (broken) throw new Error("a.ts broke");
      return sidesOf(String(args.path), { whitespace: "all" });
    };
    const { shell: s } = await startScreen([rowOf("a.ts")], { handlers: { "review.file": reviewFile } });
    shell = s;
    broken = false;
    shell.pressToast("git-review-file");
    await shell.settle();
    expect(shell.all("ui-diff")).toHaveLength(1);
  });

  /** The review of a.ts: its `review.open` waits for `gate` once `hold.on`; its `review.file` fails while `broken` says so. */
  async function startHeld(gate: ReturnType<typeof held>, broken: (args: Record<string, unknown>) => boolean): Promise<{ on: boolean }> {
    const b = new FakeBackend();
    b.reviews.set(JSON.stringify(BRANCHES), reviewOf(BRANCHES, [rowOf("a.ts")]));
    b.reviewFiles.set("a.ts", sidesOf("a.ts"));
    const all = b.handlers();
    const hold = { on: false };
    await startTab({
      ...all,
      "review.open": async (args) => {
        if (hold.on) await gate.wait();
        return all["review.open"]!(args);
      },
      "review.file": (args) => {
        if (broken(args)) throw new Error("a.ts broke");
        return all["review.file"]!(args);
      },
    }, [], REVIEW);
    await range(shell);
    expect(shell.toasts().at(-1)).toMatchObject({ id: "git-review-file", action: { label: "Retry" } });
    return hold;
  }

  it.each(["Refresh", "a notice"])("reads the file again when pressed while %s reads the same review", async (how) => {
    const gate = held();
    let broken = true;
    const hold = await startHeld(gate, () => broken);
    broken = false;
    hold.on = true;
    shell.holdCalls();
    if (how === "Refresh") shell.event(shell.one("ui-page-toolbar"), "press", { key: "refresh" });
    else shell.viewEvent("changes", { fingerprint: "moved", folder: null });
    await shell.settle();
    const reads = calls("review.file").length;
    shell.pressToast("git-review-file");
    await shell.settle();
    expect(calls("review.file")).toHaveLength(reads + 1);
    gate.release();
    await vi.waitFor(async () => {
      await shell.settle();
      expect(shell.all("ui-diff")).toHaveLength(1);
      expect(spinners()).toEqual([]);
    });
  });

  it("shows the next folder's review when pressed while that folder's review is read", async () => {
    const gate = held();
    const hold = await startHeld(gate, (args) => !inWorktree(args));
    hold.on = true;
    shell.holdCalls();
    lookAt(WT, [], REVIEW);
    await shell.settle();
    shell.pressToast("git-review-file");
    await shell.settle();
    gate.release();
    await vi.waitFor(async () => {
      await shell.settle();
      expect(shell.all("ui-diff")).toHaveLength(1);
      expect(spinners()).toEqual([]);
    });
    expect(calls("review.file").at(-1)).toMatchObject({ folder: WT });
  });
});
