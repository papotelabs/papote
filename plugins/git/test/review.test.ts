// The Review panel (views/review.ts) and its screen in the Git tab (views/reviewDiff.ts) against a
// stand-in shell and backend: the "n of m viewed" line, a review that cannot be read, the file's
// diff and its Viewed toggle. The compare picker has its own file (reviewPicker.test.ts), the list
// for choosing what to review its own (reviewChooser.test.ts).

import { describe, expect, it, vi } from "vitest";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, preload, type Node } from "./fakeShell.ts";
import { BRANCHES, PR_12, backend, compare, review } from "./reviewPaneFixtures.ts";

await preload(() => Promise.all([import("../views/review.ts"), import("../views/tab.ts")]));

let shell: FakeShell;

/** views/review.ts debounces focus by this much (not imported: importing it would run the view). */
const FOCUS_DEBOUNCE_MS = 300;

/** The pane, with no review in its address; with a `kept` source, Compare two branches… pressed, which reads it. */
async function startPane(b: FakeBackend, kept?: unknown, route: { path: string[]; query: Record<string, string> } = { path: [], query: {} }): Promise<void> {
  shell = new FakeShell(b.handlers());
  if (kept !== undefined) shell.state.set("review.source", kept);
  shell.install();
  vi.resetModules();
  await import("../views/review.ts");
  shell.initReview(route.path, route.query);
  await shell.settle();
  if (kept !== undefined) await compare(shell);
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
  it("says a review that could not be read in its place, and in a toast once the person asked for it", async () => {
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
    await compare(shell);
    // The kept source read for the picker is the pane's own read: said in its place, not in a toast.
    expect(shell.told("danger")).toEqual([]);
    expect(texts()).toContain("Review not loaded");
    expect(shell.all("ui-tree")).toEqual([]);
    // Retry is the person's: a failure again is told.
    shell.event(shell.byText("ui-button", "Retry"), "press");
    await shell.settle();
    expect(shell.told("danger")).toEqual(["Could not read the review: git diff failed"]);
    fail = false;
    shell.pressToast("git-review");
    await shell.settle();
    expect(texts()).toContain("1 of 3 files viewed");
    // Nothing is drawn in red.
    expect(shell.all("ui-text", { tone: "danger" })).toEqual([]);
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
    expect(texts()).toContain("1 of 3 files viewed");
    expect(texts()).toContain("1 edited since viewed");
  });

  it("leaves out the modified count when no file is modified", async () => {
    const b = backend();
    b.reviews.set(JSON.stringify(PR_12), review(PR_12, { counts: { unreviewed: 2, reviewed: 1, modified: 0 } }));
    await startPane(b, { source: PR_12, folder: null });
    expect(texts()).toContain("1 of 3 files viewed");
    expect(texts().some((t) => t.endsWith("edited since viewed"))).toBe(false);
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
    // The header says it is viewed, and the bar how many are left.
    expect(shell.one("ui-switch", { label: "Viewed" }).props.checked).toBe(true);
    expect(texts()).toContain("2 files left to view");
  });

  it("marks the file through review.mark from its header, and says a mark not kept in a toast", async () => {
    const b = backend();
    b.reviewFiles.set("src/a.rs", sides);
    const query = { view: "review", kind: "branches", base: "main", head: "feature/x" };
    await startTab(b, query);
    await act(shell.one("ui-switch", { label: "Viewed" }), "change", { checked: false });
    expect(b.reviewCalls.filter((c) => c.handler === "review.mark")).toEqual([{ handler: "review.mark", source: BRANCHES, path: "src/a.rs", reviewed: false, id: "i1" }]);
    expect(texts()).toContain("3 files left to view");
    const again = backend();
    again.reviewFiles.set("src/a.rs", sides);
    await startTab(again, query, { "review.mark": () => { throw new Error("boom"); } });
    await act(shell.one("ui-switch", { label: "Viewed" }), "change", { checked: false });
    expect(shell.toasts().at(-1)).toMatchObject({ id: "git-review-mark", tone: "danger", text: "Could not mark src/a.rs: boom" });
    expect(texts()).toContain("2 files left to view");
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

  it("keeps the remembered layout for every width but compact, and says a change of whitespace alone with Show all", async () => {
    const b = backend();
    const query = { view: "review", kind: "branches", base: "main", head: "feature/x" };
    b.reviewFiles.set("src/a.rs", sides);
    await startTab(b, query);
    expect(shell.one("ui-diff").props.layout).toBe("inline");
    await act(shell.one("ui-segmented", { label: "Layout" }), "change", { value: "split" });
    // At compact size the diff is Unified until Split is picked in ⋯; the Split kept comes back wider.
    shell.init(["src", "a.rs"], "compact", query);
    await shell.settle();
    expect([shell.one("ui-diff").props.layout, shell.all("ui-segmented", { label: "Layout" })]).toEqual(["inline", []]);
    shell.init(["src", "a.rs"], "wide", query);
    await shell.settle();
    expect(shell.one("ui-diff").props.layout).toBe("split");
    await act(shell.one("ui-segmented", { label: "Layout" }), "change", { value: "inline" });
    b.reviewFiles.set("src/a.rs", { ...sides, noChange: true });
    await act(shell.one("ui-page-toolbar"), "press", { key: "whitespace" });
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
    b.reviews.set(JSON.stringify({ kind: "folder", base: "main", folder: "fix-runner" }), review({ kind: "folder", base: "main", folder: "fix-runner" }));
    await startTab(b, { view: "review", kind: "folder", base: "main", folder: "fix-runner" });
    // The source names its worktree itself: the call adds no folder of its own.
    expect(b.reviewCalls.filter((c) => c.handler === "review.file")).toEqual([{ handler: "review.file", source: { kind: "folder", base: "main", folder: "fix-runner" }, path: "src/a.rs" }]);
    expect(shell.one("ui-diff").props.b).toEqual(expect.objectContaining({ args: { path: "src/a.rs", ref: "worktree", folder: "fix-runner" } }));
  });
});
