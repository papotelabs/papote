// The Review pane's compare picker (views/review.ts, reviewPicker.ts, reviewPair.ts), behind Compare two
// branches… of the list for choosing, against a stand-in shell and backend: a conversation fills both
// sides, the base when none is recorded, a conversation with nothing to review, a worktree's branch listed
// once, the uncommitted-changes items, a hand change dropping the conversation, the pull requests still
// reachable, and the pair's address.

import { describe, expect, it, vi } from "vitest";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, preload, type Node } from "./fakeShell.ts";
import { PR_12, BRANCHES, backend, compare as pressCompare } from "./reviewPaneFixtures.ts";
import type { ReviewSource } from "../shared/review.ts";
import { readKept, readTarget, reviewHref } from "../views/reviewModel.ts";
import { sourceOf, pairOf } from "../views/reviewPair.ts";

await preload(() => Promise.all([import("../views/review.ts"), import("../views/tab.ts")]));

let shell: FakeShell;

const COMMIT = "c".repeat(40);
const CONV = { slug: "fix-runner", path: "C:/w/fix-runner", conversation: "c1", title: "Fix the runner", branch: "papote/fix-runner", base: { branch: "main", commit: COMMIT }, ahead: 1, changed: 2 };

function withWorktrees(b: FakeBackend): FakeBackend {
  b.worktreeList = {
    state: "ok",
    main: { branch: "feature/x", head: "bbbbbbb" },
    worktrees: [
      { ...CONV },
      { slug: "no-base", path: "C:/w/no-base", conversation: "c2", title: "No base", branch: "papote/no-base", ahead: 0, changed: 0 },
      { slug: "old", path: "C:/w/old", conversation: "c3", title: "Old one", branch: "papote/old", ahead: null, changed: null, gone: true },
      { slug: null, path: "C:/w/other", conversation: null, title: null, branch: "hotfix", ahead: null, changed: null },
    ],
  };
  const list = b.branchList as { local: unknown[] };
  list.local.push({ name: "papote/fix-runner", head: "ddddddd", date: "2026-01-04T00:00:00Z" }, { name: "hotfix", head: "eeeeeee", date: "2026-01-04T00:00:00Z" }, { name: "papote/old", head: "fffffff", date: "2026-01-04T00:00:00Z" });
  return b;
}

/** The pane with no review in its address, Compare two branches… pressed: the picker, the kept source read. */
async function startPane(b: FakeBackend, kept?: unknown): Promise<void> {
  shell = new FakeShell(b.handlers());
  if (kept !== undefined) shell.state.set("review.source", kept);
  shell.install();
  vi.resetModules();
  await import("../views/review.ts");
  shell.initReview();
  await shell.settle();
  await pressCompare(shell);
  expect(shell.refused).toEqual([]);
}

/** Review something else, over the review's list, then Compare two branches…: the picker again. */
async function elsewhere(): Promise<void> {
  await act(shell.byText("ui-button", "Review something else"), "press");
  await pressCompare(shell);
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const picker = (label: "Base" | "Compare"): Node => shell.one("ui-picker", { label });
const values = (n: Node): string[] => (n.props.options as { value: string }[]).map((o) => o.value);
const texts = (): string[] => shell.all("ui-text").map((n) => shell.textOf(n));
const conversationChips = (): string[] => shell.all("ui-chip").map((n) => String(n.props.label)).filter((t) => t.startsWith("Conversation:"));
const opens = (b: FakeBackend): Record<string, unknown>[] => b.reviewCalls.filter((c) => c.handler === "review.open");
const lastSource = (b: FakeBackend): unknown => opens(b).at(-1)?.source;

describe("the pane before anything is picked", () => {
  it("says what to do once, in the Compare picker, with no line under it", async () => {
    await startPane(backend());
    expect([picker("Base").props.placeholder, picker("Compare").props.placeholder]).toEqual(["Pick a base", "Pick what to review."]);
    expect(texts()).not.toContain("Pick what to review.");
  });
});

describe("the compare picker's conversations", () => {
  it("fills both sides with the conversation's branch, its worktree and its uncommitted work", async () => {
    const b = withWorktrees(backend());
    await startPane(b);
    await act(picker("Compare"), "change", { value: "conv:fix-runner" });
    expect(lastSource(b)).toEqual({ kind: "branches", base: "main", head: "papote/fix-runner", uncommitted: true, folder: "fix-runner" });
    expect(picker("Base").props.value).toBe("br:main");
    expect(picker("Compare").props.value).toBe("conv:fix-runner");
    expect(conversationChips()).toEqual(["Conversation: Fix the runner"]);
    expect(shell.state.get("review.source")).toMatchObject({ source: { folder: "fix-runner", uncommitted: true } });
    const navigations = JSON.stringify(shell.sent("navigate"));
    expect(navigations).toContain("folder=fix-runner");
    expect(navigations).toContain("uncommitted=1");
    expect(navigations).toContain("pane=git%3Areview");
    // The base side offers conversations too, and fills both sides as well.
    await act(picker("Base"), "change", { value: "conv:fix-runner" });
    expect(opens(b)).toHaveLength(2);
  });

  it("includes the uncommitted changes only while its switch is on", async () => {
    const b = withWorktrees(backend());
    await startPane(b);
    await act(picker("Compare"), "change", { value: "conv:fix-runner" });
    expect(shell.one("ui-switch", { label: "Include uncommitted changes" }).props.checked).toBe(true);
    await act(shell.one("ui-switch", { label: "Include uncommitted changes" }), "change", { checked: false });
    expect(lastSource(b)).toEqual({ kind: "branches", base: "main", head: "papote/fix-runner", folder: "fix-runner" });
    expect(shell.one("ui-switch", { label: "Include uncommitted changes" }).props.checked).toBe(false);
    expect(conversationChips()).toEqual(["Conversation: Fix the runner"]);
  });

  it("falls back to the default branch, and says so, when the conversation did not record its base", async () => {
    const b = withWorktrees(backend());
    await startPane(b);
    expect(texts().some((t) => t.includes("is used as the base"))).toBe(false);
    await act(picker("Compare"), "change", { value: "conv:no-base" });
    expect(lastSource(b)).toEqual({ kind: "branches", base: "main", head: "papote/no-base", uncommitted: true, folder: "no-base" });
    expect(texts()).toContain("This conversation does not say what it started from: main is used as the base.");
    // Any other pick takes the note away.
    await act(picker("Compare"), "change", { value: "br:hotfix" });
    expect(texts().some((t) => t.includes("is used as the base"))).toBe(false);
  });

  it("uses the commit when the conversation started from a detached commit", async () => {
    const b = withWorktrees(backend());
    (b.worktreeList as { worktrees: { base: unknown }[] }).worktrees[0]!.base = { branch: null, commit: COMMIT };
    await startPane(b);
    await act(picker("Compare"), "change", { value: "conv:fix-runner" });
    expect(lastSource(b)).toMatchObject({ base: COMMIT });
    expect(values(picker("Base"))).toContain(`br:${COMMIT}`);
  });

  it("disables a conversation whose worktree is gone, and ignores a pick of it", async () => {
    const b = withWorktrees(backend());
    await startPane(b);
    const options = picker("Compare").props.options as { value: string; disabled?: boolean; trailing?: string }[];
    expect(options.find((o) => o.value === "conv:old")).toMatchObject({ disabled: true, trailing: "no changes of its own" });
    expect(options.find((o) => o.value === "conv:fix-runner")).toMatchObject({ trailing: "fills both sides", detail: "papote/fix-runner", label: "Fix the runner" });
    await act(picker("Compare"), "change", { value: "conv:old" });
    expect(opens(b)).toEqual([]);
  });

  it("lists a worktree's branch under its conversation and Worktrees, never again under Branches", async () => {
    const b = withWorktrees(backend());
    await startPane(b);
    const compare = values(picker("Compare"));
    expect(compare).toContain("wt:papote/fix-runner");
    expect(compare).toContain("wt:hotfix");
    expect(compare).not.toContain("br:papote/fix-runner");
    expect(compare).not.toContain("br:hotfix");
    // A branch with no worktree stays a branch; a gone worktree's branch is not checked out anywhere.
    expect(compare).toContain("br:main");
    expect(compare).toContain("br:papote/old");
    const labelled = (picker("Compare").props.options as { value: string; label: string }[]).find((o) => o.value === "wt:papote/fix-runner");
    expect(labelled?.label).toBe("Fix the runner");
    // Conversations come first.
    expect(compare[0]).toBe("conv:fix-runner");
  });

  it("has no kind chips: each picker groups its options and filters them itself", async () => {
    const b = withWorktrees(backend());
    await startPane(b);
    await act(picker("Compare"), "change", { value: "conv:fix-runner" });
    // The only chip left is the conversation's, drawn by its label alone (children too showed it twice).
    const chips = shell.all("ui-chip");
    expect(chips.map((n) => n.props.label)).toEqual(["Conversation: Fix the runner"]);
    expect(chips.map((n) => shell.textOf(n))).toEqual([""]);
    for (const side of ["Base", "Compare"] as const) expect(picker(side).props).toMatchObject({ filter: true, filterLabel: "Filter conversations, branches…" });
    expect(picker("Compare").props.groups).toEqual([
      { key: "conversations", label: "Conversations" },
      { key: "worktrees", label: "Worktrees" },
      { key: "branches", label: "Branches" },
      { key: "dirty", label: "Uncommitted changes" },
      { key: "pulls", label: "Pull requests" },
    ]);
    expect(picker("Base").props.groups).toEqual([
      { key: "conversations", label: "Conversations" },
      { key: "worktrees", label: "Worktrees" },
      { key: "branches", label: "Branches" },
    ]);
  });

  it("draws the pair as two labelled rows, Base then Compare, with no arrow between", async () => {
    const b = withWorktrees(backend());
    await startPane(b);
    const rows = shell.all("ui-stack").filter((n) => n.children.some((id) => shell.nodes.get(id)?.tag === "ui-picker"));
    expect(rows.map((r) => shell.textOf(r))).toEqual(["Base", "Compare"]);
    expect(rows.map((r) => shell.nodes.get(r.children[1]!)?.props.label)).toEqual(["Base", "Compare"]);
    expect(texts()).not.toContain("←");
  });
});

describe("the uncommitted changes and a hand change", () => {
  it("offers uncommitted changes on the compare side only, and reviews that folder against the base", async () => {
    const b = withWorktrees(backend());
    await startPane(b);
    expect(values(picker("Base")).some((v) => v.startsWith("dirty:") || v.startsWith("pr:"))).toBe(false);
    const options = picker("Compare").props.options as { value: string; label: string }[];
    expect(options.filter((o) => o.value.startsWith("dirty:")).map((o) => o.label)).toEqual(["Uncommitted changes (main checkout)", "Uncommitted changes · Fix the runner", "Uncommitted changes · No base"]);
    await act(picker("Compare"), "change", { value: "dirty:fix-runner" });
    expect(lastSource(b)).toEqual({ kind: "folder", base: "main", folder: "fix-runner" });
    await act(picker("Compare"), "change", { value: "dirty:" });
    expect(lastSource(b)).toEqual({ kind: "folder", base: "main" });
    // The review opened: the pane is its list. Review something else brings the pickers back, and keeps them.
    await elsewhere();
    // Changing the base keeps the folder pick.
    await act(picker("Base"), "change", { value: "br:origin/dev" });
    expect(shell.all("ui-picker")).toHaveLength(2);
    expect(lastSource(b)).toEqual({ kind: "folder", base: "origin/dev" });
  });

  it("drops the conversation chip and makes the pair plain branches when a side is changed by hand", async () => {
    const b = withWorktrees(backend());
    await startPane(b);
    await act(picker("Compare"), "change", { value: "conv:fix-runner" });
    await act(picker("Base"), "change", { value: "br:origin/dev" });
    expect(lastSource(b)).toEqual({ kind: "branches", base: "origin/dev", head: "papote/fix-runner" });
    expect(conversationChips()).toEqual([]);
    expect(shell.all("ui-switch", { label: "Include uncommitted changes" })).toEqual([]);
    expect(picker("Compare").props.value).toBe("wt:papote/fix-runner");
    await act(picker("Compare"), "change", { value: "conv:fix-runner" });
    await act(picker("Compare"), "change", { value: "br:hotfix" });
    expect(lastSource(b)).toEqual({ kind: "branches", base: "main", head: "hotfix" });
  });

  it("restores the conversation from a kept source", async () => {
    const b = withWorktrees(backend());
    await startPane(b, { source: { kind: "branches", base: "main", head: "papote/fix-runner", uncommitted: true, folder: "fix-runner" }, folder: null });
    expect(conversationChips()).toEqual(["Conversation: Fix the runner"]);
    expect(opens(b)).toHaveLength(1);
  });

  it("ignores a value that names nothing", async () => {
    const b = withWorktrees(backend());
    await startPane(b);
    await act(picker("Compare"), "change", { value: "zz:1" });
    await act(picker("Base"), "change", { value: "dirty:" });
    await act(picker("Compare"), "change", { value: "pr:x" });
    expect(opens(b)).toEqual([]);
  });
});

describe("the pull requests in the compare picker", () => {
  it("lists the open pull requests as a group of the compare picker and opens the one picked", async () => {
    const b = withWorktrees(backend());
    await startPane(b);
    expect(b.reviewCalls.filter((c) => c.handler === "review.pulls")).toHaveLength(1);
    expect(values(picker("Base")).some((v) => v.startsWith("pr:"))).toBe(false);
    expect((picker("Compare").props.options as { group?: string }[]).filter((o) => o.group === "pulls")).toEqual([expect.objectContaining({ value: "pr:12" })]);
    expect((picker("Compare").props.options as { group?: string }[]).filter((o) => o.group === "pulls")).toEqual([expect.objectContaining({ value: "pr:12", label: "#12 Fix the cache", detail: "by ana · fix → main" })]);
    await act(picker("Compare"), "change", { value: "pr:12" });
    expect(lastSource(b)).toEqual(PR_12);
    expect(shell.state.get("review.source")).toEqual({ source: PR_12, folder: null });
    // The pane is the review's list, named by the pull request (the stand-in's review has no title of it).
    expect(texts()).toEqual(expect.arrayContaining(["Pull request #12", "1 of 3 files viewed"]));
    await elsewhere();
    // The pull request has its own base, shown and not chosen.
    expect(picker("Base").props.value).toBe("br:main");
    expect(JSON.stringify(shell.sent("navigate"))).toContain("number=12");
    // Choosing a base by hand reviews the same pull request against it, never a branch of its head's name.
    await act(picker("Base"), "change", { value: "br:origin/dev" });
    expect(lastSource(b)).toEqual({ kind: "pr", number: 12, base: "origin/dev" });
  });

  it("reads the pull requests of a kept pull request source once, and again on Refresh", async () => {
    const b = withWorktrees(backend());
    await startPane(b, { source: PR_12, folder: null });
    expect(b.reviewCalls.filter((c) => c.handler === "review.pulls")).toHaveLength(1);
    await act(shell.one("ui-icon-button", { label: "Read the review again" }), "press");
    expect(b.reviewCalls.filter((c) => c.handler === "review.pulls")).toHaveLength(2);
  });

  it("says why there are no pull requests when the remote is not on GitHub", async () => {
    const b = withWorktrees(backend());
    b.pulls = { state: "refused", reason: "not-github", message: "origin is not a GitHub remote" };
    await startPane(b);
    // Not a paragraph in the pane: one disabled item in the picker's Pull requests group.
    expect(texts().some((t) => t.includes("not on GitHub"))).toBe(false);
    expect(values(picker("Compare")).some((v) => v.startsWith("pr:"))).toBe(false);
    expect((picker("Compare").props.options as { group?: string }[]).filter((o) => o.group === "pulls")).toEqual([expect.objectContaining({ label: "Pull requests: the remote is not on GitHub", disabled: true })]);
  });

  it("says in the pane that a pull request cannot be read only when the current source is one", async () => {
    const b = withWorktrees(backend());
    b.pulls = { state: "refused", reason: "not-github", message: "origin is not a GitHub remote" };
    await startPane(b, { source: PR_12, folder: null });
    expect(texts()).toContain("This repository's remote is not on GitHub, so this pull request cannot be read.");
  });

  it("says pull requests that could not be listed in the picker's group, and in a toast only once the person asked for them", async () => {
    const b = withWorktrees(backend());
    let fail = true;
    const pulls = b.handlers()["review.pulls"]!;
    shell = new FakeShell({ ...b.handlers(), "review.pulls": (args) => { if (fail) throw new Error("plugin timed out: review.pulls got no answer within 15 s"); return pulls(args); } });
    shell.install();
    vi.resetModules();
    await import("../views/review.ts");
    shell.initReview();
    await shell.settle();
    await pressCompare(shell);
    // The pane's own read at start: no toast; not a Retry in the pane either (no pull request is the source), a disabled item in the group.
    expect(shell.toasts()).toEqual([]);
    expect(texts()).not.toContain("Pull requests not loaded");
    expect((picker("Compare").props.options as { group?: string }[]).filter((o) => o.group === "pulls")).toEqual([expect.objectContaining({ label: "Pull requests: not loaded, use Refresh", disabled: true })]);
    expect(shell.text()).not.toContain("timed out");
    // Refresh is the person's: its failure is told, with Retry.
    await act(shell.one("ui-icon-button", { label: "Read the review again" }), "press");
    const why = "Could not list the pull requests: plugin timed out: review.pulls got no answer within 15 s";
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "git-review-pulls", tone: "danger", text: why, action: { label: "Retry" } })]);
    fail = false;
    shell.pressToast("git-review-pulls");
    await shell.settle();
    expect(values(picker("Compare"))).toContain("pr:12");
    expect(values(picker("Compare"))).not.toContain("pulls:note");
  });
});

describe("the pair's address and header", () => {
  it("carries the folder and the uncommitted changes in the address, and reads them back", () => {
    const source = { kind: "branches", base: "main", head: "papote/fix-runner", uncommitted: true, folder: "fix-runner" } as const;
    const href = reviewHref({ source, folder: null }, "src/a.rs");
    const route = new URLSearchParams(href.slice(href.indexOf("?")));
    expect(Object.fromEntries(route)).toMatchObject({ view: "review", kind: "branches", base: "main", head: "papote/fix-runner", folder: "fix-runner", uncommitted: "1", pane: "git:review" });
    expect(readTarget(Object.fromEntries(route))).toEqual({ source, folder: null });
    const folder = { kind: "folder", base: "main", folder: "fix-runner" } as const;
    expect(readTarget(Object.fromEntries(new URLSearchParams(reviewHref({ source: folder, folder: null }).split("?")[1]!)))).toEqual({ source: folder, folder: null });
  });

  it("still reads the addresses and kept choices of before", () => {
    expect(readTarget({ view: "review", kind: "branches", base: "main", head: "feature/x" })).toEqual({ source: BRANCHES, folder: null });
    expect(readTarget({ view: "review", kind: "pr", number: "12" })).toEqual({ source: PR_12, folder: null });
    expect(readTarget({ view: "review", kind: "folder", base: "main", folder: "fix-runner" })).toEqual({ source: { kind: "folder", base: "main", folder: "fix-runner" }, folder: null });
    expect(readTarget({ view: "review", kind: "folder", base: "main" })).toEqual({ source: { kind: "folder", base: "main" }, folder: null });
    expect(readTarget({ view: "review", kind: "nope" })).toBeNull();
    expect(readKept({ source: { kind: "folder", base: "main" }, folder: "fix-runner" })).toEqual({ source: { kind: "folder", base: "main", folder: "fix-runner" }, folder: null });
    expect(readKept({ source: BRANCHES, folder: null })).toEqual({ source: BRANCHES, folder: null });
    expect(readKept({ source: { kind: "folder", base: "main" }, folder: null })).toEqual({ source: { kind: "folder", base: "main" }, folder: null });
    expect(readKept("x")).toBeNull();
    expect(readKept({ source: 3 })).toBeNull();
  });

  it("goes from a source to its pair and back", () => {
    const sources: ReviewSource[] = [{ kind: "branches", base: "main", head: "feature/x" }, { kind: "folder", base: "main", folder: "w" }, { kind: "folder", base: "main" }, { kind: "branches", base: "a", head: "b", uncommitted: true, folder: "w" }];
    for (const source of sources) {
      expect(sourceOf(pairOf(source))).toEqual(source);
    }
    expect(sourceOf({ base: "", compare: { kind: "dirty" } })).toBeNull();
    expect(sourceOf({ base: "main", compare: null })).toBeNull();
  });

  it("brings the Review pane back from the tab's header, a review that cannot be read included", async () => {
    const b = backend();
    shell = new FakeShell(b.handlers());
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.init([], "wide", { view: "review", kind: "branches", base: "dev", head: "chat/refactor-queue" });
    await shell.settle();
    const bar = shell.one("ui-page-toolbar");
    expect((bar.props.items as { key: string; label: string }[]).find((i) => i.key === "files")).toMatchObject({ label: "Show the list of files", icon: "list-tree" });
    shell.event(bar, "press", { key: "files" });
    await shell.settle();
    const to = JSON.stringify(shell.sent("navigate"));
    expect(to).toContain("pane=git%3Areview");
    expect(to).toContain("head=chat%2Frefactor-queue");
  });
});
