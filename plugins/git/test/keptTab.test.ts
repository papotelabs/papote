// The Git tab comes back as the person left it (views/kept.ts): a file diff's Unified | Split and
// whitespace option, a diff too large loaded anyway, the History's commit and pages, a blame's run,
// a comparison's choices, and the conflict resolver named for the shell to keep its choices. Each
// test sets something as the person would, stops the view, starts a new one on what was kept and
// looks at what it draws.

import { afterEach, describe, expect, it, vi } from "vitest";
import type { HistoryCommit } from "../shared/types.ts";
import { FakeBackend, fileDiff, ok } from "./fakeBackend.ts";
import { FakeShell, preload, type Node } from "./fakeShell.ts";
import { initView } from "./worktreeFixtures.ts";

await preload(() => import("../views/tab.ts"));

let shell: FakeShell;

/** The tab started at `path` with `query`, on what `kept` holds, looking at `worktree` (null: the main checkout), at `size`. */
async function start(b: FakeBackend, path: string[] = [], query: Record<string, string> = {}, kept = new Map<string, unknown>(), worktree: string | null = null, size: "compact" | "wide" = "wide"): Promise<void> {
  shell = new FakeShell(b.handlers());
  for (const [k, v] of kept) shell.state.set(k, v);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  initView(shell, "shell.tab", { tab: "git", path, query }, worktree, size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The view stopped (its tab left): what the shell kept of it. */
async function leave(): Promise<Map<string, unknown>> {
  shell.post({ t: "dispose" });
  await shell.settle();
  return new Map(shell.state);
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

afterEach(() => {
  shell.post({ t: "dispose" });
});

const hash = (n: number): string => `${String(n).padStart(2, "0")}`.repeat(20);
const commit = (n: number): HistoryCommit => ({ hash: hash(n), short: hash(n).slice(0, 7), parents: n > 1 ? [hash(n - 1)] : [], author: "Ada", date: "2026-11-20T10:00:00+01:00", subject: `Commit ${n}`, refs: [] });

function backend(): FakeBackend {
  const b = new FakeBackend();
  b.changes = ok({ conflicts: [{ path: "a.txt", letter: "UU" }], unstaged: [{ path: "b.txt", letter: "M", added: 1, removed: 0 }] });
  b.files.set("unstaged:b.txt", fileDiff("b.txt"));
  return b;
}

describe("a file's diff in the Git tab", () => {
  it("keeps Unified | Split and the whitespace option, and reads the file under it", async () => {
    await start(backend(), ["b.txt"], { side: "unstaged" });
    expect(shell.one("ui-diff").props.layout).toBe("split");
    await act(shell.one("ui-segmented", { label: "Layout" }), "change", { value: "inline" });
    await act(shell.one("ui-select", { label: "Whitespace" }), "change", { value: "ignore-all" });
    expect(shell.state.get("tab.diff")).toEqual({ layout: "inline", whitespace: "ignore-all", compact: null });
    const kept = await leave();
    await start(backend(), ["b.txt"], { side: "unstaged" }, kept);
    expect(shell.one("ui-diff").props.layout).toBe("inline");
    expect(shell.one("ui-select", { label: "Whitespace" }).props.value).toBe("ignore-all");
    expect(shell.calls.filter((c) => c.handler === "file").at(-1)?.args).toMatchObject({ whitespace: "ignore-all" });
    // The diff is named for the shell to keep its own state, per folder, change and file.
    expect(shell.one("ui-diff").props.keep).toBe("diff:.:unstaged:b.txt");
  });

  it("falls back to the defaults on a kept value it cannot read", async () => {
    await start(backend(), ["b.txt"], { side: "unstaged" }, new Map<string, unknown>([["tab.diff", { layout: "sideways", whitespace: 3 }]]));
    expect(shell.one("ui-diff").props.layout).toBe("split");
    expect(shell.one("ui-select", { label: "Whitespace" }).props.value).toBe("all");
  });

  it("keeps a diff too large loaded anyway, for that folder only", async () => {
    const b = backend();
    b.files.set("unstaged:b.txt", fileDiff("b.txt", { tooLarge: true }));
    await start(b, ["b.txt"], { side: "unstaged" });
    expect(shell.all("ui-diff")).toEqual([]);
    await act(shell.one("ui-button", { size: "small" }), "press");
    expect(shell.all("ui-diff")).toHaveLength(1);
    const kept = await leave();
    await start(b, ["b.txt"], { side: "unstaged" }, kept);
    expect(shell.all("ui-diff")).toHaveLength(1);
    await leave();
    await start(b, ["b.txt"], { side: "unstaged" }, kept, "fix-runner");
    expect(shell.all("ui-diff")).toEqual([]);
  });
});

describe("the History", () => {
  it("comes back with the commit selected and the older pages loaded as far as it", async () => {
    const b = backend();
    b.pageSize = 2;
    b.commits = [5, 4, 3, 2, 1].map(commit);
    await start(b);
    const more = (): Node => shell.one("ui-button", { size: "small" });
    await act(more(), "press");
    await act(shell.one("ui-commit-list"), "select", { hash: hash(2), via: "key" });
    expect(shell.state.get("history.place")).toEqual([[".", { hash: hash(2), count: 4 }]]);
    const kept = await leave();
    await start(b, [], {}, kept);
    const list = shell.one("ui-commit-list");
    expect((list.props.commits as unknown[]).length).toBe(4);
    expect(list.props.selected).toBe(hash(2));
    expect(list.props.keep).toBe("history:.");
    // Another folder has its own History: nothing selected there.
    await leave();
    await start(b, [], {}, kept, "fix-runner");
    expect(shell.one("ui-commit-list").props.selected).toBeUndefined();
  });

  it("selects nothing when the commit kept is no longer in the log", async () => {
    const b = backend();
    b.commits = [3, 2, 1].map(commit);
    await start(b, [], {}, new Map<string, unknown>([["history.place", [[".", { hash: hash(9), count: 1 }]]]]));
    expect(shell.one("ui-commit-list").props.selected).toBeUndefined();
  });
});

describe("a blame", () => {
  const blame = {
    state: "ok",
    path: "b.txt",
    text: "one\ntwo\n",
    rows: [{ start: 1, end: 2, hash: hash(2), commit: "2222222", author: "Ada", date: "2026-11-20T10:00:00+01:00", summary: "Second" }],
  };

  it("comes back with the run selected, and names the blame for the shell to keep its scroll", async () => {
    const b = backend();
    b.blames.set("b.txt", blame);
    await start(b, ["b.txt"], { view: "blame" });
    await act(shell.one("ui-blame"), "select", { hash: hash(2), line: 1 });
    const kept = await leave();
    await start(b, ["b.txt"], { view: "blame" }, kept);
    expect(shell.one("ui-blame").props).toMatchObject({ selected: hash(2), keep: "blame:.:b.txt" });
    expect(shell.text()).toContain("Second · Ada");
  });
});

describe("a conflict", () => {
  const MARKED = "one\n<<<<<<< ours\nfrom main\n=======\nfrom side\n>>>>>>> side\nthree\n";

  async function resolver(): Promise<{ b: FakeBackend; node: Node }> {
    const b = backend();
    b.conflicts.set("a.txt", { state: "ok", path: "a.txt", text: MARKED });
    await start(b, ["a.txt"], { side: "conflict" }, new Map(), "fix-runner");
    return { b, node: shell.one("ui-conflict") };
  }

  it("names the resolver by folder and file, and never writes the file for choices the shell restores", async () => {
    const { b, node } = await resolver();
    expect(node.props.keep).toBe("conflict:fix-runner:a.txt");
    // A restore says every conflict has a choice: the progress follows, nothing is written.
    await act(node, "change", { text: "one\nfrom main\nthree\n", resolved: 1, total: 1, restored: true });
    expect(b.writes("resolve")).toEqual([]);
    expect(shell.text()).toContain("1 of 1");
  });

  it("writes the file when the person's own press makes the last choice", async () => {
    const { b, node } = await resolver();
    await act(node, "change", { text: "one\nfrom main\nthree\n", resolved: 1, total: 1 });
    expect(b.writes("resolve").at(-1)).toMatchObject({ path: "a.txt", text: "one\nfrom main\nthree\n" });
  });
});

describe("a comparison's file", () => {
  it("keeps its Unified | Split apart from the Git tab's own", async () => {
    const b = backend();
    const [mb, head] = ["c".repeat(40), "b".repeat(40)];
    b.compares.set("main...topic", { state: "ok", base: { ref: "main", commit: "a".repeat(40), short: "aaaaaaa" }, head: { ref: "topic", commit: head, short: "bbbbbbb" }, mergeBase: mb, files: [{ path: "x.ts", letter: "M", added: 1, removed: 0 }], total: 1, listed: 1, max: 5000, truncated: false, more: false, added: 1, removed: 0 });
    b.compareFiles.set("x.ts", { path: "x.ts", base: mb, head, a: { ref: "commit", commit: mb, path: "x.ts", size: 10 }, b: { ref: "commit", commit: head, path: "x.ts", size: 12 }, added: 1, removed: 0, binary: false, submodule: false, tooLarge: false, maxDiffKB: 512, whitespace: "all", noChange: false });
    const query = { view: "compare", base: "main", head: "topic" };
    await start(b, ["x.ts"], query);
    await act(shell.one("ui-segmented", { label: "Layout" }), "change", { value: "inline" });
    const kept = await leave();
    expect(kept.get("compare.diff")).toEqual({ layout: "inline", whitespace: null, compact: null });
    expect(kept.has("tab.diff")).toBe(false);
    await start(b, ["x.ts"], query, kept);
    expect(shell.one("ui-diff").props).toMatchObject({ layout: "inline", keep: "compare-diff:.:x.ts" });
    // Its whitespace option is the Git tab's: chosen here, the tab's diffs have it too.
    await act(shell.one("ui-select", { label: "Whitespace" }), "change", { value: "ignore-all" });
    expect(shell.state.get("tab.diff")).toMatchObject({ whitespace: "ignore-all" });
    expect(shell.state.get("compare.diff")).toMatchObject({ whitespace: null });
  });
});

describe("a file's diff at compact size", () => {
  it("keeps the layout picked in the ⋯ menu", async () => {
    await start(backend(), ["b.txt"], { side: "unstaged" }, new Map(), null, "compact");
    expect(shell.one("ui-diff").props.layout).toBe("inline");
    await act(shell.one("ui-page-toolbar", { label: "File actions" }), "press", { key: "layout:split" });
    expect(shell.state.get("tab.diff")).toMatchObject({ compact: "split" });
    const kept = await leave();
    await start(backend(), ["b.txt"], { side: "unstaged" }, kept, null, "compact");
    expect(shell.one("ui-diff").props.layout).toBe("split");
  });
});
