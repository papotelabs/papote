// The Changes pane and the Git tab against a stand-in shell and backend: the tree of groups, folders
// and files, Stage, Unstage, the commit box and Push, the cap and the filter, the edge states, and a
// file's diff with its controls and its states.

import { describe, expect, it, vi } from "vitest";
import { FakeBackend, fileDiff, ok } from "./fakeBackend.ts";
import { FakeShell, preload, type Node } from "./fakeShell.ts";
import { DIFF_EXTENSIONS } from "../views/model.ts";

await preload(() => Promise.all([import("../views/pane.ts"), import("../views/tab.ts")]));

let shell: FakeShell;

async function startPane(b: FakeBackend, path: string[] = [], query: Record<string, string> = {}): Promise<void> {
  shell = new FakeShell(b.handlers());
  shell.install();
  vi.resetModules();
  await import("../views/pane.ts");
  shell.initPane(path, "compact", query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function startTab(b: FakeBackend, path: string[] = [], query: Record<string, string> = {}, size = "wide"): Promise<void> {
  shell = new FakeShell(b.handlers());
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(path, size, query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

function busy(): FakeBackend {
  const b = new FakeBackend();
  b.changes = ok({
    conflicts: [{ path: "src/merge.rs", letter: "UU" }],
    staged: [{ path: "runner.toml", letter: "M", added: 1, removed: 1 }],
    unstaged: [{ path: "runner.toml", letter: "M", added: 3, removed: 1 }, { path: "old.txt", letter: "D", added: 0, removed: 4 }],
    untracked: [{ path: "notes/new.md", letter: "?" }],
  });
  b.files.set("unstaged:runner.toml", fileDiff("runner.toml"));
  b.files.set("staged:runner.toml", fileDiff("runner.toml", { side: "staged", a: { ref: "head", path: "runner.toml", size: 9 }, b: { ref: "index", path: "runner.toml", size: 10 }, added: 1 }));
  return b;
}

/** The shell asks the tree for its rows, as it does once the tree is drawn. */
async function showRows(): Promise<void> {
  await act(shell.one("ui-tree"), "range", { from: 0, to: 100, seq: 1 });
}

const rows = (): Node[] => shell.all("ui-list-item").sort((a, b) => Number(a.props.index) - Number(b.props.index));
const keys = (): unknown[] => rows().map((n) => n.props.key);
const rowOf = (key: string): Node => shell.one("ui-list-item", { key });
const button = (label: string): Node => shell.one("ui-icon-button", { label });
/** The failures told: the danger toasts, in order. */
const dangers = (): string[] => shell.told("danger");
/** The sentences drawn in danger tone: none for a failure (the rows' removed counts stay danger). */
const drawnDangers = (): string[] => shell.all("ui-text", { tone: "danger" }).map((n) => shell.textOf(n)).filter((t) => !t.startsWith("−"));
const clickRow = (key: string): Promise<void> => act(shell.one("ui-tree"), "select", { key, index: 0, via: "click", mods: {}, selected: [key] });

describe("the Changes pane's tree", () => {
  it("lists the groups with their counts, the folders and the files with letter and counts", async () => {
    await startPane(busy());
    await showRows();
    expect(keys()).toEqual([
      "group:conflict",
      "dir:conflict:src",
      "file:conflict:src/merge.rs",
      "group:staged",
      "file:staged:runner.toml",
      "group:unstaged",
      "file:unstaged:old.txt",
      "file:unstaged:runner.toml",
      "group:untracked",
      "dir:untracked:notes",
      "file:untracked:notes/new.md",
    ]);
    expect(shell.one("ui-tree").props).toMatchObject({ count: 11, density: "compact" });
    expect(rows().map((n) => [n.props.depth, n.props.label])).toEqual([
      [0, "Conflicts"], [1, "src"], [2, "merge.rs"], [0, "Staged"], [1, "runner.toml"], [0, "Changes"], [1, "old.txt"], [1, "runner.toml"], [0, "Untracked"], [1, "notes"], [2, "new.md"],
    ]);
    expect(rowOf("group:unstaged").props).toMatchObject({ expandable: true, expanded: true });
    expect(rowOf("dir:untracked:notes").props).toMatchObject({ expandable: true, expanded: true, icon: "folder-open" });
    expect(rowOf("group:unstaged").props.menuContext).toBeUndefined();
    expect(shell.textOf(rowOf("group:unstaged"))).toContain("2");
    const text = shell.text();
    expect(text).toContain("4 changed files");
    expect(text).toContain("main");
    expect(text).toContain("↑2");
    // As Files marks them: a conflict `!`, never `U`, which is an untracked file.
    expect(shell.all("ui-badge", { tone: "danger" }).map((n) => shell.textOf(n))).toEqual(["!", "D"]);
    expect(shell.textOf(rowOf("file:untracked:notes/new.md"))).toContain("U");
    expect(shell.text()).not.toContain("UU");
    expect(shell.textOf(rowOf("file:unstaged:old.txt"))).toContain("−4");
    expect(shell.textOf(rowOf("file:unstaged:runner.toml"))).toContain("+3");
    expect(shell.all("ui-link")).toEqual([]);
  });

  it("shows where a rename came from", async () => {
    const b = new FakeBackend();
    b.changes = ok({ staged: [{ path: "b.txt", from: "a.txt", letter: "R" }] });
    await startPane(b);
    await showRows();
    expect(shell.textOf(rowOf("file:staged:b.txt"))).toContain("from a.txt");
  });

  it("opens a file's diff on a click or Enter, and opens and closes a folder", async () => {
    await startPane(busy());
    await showRows();
    await clickRow("file:staged:runner.toml");
    await act(shell.one("ui-tree"), "activate", { key: "file:unstaged:old.txt", index: 6 });
    await act(shell.one("ui-tree"), "select", { key: "file:unstaged:runner.toml", index: 7, via: "key", mods: {}, selected: [] });
    expect(shell.sent("navigate").map((m) => m.route)).toEqual(["papote:git/runner.toml?side=staged", "papote:git/old.txt?side=unstaged"]);
    await clickRow("dir:untracked:notes");
    expect(keys()).not.toContain("file:untracked:notes/new.md");
    expect(shell.one("ui-tree").props.count).toBe(10);
    // A new answer keeps it closed.
    await act(shell.one("ui-icon-button", { label: "Read the repository again" }), "press");
    expect(shell.one("ui-tree").props.count).toBe(10);
    await act(shell.one("ui-tree"), "toggle", { key: "dir:untracked:notes", index: 9, expanded: true });
    // The shell asks for the row that came with the new count.
    await showRows();
    expect(keys()).toContain("file:untracked:notes/new.md");
    await clickRow("group:staged");
    expect(keys()).not.toContain("file:staged:runner.toml");
    expect(shell.sent("navigate")).toHaveLength(2);
  });

  it("marks the file the tab shows", async () => {
    await startPane(busy(), ["runner.toml"], { side: "unstaged" });
    expect(shell.one("ui-tree").props.selected).toEqual(["file:unstaged:runner.toml"]);
    shell.paneContext(["runner.toml"], { side: "staged" });
    await shell.settle();
    expect(shell.one("ui-tree").props.selected).toEqual(["file:staged:runner.toml"]);
    shell.paneContext([]);
    await shell.settle();
    expect(shell.one("ui-tree").props.selected).toEqual([]);
  });

  it("says how many files there are above the cap, and filters", async () => {
    const b = busy();
    b.changes = ok({ unstaged: [{ path: "a.txt", letter: "M" }] }, { files: 9000, matched: 9000, listed: 1, truncated: true });
    await startPane(b);
    expect(shell.text()).toContain("1 of 9,000 files listed");
    const field = shell.one("ui-text-field", { label: "Filter the files" });
    shell.event(field, "input", { value: "src" });
    await new Promise((r) => setTimeout(r, 300));
    await shell.settle();
    expect(b.filters.at(-1)).toBe("src");
  });
});

describe("Stage and Unstage in the Changes pane", () => {
  const written = (b: FakeBackend, name: string): unknown[] => b.writes(name);

  it("stages and unstages a file, reading the repository again after", async () => {
    const b = busy();
    await startPane(b);
    await showRows();
    const reads = b.filters.length;
    await act(button("Stage old.txt"), "press");
    expect(written(b, "stage")).toEqual([{ paths: ["old.txt"] }]);
    expect(b.filters).toHaveLength(reads + 1);
    await act(button("Unstage runner.toml"), "press");
    expect(written(b, "unstage")).toEqual([{ paths: ["runner.toml"] }]);
    // A conflicted file is marked resolved by staging it, one at a time: neither its group nor a
    // folder of it has Stage all.
    await act(button("Stage merge.rs"), "press");
    expect(written(b, "stage").at(-1)).toEqual({ paths: ["src/merge.rs"] });
    expect(shell.all("ui-icon-button", { label: "Stage all in Conflicts" })).toEqual([]);
    expect(shell.all("ui-icon-button", { label: "Stage all in src" })).toEqual([]);
  });

  it("stages a folder's files, and a group's files or everything", async () => {
    const b = busy();
    await startPane(b);
    await showRows();
    await act(button("Stage all in notes"), "press");
    expect(written(b, "stage")).toEqual([{ paths: ["notes/new.md"] }]);
    // With a conflict and two other groups, a group names its paths: all would take the rest too.
    await act(button("Stage all in Changes"), "press");
    expect(written(b, "stage").at(-1)).toEqual({ paths: ["runner.toml", "old.txt"] });
    await act(button("Unstage all in Staged"), "press");
    expect(written(b, "unstage")).toEqual([{ paths: ["runner.toml"] }]);
    // Nothing else to touch: all.
    b.changes = ok({ staged: [{ path: "a.txt", letter: "M" }], unstaged: [{ path: "b.txt", letter: "M" }] });
    await act(shell.one("ui-icon-button", { label: "Read the repository again" }), "press");
    await act(button("Unstage all in Staged"), "press");
    expect(written(b, "unstage").at(-1)).toEqual({ all: true });
    await act(button("Stage all in Changes"), "press");
    expect(written(b, "stage").at(-1)).toEqual({ all: true });
  });

  it("says why a stage was refused in a toast, not in the pane", async () => {
    const b = busy();
    b.queued.stage = [{ ok: false, reason: "locked", message: "another git is writing in this repository" }];
    await startPane(b);
    await showRows();
    await act(button("Stage old.txt"), "press");
    expect(dangers()).toEqual(["another git is writing in this repository"]);
    expect(drawnDangers()).toEqual([]);
  });
});

describe("the commit box", () => {
  const commitButton = (): Node => shell.byText("ui-button", "Commit");

  it("is off until there is a message and something staged", async () => {
    const b = busy();
    await startPane(b);
    expect(commitButton().props.disabled).toBe(true);
    await act(shell.one("ui-text-area"), "input", { value: "Fix it" });
    expect(commitButton().props.disabled).toBe(false);
    await act(shell.one("ui-text-area"), "input", { value: "  " });
    expect(commitButton().props.disabled).toBe(true);
    b.changes = ok({ unstaged: [{ path: "a.txt", letter: "M" }] });
    await act(shell.one("ui-icon-button", { label: "Read the repository again" }), "press");
    await act(shell.one("ui-text-area"), "input", { value: "Fix it" });
    expect(commitButton().props.disabled).toBe(true);
    // Amending needs no staged file.
    await act(shell.one("ui-checkbox", { label: "Amend the last commit" }), "change", { checked: true });
    expect(commitButton().props.disabled).toBe(false);
  });

  it("commits, says so, and empties the box", async () => {
    const b = busy();
    await startPane(b);
    await act(shell.one("ui-text-area"), "input", { value: "Fix it\n\nbecause" });
    await act(commitButton(), "press");
    expect(b.writes("commit")).toEqual([{ message: "Fix it\n\nbecause" }]);
    expect(shell.all("ui-text", { tone: "success" }).map((n) => shell.textOf(n))).toEqual(["Committed 4e1c2a9"]);
    expect(shell.one("ui-text-area").props.value).toBe("");
    expect(commitButton().props.disabled).toBe(true);
  });

  it("commits on Ctrl+Enter, and amends", async () => {
    const b = busy();
    await startPane(b);
    await act(shell.one("ui-checkbox", { label: "Amend the last commit" }), "change", { checked: true });
    await act(shell.one("ui-text-area"), "input", { value: "Better" });
    await act(shell.one("ui-text-area"), "submit", { value: "Better" });
    expect(b.writes("commit")).toEqual([{ message: "Better", amend: true }]);
    expect(shell.text()).toContain("Amended: now 4e1c2a9");
    expect(shell.one("ui-checkbox").props.checked).toBe(false);
  });

  it("says a refusal in a danger toast, and keeps the message", async () => {
    const b = busy();
    b.queued.commit = [{ ok: false, reason: "no-identity", message: "Git does not know who is committing", missing: ["userName"] }];
    await startPane(b);
    await act(shell.one("ui-text-area"), "input", { value: "Fix it" });
    await act(commitButton(), "press");
    const [said] = dangers();
    expect(said).toContain("Commit author name");
    expect(said).toContain("Git plugin's settings");
    // The field is not emptied (the shell owns its text) and Commit is still on.
    expect(commitButton().props.disabled).toBe(false);
    b.queued.commit = [{ ok: false, reason: "nothing-staged", message: "nothing is staged: stage the files to commit first" }];
    await act(commitButton(), "press");
    expect(dangers().at(-1)).toBe("nothing is staged: stage the files to commit first");
    // The same failure told again replaces its toast; the pane draws none of it.
    expect(new Set(shell.toasts().map((t) => t.id))).toEqual(new Set(["git-commit"]));
    expect(drawnDangers()).toEqual([]);
  });
});

describe("Push in the Changes pane", () => {
  it("says a push started, then where it pushed in the same toast, with the commits ahead on the button", async () => {
    const b = busy();
    await startPane(b);
    await act(shell.byText("ui-button", "Push ↑2"), "press");
    expect(b.writes("push")).toEqual([{}]);
    expect(shell.toasts().map((t) => [t.id, t.tone, t.text])).toEqual([["git-push", "neutral", "Push of main started"], ["git-push", "success", "Pushed to origin/main"]]);
    b.queued.push = [{ ok: true, remote: "origin", branch: "main", ref: "refs/heads/main", upToDate: true, newBranch: false, upstream: "origin/main", upstreamSet: false, list: null }];
    await act(shell.byText("ui-button", "Push ↑2"), "press");
    expect(shell.told().slice(2)).toEqual(["Push of main started", "Already up to date"]);
  });

  it("has no Push without a branch to push", async () => {
    const b = new FakeBackend();
    b.changes = ok({}, { unborn: true, head: null });
    await startPane(b);
    expect(shell.all("ui-button").map((n) => shell.textOf(n))).not.toContain("Push ↑2");
    expect(shell.all("ui-button").map((n) => shell.textOf(n))).not.toContain("Push");
  });

  it("offers Publish branch when there is no upstream", async () => {
    const b = busy();
    b.changes = ok({}, { upstream: null, ahead: null });
    b.queued.push = [{ ok: false, reason: "no-upstream", message: "main has no upstream branch", branch: "main", remote: "origin" }];
    await startPane(b);
    await act(shell.byText("ui-button", "Push"), "press");
    // What the branch is, not a failure: said in the pane with its button, and in place of the start's toast.
    expect(shell.text()).toContain("main is not on origin yet. Publish the branch to push it there.");
    expect(shell.toasts().at(-1)).toMatchObject({ id: "git-push", tone: "warning" });
    expect(dangers()).toEqual([]);
    b.queued.push = [{ ok: true, remote: "origin", branch: "main", ref: "refs/heads/main", upToDate: false, newBranch: true, upstream: "origin/main", upstreamSet: true, list: null }];
    await act(shell.byText("ui-button", "Publish branch"), "press");
    expect(b.writes("push")).toEqual([{}, { setUpstream: true }]);
    expect(shell.told("success")).toEqual(["Published main to origin/main"]);
    expect(shell.all("ui-button").map((n) => shell.textOf(n))).not.toContain("Publish branch");
  });

  it("tells to set the Git token when the remote asks to sign in, in the toast of the push", async () => {
    const b = busy();
    b.queued.push = [{ ok: false, reason: "credentials", message: "the remote asks for credentials. remote: Authentication failed", remote: "origin" }];
    await startPane(b);
    await act(shell.byText("ui-button", "Push ↑2"), "press");
    expect(dangers()[0]).toContain("Git token");
    b.queued.push = [{ ok: false, reason: "rejected", message: "the remote has commits this branch does not" }];
    await act(shell.byText("ui-button", "Push ↑2"), "press");
    expect(dangers().at(-1)).toBe("the remote has commits this branch does not");
    // Each failure took the place of its push's start.
    expect(shell.toasts().map((t) => `${t.id} ${String(t.tone)}`)).toEqual(["git-push neutral", "git-push danger", "git-push neutral", "git-push danger"]);
    expect(drawnDangers()).toEqual([]);
  });
});

describe("the Changes pane", () => {
  it("draws the edge states with what to do and git's own sentence", async () => {
    const b = new FakeBackend();
    b.changes = { state: "not-repository", message: "C:/notes is not a Git repository: …" };
    await startPane(b);
    expect(shell.text()).toContain("This folder is not a Git repository");
    expect(shell.text()).toContain("Run git init");
    expect(shell.text()).toContain("C:/notes is not a Git repository");
    b.changes = { state: "git-missing", message: "git was not found" };
    await act(shell.byText("ui-button", "Refresh"), "press");
    expect(shell.text()).toContain("Install git 2.38");
  });

  it("says detached HEAD and no commits yet on the branch line", async () => {
    const b = new FakeBackend();
    b.changes = ok({}, { branch: null, detached: true, head: "4e1c2a9" });
    await startPane(b);
    expect(shell.text()).toContain("detached at 4e1c2a9");
    expect(shell.text()).toContain("Nothing to commit");
    b.changes = ok({}, { unborn: true, head: null });
    await act(shell.one("ui-icon-button", { label: "Read the repository again" }), "press");
    expect(shell.text()).toContain("main · no commits yet");
  });

  it("reads again on another view's notice, not on its own", async () => {
    const b = busy();
    await startPane(b);
    const reads = b.filters.length;
    shell.viewEvent("changes", { fingerprint: "f1" });
    await shell.settle();
    expect(b.filters).toHaveLength(reads);
    shell.viewEvent("changes", { fingerprint: "f2" });
    await shell.settle();
    expect(b.filters).toHaveLength(reads + 1);
  });
});

describe("the Git tab", () => {
  it("shows the overview with the branch and the count", async () => {
    await startTab(busy());
    expect(shell.text()).toContain("4 changed files. Choose a file in Changes");
    expect(shell.text()).toContain("Stage, commit and push in Changes");
    expect(shell.one("ui-page-header").props.title).toBe("Git");
    expect(shell.all("ui-heading").map((n) => shell.textOf(n))).toEqual(["History"]);
    const bar = shell.one("ui-page-toolbar", { label: "Repository actions" });
    expect((bar.props.items as { key: string }[]).map((i) => i.key)).toEqual(["refresh"]);
  });

  it("opens a file's diff with ui-diff reading both sides from the backend", async () => {
    await startTab(busy(), ["runner.toml"], { side: "unstaged" });
    const diff = shell.one("ui-diff");
    expect(diff.props.layout).toBe("split");
    expect(diff.props.a).toEqual({ label: "Index", source: "side", args: { path: "runner.toml", ref: "index" } });
    // The working copy is side b: it also names the file and the slots for the editor's IDE layer.
    expect(diff.props.b).toEqual({ label: "Working folder", source: "side", args: { path: "runner.toml", ref: "worktree" }, extensions: [...DIFF_EXTENSIONS], file: "runner.toml" });
    expect(diff.props.whitespace).toBe("all");
    const bar = shell.one("ui-page-toolbar", { label: "File actions" });
    expect((bar.props.items as { key: string }[]).map((i) => i.key)).toEqual(["editor", "blame", "refresh"]);
    await act(bar, "press", { key: "editor" });
    expect(shell.sent("navigate").at(-1)).toMatchObject({ route: "papote:files/runner.toml" });
    expect(shell.one("ui-page-header").props).toMatchObject({ title: "runner.toml", truncate: "middle", badge: { label: "M" }, meta: "Modified" });
    // Both changes of the file are offered.
    const which = shell.one("ui-segmented", { label: "Which change" });
    await act(which, "change", { value: "staged" });
    // Which change is shown is the address's: the pick moves it (the Changes pane marks that row), and the tab shows what it names.
    expect(shell.sent("navigate").at(-1)).toMatchObject({ route: "papote:git/runner.toml?side=staged" });
    shell.context(["runner.toml"], { side: "staged" });
    await shell.settle();
    expect(shell.one("ui-diff").props.a).toMatchObject({ args: { ref: "head" } });
    // The staged change's side b is the index's blob: language only, no IDE layer.
    expect(shell.one("ui-diff").props.b).toEqual({ label: "Index", source: "side", args: { path: "runner.toml", ref: "index" } });
  });

  it("opens the place a definition found in the diff in Files' tab, at its line", async () => {
    await startTab(busy(), ["runner.toml"], { side: "unstaged" });
    await act(shell.one("ui-diff"), "navigate", { path: "src/lib.rs", line: 7, col: 4 });
    expect(shell.sent("navigate").at(-1)).toMatchObject({ route: "papote:files/src/lib.rs?line=7" });
  });

  it("lists the references found in the diff in a dialog of links to Files, and says when there are none", async () => {
    await startTab(busy(), ["runner.toml"], { side: "unstaged" });
    const items = [{ path: "runner.toml", line: 2, plugin: "rust" }, { path: "src/b.rs", line: 9, col: 3, plugin: "rust" }];
    await act(shell.one("ui-diff"), "references", { path: "runner.toml", line: 2, col: 0, word: "run", items });
    expect(shell.one("ui-dialog").props).toMatchObject({ open: true, title: "References to `run`" });
    expect(shell.all("ui-link").map((n) => n.props.href)).toEqual(expect.arrayContaining(["papote:files/runner.toml?line=2", "papote:files/src/b.rs?line=9"]));
    await act(shell.one("ui-dialog"), "close", { reason: "escape" });
    expect(shell.all("ui-dialog")).toEqual([]);
    await act(shell.one("ui-diff"), "references", { path: "runner.toml", line: 2, col: 0, word: "run", items: [] });
    expect(shell.all("ui-dialog")).toEqual([]);
    expect(shell.messages.filter((m) => (m as { t?: string }).t === "toast")).toHaveLength(1);
  });

  it("starts unified on a narrow view and switches to split", async () => {
    await startTab(busy(), ["runner.toml"], { side: "unstaged" }, "compact");
    expect(shell.one("ui-diff").props.layout).toBe("inline");
    await act(shell.one("ui-segmented", { label: "Layout" }), "change", { value: "split" });
    expect(shell.one("ui-diff").props.layout).toBe("split");
  });

  it("passes the whitespace option and says when only whitespace changed", async () => {
    const b = busy();
    b.files.set("unstaged:runner.toml", fileDiff("runner.toml", { noChange: true }));
    await startTab(b, ["runner.toml"], { side: "unstaged" });
    expect(shell.all("ui-diff")).toEqual([]);
    expect(shell.text()).toContain("Only whitespace changed");
    await act(shell.byText("ui-button", "Show all"), "press");
    const select = shell.one("ui-select", { label: "Whitespace" });
    expect(select.props.value).toBe("all");
  });

  it("gives ui-diff the whitespace option, and no note that the diff shows it as it is", async () => {
    const b = busy();
    b.files.set("unstaged:runner.toml", fileDiff("runner.toml", { whitespace: "ignore-change" }));
    await startTab(b, ["runner.toml"], { side: "unstaged" });
    expect(shell.one("ui-diff").props.whitespace).toBe("ignore-change");
    expect(shell.text()).not.toContain("shows whitespace as it is");
  });

  it("holds a file over the limit until Load the diff, and says binary", async () => {
    const b = busy();
    b.files.set("unstaged:runner.toml", fileDiff("runner.toml", { tooLarge: true, maxDiffKB: 512 }));
    b.files.set("unstaged:old.txt", fileDiff("old.txt", { binary: true, b: { ref: "empty", path: "old.txt", size: 0 } }));
    await startTab(b, ["runner.toml"], { side: "unstaged" });
    expect(shell.text()).toContain("larger than 512 KB");
    expect(shell.all("ui-diff")).toEqual([]);
    await act(shell.byText("ui-button", "Load the diff"), "press");
    expect(shell.all("ui-diff")).toHaveLength(1);
    shell.context(["old.txt"], { side: "unstaged" });
    await shell.settle();
    expect(shell.text()).toContain("old.txt is a binary file");
    expect((shell.one("ui-page-toolbar").props.items as { key: string }[]).map((i) => i.key)).toEqual(["blame", "refresh"]);
  });

  it("says a file has no change now, and an edge state in place of the diff", async () => {
    const b = busy();
    await startTab(b, ["gone.rs"]);
    expect(shell.text()).toContain("gone.rs has no change now.");
    b.changes = { state: "outside", message: "the repository's top is outside this workspace's folder" };
    shell.context(["runner.toml"]);
    await shell.settle();
    expect(shell.text()).toContain("The repository is outside this workspace's folder");
  });
});
