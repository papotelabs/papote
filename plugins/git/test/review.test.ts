// The Review panel (views/review.ts) and its screen in the Git tab (views/reviewDiff.ts) against a
// stand-in shell and backend: picking a source (pull request, branches, folder) and keeping it, the
// "n of m reviewed" line, a refusal (not on GitHub), the file's diff and its Viewed toggle.

import { describe, expect, it, vi } from "vitest";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, preload, type Node } from "./fakeShell.ts";

await preload(() => Promise.all([import("../views/review.ts"), import("../views/tab.ts")]));

let shell: FakeShell;

/** views/review.ts debounces focus by this much (not imported: importing it would run the view). */
const FOCUS_DEBOUNCE_MS = 300;
const PR_12 = { kind: "pr", number: 12 };
const BRANCHES = { kind: "branches", base: "main", head: "feature/x" };

function review(source: unknown, more: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    state: "ok",
    key: "k",
    source,
    base: { ref: "main" },
    head: { ref: "feature/x" },
    files: [
      { path: "src/a.rs", letter: "M", added: 3, removed: 1, review: "reviewed", id: "i1" },
      { path: "src/b.rs", letter: "M", added: 1, removed: 0, review: "modified", id: "i2" },
      { path: "docs/guide/readme.md", letter: "A", added: 9, removed: 0, review: "unreviewed", id: "i3" },
    ],
    counts: { unreviewed: 1, reviewed: 1, modified: 1 },
    total: 3,
    truncated: false,
    ...more,
  };
}

function backend(): FakeBackend {
  const b = new FakeBackend();
  b.pulls = { state: "ok", more: false, pulls: [{ number: 12, title: "Fix the cache", author: "ana", head: "fix", base: "main", draft: false, url: "https://github.com/o/r/pull/12" }] };
  b.reviews.set(JSON.stringify(PR_12), review(PR_12));
  b.reviews.set(JSON.stringify(BRANCHES), review(BRANCHES));
  b.reviews.set(JSON.stringify({ kind: "folder", base: "main" }), review({ kind: "folder", base: "main" }));
  return b;
}

async function startPane(b: FakeBackend, kept?: unknown, route: { path: string[]; query: Record<string, string> } = { path: [], query: {} }): Promise<void> {
  shell = new FakeShell(b.handlers());
  if (kept !== undefined) shell.state.set("review.source", kept);
  shell.install();
  vi.resetModules();
  await import("../views/review.ts");
  shell.initReview(route.path, route.query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const texts = (): string[] => shell.all("ui-text").map((n) => shell.textOf(n));
const opens = (b: FakeBackend): Record<string, unknown>[] => b.reviewCalls.filter((c) => c.handler === "review.open");

describe("the Review panel's source", () => {
  it("lists the open pull requests and opens the one picked, keeping the choice", async () => {
    const b = backend();
    await startPane(b);
    const list = shell.one("ui-listbox");
    expect(list.props.options).toEqual([expect.objectContaining({ value: "12", label: "#12 Fix the cache", detail: "by ana · fix → main" })]);
    expect(opens(b)).toEqual([]);
    await act(list, "change", { value: "12" });
    expect(opens(b)).toEqual([{ handler: "review.open", source: PR_12 }]);
    expect(shell.state.get("review.source")).toEqual({ source: PR_12, folder: null });
    // The pick opens the review in the tab; the pane holds no file list.
    expect(JSON.stringify(shell.sent("navigate"))).toContain("view=review");
    expect(shell.all("ui-tree")).toEqual([]);
  });

  it("keeps the Review pane open when a pick opens the review in the tab", async () => {
    // A route without `pane` shows the tab's first pane (Changes): the pick would close Review.
    await startPane(backend());
    await act(shell.one("ui-listbox"), "change", { value: "12" });
    const route = (shell.sent("navigate").at(-1) as { route?: string }).route ?? "";
    expect(new URLSearchParams(route.slice(route.indexOf("?"))).get("pane")).toBe("git:review");
  });

  it("reads the pull requests again on its refresh button", async () => {
    const b = backend();
    await startPane(b);
    await act(shell.one("ui-icon-button", { label: "Refresh the pull requests" }), "press");
    expect(b.reviewCalls.filter((c) => c.handler === "review.pulls")).toHaveLength(2);
  });

  it("says why there are no pull requests when the remote is not on GitHub", async () => {
    const b = backend();
    b.pulls = { state: "refused", reason: "not-github", message: "origin is not a GitHub remote" };
    await startPane(b);
    expect(texts().some((t) => t.includes("not on GitHub"))).toBe(true);
    expect(shell.all("ui-listbox")).toEqual([]);
  });

  it("says pull requests that could not be listed in a toast, and Pull requests not loaded with Retry in the pane", async () => {
    const b = backend();
    let fail = true;
    const pulls = b.handlers()["review.pulls"]!;
    shell = new FakeShell({ ...b.handlers(), "review.pulls": (args) => { if (fail) throw new Error("plugin timed out: review.pulls got no answer within 15 s"); return pulls(args); } });
    shell.install();
    vi.resetModules();
    await import("../views/review.ts");
    shell.initReview();
    await shell.settle();
    const why = "Could not list the pull requests: plugin timed out: review.pulls got no answer within 15 s";
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "git-review-pulls", tone: "danger", text: why, action: { label: "Retry" } })]);
    // The pane says what is missing in the muted colour, never the error, and nothing in red.
    expect(texts()).toContain("Pull requests not loaded");
    expect(shell.text()).not.toContain("timed out");
    expect(shell.all("ui-text", { tone: "danger" })).toEqual([]);
    expect(shell.all("ui-text").find((n) => shell.textOf(n) === "Pull requests not loaded")?.props).toMatchObject({ emphasis: "low" });
    // Failing again, it replaces its toast; then Retry lists them.
    await act(shell.one("ui-icon-button", { label: "Refresh the pull requests" }), "press");
    expect(shell.toasts().map((t) => t.id)).toEqual(["git-review-pulls", "git-review-pulls"]);
    fail = false;
    await act(shell.byText("ui-button", "Retry"), "press");
    expect(shell.one("ui-listbox").props.options).toHaveLength(1);
    expect(shell.text()).not.toContain("Pull requests not loaded");
  });

  it("says a review that could not be read in a toast", async () => {
    const b = backend();
    let fail = true;
    const handlers = b.handlers();
    shell = new FakeShell({
      ...handlers,
      "review.open": (args) => { if (fail) throw new Error("git diff failed"); return handlers["review.open"]!(args); },
    });
    shell.state.set("review.source", { source: PR_12, folder: null });
    shell.install();
    vi.resetModules();
    await import("../views/review.ts");
    shell.initReview();
    await shell.settle();
    expect(shell.told("danger")).toEqual(["Could not read the review: git diff failed"]);
    expect(texts()).toContain("Review not loaded");
    expect(shell.all("ui-tree")).toEqual([]);
    fail = false;
    shell.pressToast("git-review");
    await shell.settle();
    expect(texts()).toContain("1 of 3 reviewed");
    // Nothing is drawn in red.
    expect(shell.all("ui-text", { tone: "danger" })).toEqual([]);
  });

  it("reviews two branches picked in the base and head pickers", async () => {
    const b = backend();
    await startPane(b, { source: BRANCHES, folder: null });
    expect(opens(b)).toEqual([{ handler: "review.open", source: BRANCHES }]);
    const head = shell.one("ui-select", { label: "Head" });
    expect((head.props.options as { value: string }[]).map((o) => o.value)).toEqual(["main", "feature/x", "origin/dev"]);
    await act(head, "change", { value: "origin/dev" });
    expect(opens(b).at(-1)).toEqual({ handler: "review.open", source: { kind: "branches", base: "main", head: "origin/dev" } });
    expect(shell.state.get("review.source")).toEqual({ source: { kind: "branches", base: "main", head: "origin/dev" }, folder: null });
  });

  it("reviews a worktree against a base branch, naming the worktree", async () => {
    const b = backend();
    b.reviews.set(JSON.stringify({ kind: "folder", base: "main" }), review({ kind: "folder", base: "main" }));
    await startPane(b, { source: { kind: "folder", base: "main" }, folder: null });
    expect(opens(b)).toEqual([{ handler: "review.open", source: { kind: "folder", base: "main" } }]);
    await act(shell.one("ui-select", { label: "Folder" }), "change", { value: "fix-runner" });
    expect(opens(b).at(-1)).toEqual({ handler: "review.open", source: { kind: "folder", base: "main" }, folder: "fix-runner" });
    expect(shell.state.get("review.source")).toEqual({ source: { kind: "folder", base: "main" }, folder: "fix-runner" });
  });

  it("switches the mode from the segmented control", async () => {
    const b = backend();
    await startPane(b);
    await act(shell.one("ui-segmented"), "change", { value: "folder" });
    expect(opens(b).at(-1)).toEqual({ handler: "review.open", source: { kind: "folder", base: "main" } });
  });

  it("shows a ref the repository lacks, and nothing else", async () => {
    const b = backend();
    b.reviews.clear();
    await startPane(b, { source: BRANCHES, folder: null });
    expect(texts()).toContain("A branch is not in this repository: fetch it first.");
    expect(shell.all("ui-tree")).toEqual([]);
  });
});

/** Waits past the focus debounce, then for the answers still out. */
async function afterDebounce(): Promise<void> {
  await new Promise((resolve) => setTimeout(resolve, FOCUS_DEBOUNCE_MS + 100));
  await shell.settle();
}

describe("the Review panel's focus", () => {
  it("opens the current review again once for a quick double focus", async () => {
    const b = backend();
    await startPane(b, { source: PR_12, folder: null });
    expect(opens(b)).toHaveLength(1);
    shell.focus();
    shell.focus();
    expect(opens(b)).toHaveLength(1);
    await afterDebounce();
    expect(opens(b)).toEqual([{ handler: "review.open", source: PR_12 }, { handler: "review.open", source: PR_12 }]);
  });

  it("reads nothing on focus while no review is picked", async () => {
    const b = backend();
    await startPane(b);
    shell.focus();
    await afterDebounce();
    expect(opens(b)).toEqual([]);
  });
});

describe("the Review panel's files", () => {
  it("says how many are reviewed and how many are modified", async () => {
    await startPane(backend(), { source: PR_12, folder: null });
    expect(texts()).toContain("1 of 3 reviewed");
    expect(texts()).toContain("1 modified");
  });

  it("leaves out the modified count when no file is modified", async () => {
    const b = backend();
    b.reviews.set(JSON.stringify(PR_12), review(PR_12, { counts: { unreviewed: 2, reviewed: 1, modified: 0 } }));
    await startPane(b, { source: PR_12, folder: null });
    expect(texts()).toContain("1 of 3 reviewed");
    expect(texts().some((t) => t.endsWith("modified"))).toBe(false);
  });

  it("holds no file list: its button opens the review in the tab", async () => {
    await startPane(backend(), { source: PR_12, folder: null });
    expect(shell.all("ui-tree")).toEqual([]);
    await act(shell.byText("ui-button", "Open the review"), "press");
    const navigations = JSON.stringify(shell.sent("navigate"));
    expect(navigations).toContain("view=review");
    expect(navigations).toContain("number=12");
    expect(navigations).toContain("pane=git%3Areview");
  });

  it("reads the review again when the work area comes back to it", async () => {
    const b = backend();
    await startPane(b, { source: PR_12, folder: null });
    shell.reviewContext(["src", "a.rs"], { view: "review", kind: "pr", number: "12" });
    await shell.settle();
    const before = opens(b).length;
    shell.reviewContext([], {});
    await shell.settle();
    shell.reviewContext(["src", "a.rs"], { view: "review", kind: "pr", number: "12" });
    await shell.settle();
    expect(opens(b).length).toBe(before + 1);
  });
});

describe("a reviewed file's diff in the Git tab", () => {
  const sides = {
    path: "src/a.rs",
    a: { ref: "commit", commit: "a".repeat(40), path: "src/a.rs", size: 10 },
    b: { ref: "commit", commit: "b".repeat(40), path: "src/a.rs", size: 12 },
    added: 3,
    removed: 1,
    binary: false,
    submodule: false,
    tooLarge: false,
    maxDiffKB: 512,
    noChange: false,
    review: "reviewed",
    id: "i1",
  };

  async function startTab(b: FakeBackend, query: Record<string, string>, extra: Record<string, (args: Record<string, unknown>) => unknown> = {}): Promise<void> {
    shell = new FakeShell({ ...b.handlers(), ...extra });
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.init(["src", "a.rs"], "wide", query);
    await shell.settle();
    expect(shell.refused).toEqual([]);
  }

  it("reads the file through review.file with the source and shows its diff and state", async () => {
    const b = backend();
    b.reviewFiles.set("src/a.rs", sides);
    await startTab(b, { view: "review", kind: "branches", base: "main", head: "feature/x" });
    expect(b.reviewCalls.filter((c) => c.handler === "review.file")).toEqual([{ handler: "review.file", source: BRANCHES, path: "src/a.rs" }]);
    const diff = shell.one("ui-diff");
    expect(diff.props.b).toEqual(expect.objectContaining({ source: "side", args: { path: "src/a.rs", ref: "commit", commit: "b".repeat(40) } }));
    // The file is the tree's selection, and the header says it is viewed.
    expect(shell.one("ui-tree").props.selected).toEqual(["file:unstaged:src/a.rs"]);
    expect(shell.one("ui-switch", { label: "Viewed" }).props.checked).toBe(true);
    expect(texts()).toContain("1 / 3 viewed");
  });

  it("marks the file through review.mark from its header, and says a mark not kept in a toast", async () => {
    const b = backend();
    b.reviewFiles.set("src/a.rs", sides);
    const query = { view: "review", kind: "branches", base: "main", head: "feature/x" };
    await startTab(b, query);
    await act(shell.one("ui-switch", { label: "Viewed" }), "change", { checked: false });
    expect(b.reviewCalls.filter((c) => c.handler === "review.mark")).toEqual([{ handler: "review.mark", source: BRANCHES, path: "src/a.rs", reviewed: false, id: "i1" }]);
    expect(texts()).toContain("0 / 3 viewed");
    const again = backend();
    again.reviewFiles.set("src/a.rs", sides);
    await startTab(again, query, { "review.mark": () => { throw new Error("boom"); } });
    await act(shell.one("ui-switch", { label: "Viewed" }), "change", { checked: false });
    expect(shell.toasts().at(-1)).toMatchObject({ id: "git-review-mark", tone: "danger", text: "Could not mark src/a.rs: boom" });
    expect(texts()).toContain("1 / 3 viewed");
  });

  it("says a file's diff that could not be read in a toast, and Diff not loaded with Retry in its place", async () => {
    const b = backend();
    // The stand-in backend throws for a file it has no sides of.
    await startTab(b, { view: "review", kind: "branches", base: "main", head: "feature/x" });
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "git-review-file", tone: "danger", text: "Could not read the diff of src/a.rs: no file src/a.rs", action: { label: "Retry" } })]);
    expect(shell.text()).toContain("Diff not loaded");
    expect(shell.text()).not.toContain("no file");
    // Nothing is drawn in red but the removed-lines counts.
    expect(shell.all("ui-text", { tone: "danger" }).every((n) => shell.textOf(n).startsWith("−"))).toBe(true);
    b.reviewFiles.set("src/a.rs", sides);
    await act(shell.byText("ui-button", "Retry"), "press");
    expect(shell.all("ui-diff")).toHaveLength(1);
  });

  it("does not write to a review diff that another page replaced when the view is resized", async () => {
    const b = backend();
    b.reviewFiles.set("src/a.rs", sides);
    await startTab(b, { view: "review", kind: "branches", base: "main", head: "feature/x" });
    expect(shell.all("ui-diff")).toHaveLength(1);
    shell.context([], {});
    await shell.settle();
    expect(shell.all("ui-diff")).toHaveLength(0);
    shell.init([], "compact", {});
    await shell.settle();
    expect(shell.refused).toEqual([]);
  });

  it("keeps the remembered layout whatever the view's width, and says a change of whitespace alone with Show all", async () => {
    const b = backend();
    const query = { view: "review", kind: "branches", base: "main", head: "feature/x" };
    b.reviewFiles.set("src/a.rs", sides);
    await startTab(b, query);
    expect(shell.one("ui-diff").props.layout).toBe("inline");
    await act(shell.one("ui-segmented", { label: "Layout" }), "change", { value: "split" });
    shell.init(["src", "a.rs"], "compact", query);
    await shell.settle();
    expect(shell.one("ui-diff").props.layout).toBe("split");
    await act(shell.one("ui-segmented", { label: "Layout" }), "change", { value: "inline" });
    b.reviewFiles.set("src/a.rs", { ...sides, noChange: true });
    await act(shell.one("ui-switch", { label: "Hide whitespace" }), "change", { checked: true });
    expect(shell.text()).toContain("Only whitespace changed in src/a.rs: nothing is left once whitespace is ignored (Ignore all whitespace).");
    expect(shell.all("ui-diff")).toEqual([]);
    b.reviewFiles.set("src/a.rs", sides);
    await act(shell.byText("ui-button", "Show all"), "press");
    expect(b.reviewCalls.at(-1)).toMatchObject({ handler: "review.file", whitespace: "all" });
    expect(shell.one("ui-diff").props).toMatchObject({ layout: "inline", whitespace: "all" });
  });

  it("reads a working folder's file from the worktree the source names", async () => {
    const b = backend();
    b.reviewFiles.set("src/a.rs", { ...sides, b: { ref: "worktree", path: "src/a.rs", size: 12 } });
    await startTab(b, { view: "review", kind: "folder", base: "main", folder: "fix-runner" });
    expect(b.reviewCalls.filter((c) => c.handler === "review.file")).toEqual([{ handler: "review.file", source: { kind: "folder", base: "main" }, folder: "fix-runner", path: "src/a.rs" }]);
    expect(shell.one("ui-diff").props.b).toEqual(expect.objectContaining({ args: { path: "src/a.rs", ref: "worktree", folder: "fix-runner" } }));
  });
});
