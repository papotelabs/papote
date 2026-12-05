// The Changes pane and the Git tab against a stand-in shell and backend: the groups and their rows,
// the cap and the filter, the edge states, and a file's diff with its controls and its states.

import { describe, expect, it, vi } from "vitest";
import { FakeBackend, fileDiff, ok } from "./fakeBackend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";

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

describe("the Changes pane", () => {
  it("lists the four groups with their counts, letters and links to the diff", async () => {
    await startPane(busy());
    const text = shell.text();
    for (const group of ["Conflicts", "Staged", "Changes", "Untracked"]) expect(text).toContain(group);
    expect(text).toContain("4 changed files");
    expect(text).toContain("main");
    expect(text).toContain("↑2");
    expect(shell.all("ui-link").map((n) => n.props.href)).toEqual([
      "papote:git/src/merge.rs?side=conflict",
      "papote:git/runner.toml?side=staged",
      "papote:git/runner.toml?side=unstaged",
      "papote:git/old.txt?side=unstaged",
      "papote:git/notes/new.md?side=untracked",
    ]);
    expect(shell.all("ui-badge", { tone: "danger" }).map((n) => shell.textOf(n))).toEqual(["UU", "D"]);
    expect(text).toContain("+3");
    expect(text).toContain("−4");
    // Read-only: no stage, discard or commit.
    expect(shell.all("ui-button").map((n) => shell.textOf(n))).not.toContain("Stage");
    expect(shell.all("ui-text-area")).toEqual([]);
  });

  it("marks the row the tab shows, as text", async () => {
    await startPane(busy(), ["runner.toml"], { side: "unstaged" });
    expect(shell.byText("ui-text", "runner.toml").props.emphasis).toBe("high");
    expect(shell.all("ui-link").map((n) => n.props.href)).toContain("papote:git/runner.toml?side=staged");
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
    expect(shell.text()).toContain("Read-only in this version");
  });

  it("opens a file's diff with ui-diff reading both sides from the backend", async () => {
    await startTab(busy(), ["runner.toml"], { side: "unstaged" });
    const diff = shell.one("ui-diff");
    expect(diff.props.layout).toBe("split");
    expect(diff.props.a).toEqual({ label: "Index", source: "side", args: { path: "runner.toml", ref: "index", stripCr: false } });
    expect(diff.props.b).toEqual({ label: "Working folder", source: "side", args: { path: "runner.toml", ref: "worktree", stripCr: false } });
    expect(shell.byText("ui-link", "Open in editor").props.href).toBe("papote:files/runner.toml");
    expect(shell.text()).toContain("M: modified");
    // Both changes of the file are offered.
    const which = shell.one("ui-segmented", { label: "Which change" });
    await act(which, "change", { value: "staged" });
    expect(shell.one("ui-diff").props.a).toMatchObject({ args: { ref: "head" } });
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
    expect(shell.all("ui-link").map((n) => shell.textOf(n))).not.toContain("Open in editor");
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
