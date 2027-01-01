// The Git tab's History, Blame and Conflict sections against a stand-in shell and backend: the log
// as a ui-commit-list with its graph and its pages, a file's blame as a ui-blame, and a conflict as a
// ui-conflict whose choices are written with `resolve` once all are made, and staged only on Mark as resolved.

import { describe, expect, it, vi } from "vitest";
import type { HistoryCommit } from "../shared/types.ts";
import { EMPTY_TREES, commitTarget } from "../views/reviewModel.ts";
import { FakeBackend, fileDiff, ok } from "./fakeBackend.ts";
import { FakeShell, preload, type Node } from "./fakeShell.ts";

await preload(() => import("../views/tab.ts"));

let shell: FakeShell;

async function startTab(b: FakeBackend, path: string[] = [], query: Record<string, string> = {}): Promise<void> {
  shell = new FakeShell(b.handlers());
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(path, "wide", query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const hash = (n: number): string => `${String(n).padStart(2, "0")}`.repeat(20);

function commit(n: number, parents: number[], more: Partial<HistoryCommit> = {}): HistoryCommit {
  return { hash: hash(n), short: hash(n).slice(0, 7), parents: parents.map(hash), author: "Ada", date: "2026-11-20T10:00:00+01:00", subject: `Commit ${n}`, refs: [], ...more };
}

function backend(): FakeBackend {
  const b = new FakeBackend();
  b.changes = ok({
    conflicts: [{ path: "a.txt", letter: "UU" }],
    unstaged: [{ path: "b.txt", letter: "M", added: 1, removed: 0 }],
    untracked: [{ path: "new.txt", letter: "?" }],
  });
  b.files.set("unstaged:b.txt", fileDiff("b.txt"));
  b.files.set("conflict:a.txt", fileDiff("a.txt", { side: "conflict", a: { ref: "head", path: "a.txt", size: 5 }, b: { ref: "worktree", path: "a.txt", size: 40 } }));
  b.commits = [commit(5, [4, 3], { refs: [{ name: "HEAD", kind: "head" }, { name: "main", kind: "branch" }] }), commit(4, [2]), commit(3, [2]), commit(2, [1]), commit(1, [])];
  return b;
}

const MARKED = "one\n<<<<<<< ours\nfrom main\n=======\nfrom side\n>>>>>>> side\nthree\n";

describe("the history on the overview", () => {
  it("draws the log as a ui-commit-list with its graph, parents and refs", async () => {
    await startTab(backend());
    const list = shell.one("ui-commit-list");
    expect(list.props.graph).toBe(true);
    const commits = list.props.commits as { hash: string; parents: string[]; subject: string; tone?: string; refs?: unknown[]; at?: number }[];
    expect(commits.map((c) => c.subject)).toEqual(["Commit 5", "Commit 4", "Commit 3", "Commit 2", "Commit 1"]);
    expect(commits[0]).toMatchObject({ parents: [hash(4), hash(3)], tone: "primary", refs: [{ name: "HEAD", kind: "head" }, { name: "main", kind: "branch" }] });
    expect(commits[0]?.at).toBe(Date.parse("2026-11-20T10:00:00+01:00"));
    expect(commits[4]?.parents).toEqual([]);
    expect(shell.text()).toContain("History");
  });

  it("opens a commit whole in the Review screen on one click, once for a double-click, never on a move", async () => {
    await startTab(backend());
    const route = (): string => String(shell.sent("navigate").at(-1)?.route);
    await act(shell.one("ui-commit-list"), "select", { hash: hash(4), via: "key" });
    expect(shell.sent("navigate")).toEqual([]);
    // No line says how to open a commit: a click does, as anywhere.
    expect(shell.all("ui-text").map((n) => shell.textOf(n)).join(" ")).not.toMatch(/click/i);
    await act(shell.one("ui-commit-list"), "select", { hash: hash(3), via: "click" });
    expect(route()).toContain(`base=${hash(2)}&head=${hash(3)}&from=history`);
    // The double-click's activate comes after its click: the commit is not opened again.
    await act(shell.one("ui-commit-list"), "activate", { hash: hash(3) });
    expect(shell.sent("navigate")).toHaveLength(1);
    // Enter on the commit the arrow keys reached opens it.
    await act(shell.one("ui-commit-list"), "select", { hash: hash(4), via: "key" });
    await act(shell.one("ui-commit-list"), "activate", { hash: hash(4) });
    expect(route()).toMatch(new RegExp(`^papote:git\\?view=review&kind=branches&base=${hash(2)}&head=${hash(4)}&from=history&pane=git%3Areview$`));
    // A merge opens against its first parent; the first commit, with none, against the empty tree.
    await act(shell.one("ui-commit-list"), "activate", { hash: hash(5) });
    expect(route()).toContain(`base=${hash(4)}&head=${hash(5)}`);
    await act(shell.one("ui-commit-list"), "activate", { hash: hash(1) });
    expect(route()).toContain(`base=${EMPTY_TREES[0]}&head=${hash(1)}`);
    // Back on the overview, the commit opened last is still the one selected.
    shell.context([], {});
    await shell.settle();
    expect(shell.one("ui-commit-list").props.selected).toBe(hash(1));
    // Back there, a click opens that commit again.
    const opened = shell.sent("navigate").length;
    await act(shell.one("ui-commit-list"), "select", { hash: hash(1), via: "click" });
    expect(shell.sent("navigate")).toHaveLength(opened + 1);
  });

  it("says where a shallow clone's history stops, and opens that commit against the parent it names, not the empty tree", async () => {
    const b = backend();
    b.commits = [commit(5, [4]), commit(4, [3], { shallow: true })];
    await startTab(b);
    expect(shell.text()).toContain("The history stops at 0404040: this clone holds only the latest commits. To get the rest, run git fetch --unshallow in a terminal; if the history still stops here, the remote is cut too: fetch from a complete one.");
    await act(shell.one("ui-commit-list"), "select", { hash: hash(4), via: "click" });
    expect(String(shell.sent("navigate").at(-1)?.route)).toContain(`base=${hash(3)}&head=${hash(4)}`);
    // A clone that is whole says nothing of it.
    await startTab(backend());
    expect(shell.text()).not.toContain("git fetch --unshallow");
  });

  it("opens a SHA-256 first commit against that format's empty tree", () => {
    expect(commitTarget("ab".repeat(32), []).source).toEqual({ kind: "branches", base: EMPTY_TREES[1], head: "ab".repeat(32) });
  });

  it("reads further pages on Load older commits, and none when it all fits", async () => {
    const b = backend();
    b.pageSize = 2;
    await startTab(b);
    expect(shell.one("ui-commit-list").props.commits).toHaveLength(2);
    await act(shell.byText("ui-button", "Load older commits"), "press");
    expect(shell.one("ui-commit-list").props.commits).toHaveLength(4);
    await act(shell.byText("ui-button", "Load older commits"), "press");
    expect(b.skips).toEqual([0, 2, 4]);
    expect(shell.one("ui-commit-list").props.commits).toHaveLength(5);
    expect(shell.all("ui-button").map((n) => shell.textOf(n))).not.toContain("Load older commits");
  });

  it("says why the log could not be read in a toast, and History not loaded with Retry in its place", async () => {
    const b = backend();
    let fail = true;
    const history = b.handlers().history!;
    shell = new FakeShell({ ...b.handlers(), history: (args) => { if (fail) throw new Error("git log failed"); return history(args); } });
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.init();
    await shell.settle();
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "git-history", tone: "danger", text: "Could not read the history: git log failed", action: { label: "Retry" } })]);
    expect(shell.text()).toContain("History not loaded");
    expect(shell.text()).not.toContain("git log failed");
    expect(shell.all("ui-text", { tone: "danger" })).toEqual([]);
    expect(shell.all("ui-commit-list")).toEqual([]);
    fail = false;
    await act(shell.byText("ui-button", "Retry"), "press");
    expect(shell.one("ui-commit-list").props.commits).toHaveLength(5);
  });

  it("keeps the commits listed when a further page fails, and reads it again from its toast", async () => {
    const b = backend();
    b.pageSize = 2;
    let fail = false;
    const history = b.handlers().history!;
    shell = new FakeShell({ ...b.handlers(), history: (args) => { if (fail) throw new Error("git log failed"); return history(args); } });
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.init();
    await shell.settle();
    fail = true;
    await act(shell.byText("ui-button", "Load older commits"), "press");
    expect(shell.told("danger")).toEqual(["Could not read the history: git log failed"]);
    expect(shell.one("ui-commit-list").props.commits).toHaveLength(2);
    expect(shell.text()).not.toContain("History not loaded");
    fail = false;
    shell.pressToast("git-history");
    await shell.settle();
    expect(shell.one("ui-commit-list").props.commits).toHaveLength(4);
  });
});

describe("a file's blame", () => {
  const blame = {
    state: "ok",
    path: "b.txt",
    text: "one\ntwo\nthree\n",
    rows: [
      { start: 1, end: 2, hash: hash(2), commit: "2222222", author: "Ada", date: "2026-11-20T10:00:00+01:00", summary: "Second" },
      { start: 3, end: 3, uncommitted: true, commit: null, author: null, date: null, summary: null },
    ],
  };

  it("opens as a ui-blame over the text, uncommitted lines with no hash", async () => {
    const b = backend();
    b.blames.set("b.txt", blame);
    await startTab(b, ["b.txt"], { view: "blame" });
    const node = shell.one("ui-blame");
    expect(node.props.text).toBe("one\ntwo\nthree\n");
    expect(shell.one("ui-page-header").props).toMatchObject({ title: "b.txt", truncate: "middle", meta: "Blame" });
    expect(node.props.rows).toEqual([
      { from: 1, to: 2, hash: hash(2), author: "Ada", at: Date.parse("2026-11-20T10:00:00+01:00"), summary: "Second" },
      { from: 3, to: 3, hash: "", tone: "warning" },
    ]);
    expect(shell.all("ui-diff")).toEqual([]);
    await act(node, "select", { hash: hash(2), line: 1 });
    expect(shell.one("ui-blame").props.selected).toBe(hash(2));
    expect(shell.text()).toContain("Second · Ada");
    await act(shell.one("ui-blame"), "select", { hash: "", line: 3 });
    expect(shell.text()).toContain("Not committed yet.");
  });

  it("keeps the file asked last when an earlier file's answer comes after it", async () => {
    const b = backend();
    let answerA: (value: unknown) => void = () => undefined;
    const heldA = new Promise((resolve) => (answerA = resolve));
    shell = new FakeShell({ ...b.handlers(), blame: (args) => (args.path === "a.txt" ? heldA : blame) });
    shell.holdCalls();
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.init(["a.txt"], "wide", { view: "blame" });
    await shell.settle();
    shell.context(["b.txt"], { view: "blame" });
    await shell.settle();
    expect(shell.one("ui-blame").props.text).toBe("one\ntwo\nthree\n");
    answerA({ state: "ok", path: "a.txt", text: "A's text\n", rows: [] });
    await shell.settle();
    // A redraw with no read (another locale) still draws b.txt's blame, not a.txt's.
    shell.relocale("en-GB", ["b.txt"], "wide", { view: "blame" });
    await shell.settle();
    expect(shell.one("ui-blame").props).toMatchObject({ text: "one\ntwo\nthree\n", label: expect.stringContaining("b.txt") });
  });

  it("is a button of the diff, and says a file git does not know", async () => {
    const b = backend();
    await startTab(b, ["b.txt"], { side: "unstaged" });
    const bar = shell.one("ui-page-toolbar", { label: "File actions" });
    expect((bar.props.items as { key: string }[]).map((i) => i.key)).toEqual(["editor", "blame", "refresh"]);
    await act(bar, "press", { key: "blame" });
    expect(shell.sent("navigate").at(-1)).toMatchObject({ route: expect.stringContaining("view=blame") });
    shell.context(["new.txt"], { view: "blame" });
    await shell.settle();
    expect(shell.text()).toContain("new.txt is not in git yet");
    expect(shell.all("ui-blame")).toEqual([]);
  });

  it("has no Blame for an untracked file's diff", async () => {
    const b = backend();
    b.files.set("untracked:new.txt", fileDiff("new.txt", { side: "untracked", a: { ref: "empty", path: "new.txt", size: 0 }, b: { ref: "worktree", path: "new.txt", size: 3 } }));
    await startTab(b, ["new.txt"], { side: "untracked" });
    const bar = shell.one("ui-page-toolbar", { label: "File actions" });
    expect((bar.props.items as { key: string }[]).map((i) => i.key)).toEqual(["editor", "refresh"]);
  });
});

describe("a conflict", () => {
  async function start(b = backend()): Promise<FakeBackend> {
    b.conflicts.set("a.txt", { state: "ok", path: "a.txt", text: MARKED });
    await startTab(b, ["a.txt"], { side: "conflict" });
    return b;
  }

  it("opens as a ui-conflict instead of the diff, with the diff one press away", async () => {
    await start();
    expect(shell.one("ui-conflict").props).toMatchObject({ path: "a.txt", text: MARKED });
    expect(shell.all("ui-diff")).toEqual([]);
    expect(shell.one("ui-button", { disabled: true }).props.tone).toBe("primary");
    const bar = shell.one("ui-page-toolbar", { label: "File actions" });
    expect((bar.props.items as { key: string }[]).map((i) => i.key)).toEqual(["diff", "editor", "refresh"]);
    await act(bar, "press", { key: "diff" });
    expect(shell.sent("navigate").at(-1)).toMatchObject({ route: expect.stringContaining("view=diff") });
    shell.context(["a.txt"], { side: "conflict", view: "diff" });
    await shell.settle();
    expect(shell.all("ui-conflict")).toEqual([]);
    expect(shell.one("ui-diff").props.a).toMatchObject({ args: { ref: "head" } });
    expect((shell.one("ui-page-toolbar").props.items as { key: string }[]).map((i) => i.key)).toContain("resolve");
  });

  it("writes the text once every conflict has a choice, and stages only on Mark as resolved", async () => {
    const b = await start();
    await act(shell.one("ui-conflict"), "change", { text: MARKED, resolved: 0, total: 2 });
    expect(shell.text()).toContain("0 of 2 conflicts chosen");
    await act(shell.one("ui-conflict"), "change", { text: "partly", resolved: 1, total: 2 });
    expect(b.writes("resolve")).toEqual([]);
    await act(shell.one("ui-conflict"), "change", { text: "one\nboth\nthree\n", resolved: 2, total: 2 });
    expect(b.writes("resolve")).toEqual([{ path: "a.txt", text: "one\nboth\nthree\n" }]);
    expect(shell.text()).toContain("Written to a.txt.");
    expect(b.writes("stage")).toEqual([]);
    const mark = shell.byText("ui-button", "Mark as resolved");
    expect(mark.props.disabled).toBe(false);
    await act(mark, "press");
    expect(b.writes("stage")).toEqual([{ paths: ["a.txt"] }]);
    // The repository is read again after it (the status a real stage changes).
    expect(b.filters.length).toBeGreaterThan(1);
  });

  it("takes Mark as resolved back when a choice is undone, and says a refused write", async () => {
    const b = await start();
    await act(shell.one("ui-conflict"), "change", { text: "done", resolved: 2, total: 2 });
    expect(shell.byText("ui-button", "Mark as resolved").props.disabled).toBe(false);
    await act(shell.one("ui-conflict"), "change", { text: MARKED, resolved: 1, total: 2 });
    expect(shell.byText("ui-button", "Mark as resolved").props.disabled).toBe(true);
    b.queued.resolve = [{ ok: false, reason: "not-conflicted", message: "a.txt has no conflict: it was not written" }];
    await act(shell.one("ui-conflict"), "change", { text: "done", resolved: 2, total: 2 });
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "git-conflict-save", tone: "danger", text: "Not written: a.txt has no conflict: it was not written" })]);
    expect(shell.text()).not.toContain("Not written");
    expect(shell.byText("ui-button", "Mark as resolved").props.disabled).toBe(true);
  });

  it("says a file written with markers left as its state, and a stage refused in a toast with Mark as resolved on again", async () => {
    const b = await start();
    b.queued.resolve = [{ ok: true, path: "a.txt", size: 4, markers: 1 }];
    await act(shell.one("ui-conflict"), "change", { text: "done", resolved: 2, total: 2 });
    expect(shell.all("ui-text", { tone: "warning" }).map((n) => shell.textOf(n))).toEqual(["a.txt still has conflict markers."]);
    expect(shell.toasts()).toEqual([]);
    await act(shell.one("ui-conflict"), "change", { text: "done", resolved: 2, total: 2 });
    b.queued.stage = [{ ok: false, reason: "locked", message: "another git is writing in this repository" }];
    await act(shell.byText("ui-button", "Mark as resolved"), "press");
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "git-conflict-stage", tone: "danger", text: "Not done: another git is writing in this repository", action: { label: "Retry" } })]);
    expect(shell.all("ui-text", { tone: "danger" })).toEqual([]);
    expect(shell.byText("ui-button", "Mark as resolved").props.disabled).toBe(false);
    // Retry of the toast stages again.
    shell.pressToast("git-conflict-stage");
    await shell.settle();
    expect(b.writes("stage")).toEqual([{ paths: ["a.txt"] }, { paths: ["a.txt"] }]);
  });

  it("says a file deleted in HEAD and changed on the other side, and keeps it by staging it", async () => {
    const b = backend();
    b.conflicts.set("a.txt", { state: "deleted", path: "a.txt", deletedBy: "ours", exists: true, message: "a.txt was deleted in HEAD" });
    await startTab(b, ["a.txt"], { side: "conflict" });
    expect(shell.all("ui-conflict")).toEqual([]);
    expect(shell.text()).toContain("a.txt was deleted in HEAD and changed on the side merged in.");
    expect(shell.text()).toContain("git rm a.txt deletes it");
    expect(shell.text()).not.toContain("Choose a side");
    const keep = shell.byText("ui-button", "Keep the file");
    expect(keep.props.disabled).toBeFalsy();
    await act(keep, "press");
    expect(b.writes("stage")).toEqual([{ paths: ["a.txt"] }]);
    expect(b.writes("resolve")).toEqual([]);
    // The file is read again: resolved, it has no conflict now.
    expect(shell.calls.filter((c) => c.handler === "conflict")).toHaveLength(2);
  });

  it("deletes a file the other side deleted, with Retry when it is refused, and offers only Delete once it is gone", async () => {
    const b = backend();
    b.conflicts.set("a.txt", { state: "deleted", path: "a.txt", deletedBy: "theirs", exists: true, message: "m" });
    await startTab(b, ["a.txt"], { side: "conflict" });
    expect(shell.text()).toContain("a.txt was changed in HEAD and deleted on the side merged in.");
    b.queued.resolve = [{ ok: false, reason: "failed", message: "git rm failed" }];
    await act(shell.byText("ui-button", "Delete the file"), "press");
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "git-conflict-delete", tone: "danger", action: { label: "Retry" } })]);
    expect(shell.byText("ui-button", "Delete the file").props.disabled).toBe(false);
    shell.pressToast("git-conflict-delete");
    await shell.settle();
    expect(b.writes("resolve")).toEqual([{ path: "a.txt", delete: true }, { path: "a.txt", delete: true }]);
    expect(b.writes("stage")).toEqual([]);
    // Read again after the delete; here, gone from the working folder yet still in conflict: nothing to keep.
    b.conflicts.set("a.txt", { state: "deleted", path: "a.txt", deletedBy: "ours", exists: false, message: "m" });
    await act(shell.one("ui-page-toolbar", { label: "File actions" }), "press", { key: "refresh" });
    expect(shell.all("ui-button").map((n) => shell.textOf(n))).toContain("Delete the file");
    expect(shell.all("ui-button").map((n) => shell.textOf(n))).not.toContain("Keep the file");
    expect(shell.text()).toContain("The file is no longer in the working folder");
  });

  it.each([
    ["deleted-by-us", "ours", true, "a.txt was deleted in HEAD and changed on the side merged in."],
    ["deleted-by-them", "theirs", true, "a.txt was changed in HEAD and deleted on the side merged in."],
    ["deleted-by-both", "ours", false, "a.txt was deleted on both sides: each renamed it elsewhere, or deleted it."],
    ["added-by-us", "theirs", true, "a.txt is only in HEAD, added or renamed there: the side merged in has no file at this path."],
    ["added-by-them", "ours", true, "a.txt is only on the side merged in, added or renamed there: HEAD has no file at this path."],
  ])("says %s as it is, with Keep only where the working folder has a file and Delete always", async (how, deletedBy, exists, sentence) => {
    const b = backend();
    b.conflicts.set("a.txt", { state: "deleted", path: "a.txt", deletedBy, how, exists, message: "m" });
    await startTab(b, ["a.txt"], { side: "conflict" });
    expect(shell.text()).toContain(sentence);
    // No sentence of another case: a file deleted on both sides is not said changed on one.
    expect(shell.text().match(/a\.txt (was|is only)/g)).toHaveLength(1);
    const buttons = shell.all("ui-button").map((n) => shell.textOf(n));
    expect(buttons).toEqual(exists ? ["Keep the file", "Delete the file"] : ["Delete the file"]);
    await act(shell.byText("ui-button", "Delete the file"), "press");
    expect(b.writes("resolve")).toEqual([{ path: "a.txt", delete: true }]);
  });

  it("says a blame and a conflict that could not be read in a toast, with what is missing in their place", async () => {
    const b = backend();
    shell = new FakeShell({ ...b.handlers(), blame: () => { throw new Error("blame broke"); }, conflict: () => { throw new Error("conflict broke"); } });
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.init(["b.txt"], "wide", { view: "blame" });
    await shell.settle();
    expect(shell.told("danger")).toEqual(["Could not read the blame of b.txt: blame broke"]);
    expect(shell.text()).toContain("Blame not loaded");
    shell.context(["a.txt"], { side: "conflict" });
    await shell.settle();
    expect(shell.told("danger").at(-1)).toBe("Could not read the conflicts of a.txt: conflict broke");
    expect(shell.text()).toContain("Conflicts not loaded");
    expect(shell.all("ui-text", { tone: "danger" })).toEqual([]);
    // Retry reads the repository and the file again.
    const reads = shell.calls.filter((c) => c.handler === "conflict").length;
    await act(shell.byText("ui-button", "Retry"), "press");
    expect(shell.calls.filter((c) => c.handler === "conflict")).toHaveLength(reads + 1);
  });

  it("never pairs one file's conflict with another's path when the answers cross", async () => {
    const b = backend();
    b.files.set("conflict:c.txt", fileDiff("c.txt", { side: "conflict", a: { ref: "head", path: "c.txt", size: 5 }, b: { ref: "worktree", path: "c.txt", size: 40 } }));
    b.changes = ok({ conflicts: [{ path: "a.txt", letter: "UU" }, { path: "c.txt", letter: "UU" }] });
    let answerA: (value: unknown) => void = () => undefined;
    const heldA = new Promise((resolve) => (answerA = resolve));
    const C = "c one\n<<<<<<< ours\nx\n=======\ny\n>>>>>>> side\n";
    shell = new FakeShell({ ...b.handlers(), conflict: (args) => (args.path === "a.txt" ? heldA : { state: "ok", path: "c.txt", text: C }) });
    shell.holdCalls();
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.init(["a.txt"], "wide", { side: "conflict" });
    await shell.settle();
    shell.context(["c.txt"], { side: "conflict" });
    await shell.settle();
    answerA({ state: "ok", path: "a.txt", text: MARKED });
    await shell.settle();
    shell.relocale("en-GB", ["c.txt"], "wide", { side: "conflict" });
    await shell.settle();
    expect(shell.one("ui-conflict").props).toMatchObject({ path: "c.txt", text: C });
    // The choices go to c.txt with c.txt's text.
    await act(shell.one("ui-conflict"), "change", { text: "c one\nx\n", resolved: 1, total: 1 });
    expect(b.writes("resolve")).toEqual([{ path: "c.txt", text: "c one\nx\n" }]);
  });

  it("says a file that is not in conflict any more, and a binary one", async () => {
    const b = backend();
    b.conflicts.set("a.txt", { state: "binary", message: "a.txt is a binary file" });
    await startTab(b, ["a.txt"], { side: "conflict" });
    expect(shell.text()).toContain("a.txt is a binary file: resolve it in a terminal");
    expect(shell.all("ui-conflict")).toEqual([]);
  });
});
