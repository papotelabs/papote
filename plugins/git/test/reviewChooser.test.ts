// The Review pane's list for choosing what to review (views/reviewChooser.ts, review.ts) against a
// stand-in shell and backend: the groups and a row opening its review at once (Enter or a click),
// the counts of a started review filled in after, a part that fails said in its group with Retry,
// one that fails after one that came kept and said not refreshed, the nodes the person uses kept,
// the filter and the chips, the worktrees with nothing to review, `/`, the tab moved to the page for
// choosing, and an earlier folder's late answer dropped. Every node is checked against the
// components' specs (fakeShell.ts), as the shell drops one that breaks them.

import { describe, expect, it, vi } from "vitest";
import type { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, preload, type Handler, type Node } from "./fakeShell.ts";
import { BRANCHES, PR_12, backend, review } from "./reviewPaneFixtures.ts";
import { initView } from "./worktreeFixtures.ts";

await preload(() => import("../views/review.ts"));

const CONV = { kind: "branches", base: "main", head: "papote/fix-runner", uncommitted: true, folder: "fix-runner" };
const IDLE = { slug: "idle", path: "C:/w/idle", conversation: "c2", title: "Idle", branch: "papote/idle", base: { branch: "main", commit: "d".repeat(40) }, ahead: 0, changed: 0 };
const STARTED = { state: "ok", more: false, reviews: [{ key: "branches:main...feature/x", source: BRANCHES, viewed: 1, last: { path: "src/a.rs", at: 1_700_000_000 } }] };
const STALE = "Not refreshed: this list is from the last read.";

let shell: FakeShell;

async function startPane(b: FakeBackend, query: Record<string, string> = {}, extra: Record<string, Handler> = {}): Promise<void> {
  shell = new FakeShell({ ...b.handlers(), ...extra });
  shell.install();
  vi.resetModules();
  await import("../views/review.ts");
  shell.initReview([], query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The nodes under `id` in the order drawn (a group drawn again is a newer node than the one below it). */
function drawn(id = "~", out: Node[] = []): Node[] {
  const n = shell.nodes.get(id);
  if (n === undefined) return out;
  out.push(n);
  for (const child of n.children) drawn(child, out);
  return out;
}

const lists = (): string[] => drawn().filter((n) => n.tag === "ui-item-list").map((n) => String(n.props.label));
const rows = (label: string): Node[] => shell.one("ui-item-list", { label }).children.map((id) => shell.nodes.get(id)).filter((n): n is Node => n?.tag === "ui-list-item");
const titles = (label: string): string[] => rows(label).map((n) => String(n.props.label));
const texts = (): string[] => shell.all("ui-text").map((n) => shell.textOf(n));
const opens = (b: FakeBackend): unknown[] => b.reviewCalls.filter((c) => c.handler === "review.open").map((c) => c.source);
const routes = (): string[] => shell.sent("navigate").map((m) => String((m as { route?: unknown }).route));

function conversations(b: FakeBackend, more: unknown[] = []): FakeBackend {
  b.reviews.set(JSON.stringify(CONV), review(CONV));
  (b.worktreeList as { worktrees: unknown[] }).worktrees.push(...more);
  return b;
}

describe("the list for choosing what to review", () => {
  it("lists what there is in groups, and opens a row's review at once with Enter", async () => {
    const b = conversations(backend());
    await startPane(b);
    expect(lists()).toEqual(["Conversations with changes", "Pull requests", "Anything else"]);
    expect(titles("Conversations with changes")).toEqual(["Fix the runner"]);
    expect(rows("Conversations with changes")[0]!.props.detail).toBe("main ← papote/fix-runner");
    expect(texts()).toContain("1 commit · 2 uncommitted files");
    expect(titles("Pull requests")).toEqual(["#12 Fix the cache"]);
    expect(titles("Anything else")).toEqual(["Compare two branches…"]);
    // Nothing is read for a review before one is picked.
    expect(opens(b)).toEqual([]);
    await act(shell.one("ui-item-list", { label: "Conversations with changes" }), "activate", { key: "conv:fix-runner" });
    expect(opens(b)).toEqual([CONV]);
    const to = routes().at(-1)!;
    for (const part of ["view=review", "folder=fix-runner", "uncommitted=1", "pane=git%3Areview"]) expect(to).toContain(part);
    // The pane is the review's list now.
    expect(shell.all("ui-button").some((n) => shell.textOf(n) === "Review something else")).toBe(true);
  });

  it("opens a row on a click too, and nothing for a row with nothing to open", async () => {
    const b = conversations(backend(), [IDLE]);
    await startPane(b);
    expect(texts()).toContain("1 worktree with nothing to review is not listed.");
    await act(shell.byText("ui-button", "Show them"), "press");
    const idle = rows("Nothing to review")[0]!;
    expect([idle.props.label, idle.props.dim]).toEqual(["Idle", true]);
    expect(texts()).toContain("No changes of its own");
    await act(shell.one("ui-item-list", { label: "Nothing to review" }), "select", { key: "hidden:idle", selected: ["hidden:idle"] });
    expect(opens(b)).toEqual([]);
    await act(shell.byText("ui-button", "Hide them"), "press");
    expect(lists()).not.toContain("Nothing to review");
    await act(shell.one("ui-item-list", { label: "Pull requests" }), "select", { key: "pr:12", selected: ["pr:12"] });
    expect(opens(b)).toEqual([PR_12]);
  });

  it("lists a started review with the marks alone, then with its counts once its review is read", async () => {
    const b = backend();
    b.started = STARTED;
    await startPane(b);
    expect(titles("Started")).toEqual(["main ← feature/x"]);
    // Read after everything else, one `review.open` for it.
    expect(opens(b)).toEqual([BRANCHES]);
    expect(texts()).toContain("1 of 3 files viewed");
    expect(shell.all("ui-badge").map((n) => shell.textOf(n))).toContain("1 edited since");
    // The time of its last mark, kept up to date by the shell.
    expect(shell.all("ui-time").map((n) => n.props)).toEqual([{ at: 1_700_000_000_000, precision: "minute" }]);
    // Its row opens it, and the pane is its list, not reading it a second time.
    await act(shell.one("ui-item-list", { label: "Started" }), "activate", { key: "started:branches:main...feature/x" });
    expect(opens(b)).toEqual([BRANCHES, BRANCHES]);
  });

  it("says a part that could not be read in its group, with Retry, and draws the rest", async () => {
    const b = conversations(backend());
    let fail = true;
    const trees = b.handlers().worktrees!;
    await startPane(b, {}, {
      "review.started": () => { if (fail) throw new Error("timed out"); return { state: "ok", more: false, reviews: [{ key: "pr:12", source: PR_12, viewed: 2, last: { path: "a", at: null } }] }; },
      worktrees: (args) => { if (fail) throw new Error("timed out"); return trees(args); },
    });
    expect(texts()).toEqual(expect.arrayContaining(["Started reviews not loaded", "Worktrees not loaded"]));
    expect(lists()).toEqual(["Pull requests", "Anything else"]);
    // Nothing the person asked for: no toast.
    expect(shell.toasts()).toEqual([]);
    fail = false;
    for (const retry of shell.all("ui-button").filter((n) => shell.textOf(n) === "Retry")) await act(retry, "press");
    expect(texts()).not.toContain("Started reviews not loaded");
    expect(lists()).toEqual(["Started", "Conversations with changes", "Anything else"]);
    // The pull request under Started is not listed again under Pull requests.
    expect(titles("Started")).toEqual(["#12 Fix the cache"]);
  });

  it("keeps the rows of a list whose read failed after one that came, said not refreshed, with Retry", async () => {
    const b = conversations(backend());
    b.started = STARTED;
    const handlers = b.handlers();
    let fail = false;
    const failing = (name: string): Handler => (args) => {
      if (fail) throw new Error("timed out");
      return handlers[name]!(args);
    };
    await startPane(b, {}, { "review.started": failing("review.started"), worktrees: failing("worktrees") });
    fail = true;
    await act(shell.one("ui-icon-button", { label: "Read the list again" }), "press");
    expect(titles("Started")).toEqual(["main ← feature/x"]);
    expect(titles("Conversations with changes")).toEqual(["Fix the runner"]);
    expect(texts().filter((t) => t === STALE)).toHaveLength(2);
    fail = false;
    for (const retry of shell.all("ui-button").filter((n) => shell.textOf(n) === "Retry")) await act(retry, "press");
    expect(texts()).not.toContain(STALE);
    expect(titles("Started")).toEqual(["main ← feature/x"]);
  });

  it("keeps the nodes the person uses: a chip pressed, Show them, a list whose counts came again", async () => {
    const b = conversations(backend(), [IDLE]);
    b.started = STARTED;
    await startPane(b);
    const chip = shell.one("ui-chip", { label: "Pull requests 1" });
    await act(chip, "press");
    expect(shell.one("ui-chip", { label: "Pull requests 1" })).toMatchObject({ id: chip.id, props: { selected: true } });
    await act(shell.one("ui-chip", { label: "All" }), "press");
    const show = shell.byText("ui-button", "Show them");
    await act(show, "press");
    expect(shell.byText("ui-button", "Hide them").id).toBe(show.id);
    // Counts read again: the rows drawn again under their keys, in the same list.
    const list = shell.one("ui-item-list", { label: "Started" });
    b.reviews.set(JSON.stringify(BRANCHES), review(BRANCHES, { counts: { unreviewed: 0, reviewed: 2, modified: 1 } }));
    await act(shell.one("ui-icon-button", { label: "Read the list again" }), "press");
    expect(texts()).toContain("2 of 3 files viewed");
    expect(shell.one("ui-item-list", { label: "Started" }).id).toBe(list.id);
  });

  it("filters as the person types, the field kept, and says when nothing matches", async () => {
    await startPane(conversations(backend()));
    const field = shell.one("ui-text-field", { label: "Filter what to review" });
    expect(field.props.placeholder).toBe("Filter conversations, branches…");
    await act(field, "input", { value: "cache" });
    expect(lists()).toEqual(["Pull requests"]);
    // The branches show under All while a filter is typed.
    await act(field, "input", { value: "dev" });
    expect(titles("Branches")).toEqual(["origin/dev"]);
    await act(field, "input", { value: "zzz" });
    expect(lists()).toEqual([]);
    expect(texts()).toContain("Nothing matches the filter.");
    // Drawn in place: the field the person types in is the same node.
    expect(shell.one("ui-text-field", { label: "Filter what to review" }).id).toBe(field.id);
  });

  it("shows each chip's rows, with its count", async () => {
    await startPane(conversations(backend()));
    expect(shell.all("ui-chip").map((n) => n.props.label)).toEqual(["All", "Conversations 1", "Pull requests 1", "Branches 2"]);
    await act(shell.one("ui-chip", { label: "Pull requests 1" }), "press");
    expect(lists()).toEqual(["Pull requests"]);
    await act(shell.one("ui-chip", { label: "Branches 2" }), "press");
    expect(titles("Branches")).toEqual(["feature/x", "origin/dev"]);
    // Compare two branches is there too.
    expect(titles("Anything else")).toEqual(["Compare two branches…"]);
    expect(shell.one("ui-chip", { label: "Branches 2" }).props.selected).toBe(true);
  });

  it("counts each branch's commits to review with one call against the base its rows name", async () => {
    const asked: unknown[] = [];
    const b = backend();
    await startPane(b, {}, { "review.ahead": (args) => { asked.push(args); return { state: "ok", base: "main", ahead: { "feature/x": 2, "origin/dev": 1, main: 0 } }; } });
    await act(shell.one("ui-chip", { label: "Branches 2" }), "press");
    expect(asked).toEqual([{ base: "main" }]);
    expect(rows("Branches").map((n) => shell.textOf(n))).toEqual([expect.stringContaining("2 commits"), expect.stringContaining("1 commit")]);
  });

  it("says once, with git's reason, that the branches' commits were not counted, and nothing on each row", async () => {
    const b = backend();
    // An older git (2.38 to 2.40) is refused for ever: a row saying "not counted in time" would never change.
    b.ahead = { state: "failed", message: "Git counts the commits of every branch at once from version 2.41: update Git to see them" };
    await startPane(b);
    await act(shell.one("ui-chip", { label: "Branches 2" }), "press");
    expect(rows("Branches").map((n) => shell.textOf(n)).some((t) => t.includes("not counted"))).toBe(false);
    expect(texts().filter((t) => t.startsWith("The branches' commits are not counted"))).toEqual(["The branches' commits are not counted: Git counts the commits of every branch at once from version 2.41: update Git to see them"]);
  });

  it("says in a sentence, with what to do, that a repository with no remote has no pull requests", async () => {
    const b = conversations(backend());
    b.pulls = { state: "refused", reason: "no-remote", message: "this repository has no remote to list pull requests of" };
    await startPane(b);
    const said = "No pull requests: this repository has no remote named origin on GitHub. Add one (git remote add origin <address>) to list its pull requests.";
    expect(texts()).toContain(said);
    expect(texts()).not.toContain("this repository has no remote to list pull requests of");
  });

  it("says a started review is being counted until its count is in, never the marks' count first", async () => {
    const b = backend();
    b.started = STARTED;
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => { release = resolve; });
    const open = b.handlers()["review.open"]!;
    shell = new FakeShell({ ...b.handlers(), "review.open": async (args) => { await gate; return open(args); } });
    shell.install();
    vi.resetModules();
    await import("../views/review.ts");
    shell.holdCalls();
    shell.initReview([], {});
    await vi.waitFor(() => expect(titles("Started")).toEqual(["main ← feature/x"]));
    const row = (): string => shell.textOf(rows("Started")[0]!);
    expect(row()).toContain("Counting the files viewed…");
    expect(row()).not.toContain("1 file");
    release();
    await vi.waitFor(() => expect(row()).toMatch(/\d+ of \d+ files viewed/));
  });

  it("lists no branch without a commit the base lacks, and says why Branches is empty then", async () => {
    const b = backend();
    b.ahead = { state: "ok", base: "main", ahead: { "feature/x": 0, "origin/dev": 0 } };
    await startPane(b);
    // Counted: nothing new on them, so none is said to be under Branches.
    expect(texts().some((t) => t.includes("listed under Branches"))).toBe(false);
    await act(shell.all("ui-chip").find((n) => String(n.props.label).startsWith("Branches"))!, "press");
    expect(shell.all("ui-chip").map((n) => n.props.label)).toContain("Branches 0");
    expect(lists()).not.toContain("Branches");
    expect(texts()).toContain("2 branches have no commit the base branch lacks: nothing new to review. Commit on one, or compare two branches.");
  });

  it("says Branches not loaded with Retry when the branches could not be read, never reading them for ever", async () => {
    const b = backend();
    let fail = true;
    const list = b.handlers().branches!;
    await startPane(b, {}, { branches: (args) => { if (fail) throw new Error("timed out"); return list(args); } });
    await act(shell.all("ui-chip").find((n) => String(n.props.label).startsWith("Branches"))!, "press");
    expect(texts()).toContain("Branches not loaded");
    expect(shell.all("ui-spinner").map((n) => n.props.label)).not.toContain("Reading the branches…");
    fail = false;
    // The pane says it under the list too (reviewPane.ts), with its own Retry: either reads them again.
    await act(shell.all("ui-button").find((n) => shell.textOf(n) === "Retry")!, "press");
    expect(titles("Branches")).toEqual(["feature/x", "origin/dev"]);
    expect(texts()).not.toContain("Branches not loaded");
  });

  it("says under All that branches are listed under Branches, and Show branches shows them, the focus going to the filter", async () => {
    await startPane(conversations(backend()));
    expect(lists()).not.toContain("Branches");
    expect(texts()).toContain("2 branches to review are listed under Branches.");
    await act(shell.byText("ui-button", "Show branches"), "press");
    expect(shell.one("ui-chip", { label: "Branches 2" }).props.selected).toBe(true);
    expect(titles("Branches")).toEqual(["feature/x", "origin/dev"]);
    expect(texts()).not.toContain("2 branches to review are listed under Branches.");
    // The button pressed is gone with its line: the focus is put in the filter, not left to fall to the page.
    expect(shell.all("ui-button").filter((n) => shell.textOf(n) === "Show branches")).toEqual([]);
    expect(shell.one("ui-text-field", { label: "Filter what to review" }).props.autoFocus).toBe(true);
  });

  it("says why Branches lists no branch: all started, or none besides the base", async () => {
    const b = backend();
    b.branchList = { ...(b.branchList as object), local: [{ name: "main", head: "aaaaaaa", date: "2026-01-02T00:00:00Z" }, { name: "feature/x", current: true, head: "bbbbbbb", date: "2026-01-03T00:00:00Z" }], remote: [] };
    b.started = STARTED;
    await startPane(b);
    await act(shell.one("ui-chip", { label: "Branches 1" }), "press");
    expect(titles("Started")).toEqual(["main ← feature/x"]);
    expect(texts()).toContain("Every other branch is already under Started.");
    expect(titles("Anything else")).toEqual(["Compare two branches…"]);
    b.started = { state: "ok", more: false, reviews: [] };
    b.branchList = { ...(b.branchList as object), local: [{ name: "main", current: true, head: "aaaaaaa", date: "2026-01-02T00:00:00Z" }] };
    await act(shell.one("ui-icon-button", { label: "Read the list again" }), "press");
    expect(texts()).toContain("No branch to review besides the base branch: create one, or compare two branches.");
  });

  it("leaves out a group's note when the filter finds nothing in it", async () => {
    const b = conversations(backend());
    b.pulls = { state: "refused", reason: "not-github", message: "The remote is not on GitHub" };
    await startPane(b);
    expect(texts()).toContain("The remote is not on GitHub: there are no pull requests to list.");
    await act(shell.one("ui-text-field", { label: "Filter what to review" }), "input", { value: "uncommitted" });
    expect(texts()).not.toContain("The remote is not on GitHub: there are no pull requests to list.");
    expect(lists()).toEqual(["Conversations with changes", "Anything else"]);
  });

  it("puts the focus in its filter on /, and takes the review's keys only while the tab shows no review", async () => {
    await startPane(backend());
    expect(shell.all("ui-stack", { scope: "git.review" })).toHaveLength(1);
    shell.viewEvent("review-filter");
    await shell.settle();
    expect(shell.one("ui-text-field", { label: "Filter what to review" }).props.autoFocus).toBe(true);
  });
});

describe("the pane in use", () => {
  it("moves the tab to its page for choosing when it is shown while the tab is elsewhere in Git", async () => {
    await startPane(backend());
    expect(shell.sent("navigate")[0]).toMatchObject({ replace: true });
    expect(routes()[0]).toContain("view=review");
    expect(routes()[0]).toContain("pane=git%3Areview");
    expect(routes()[0]).not.toContain("kind=");
  });

  it("leaves the tab where it is when the tab shows a review already", async () => {
    await startPane(backend(), { view: "review", kind: "branches", base: "main", head: "feature/x" });
    expect(routes()).toEqual([]);
  });
});

describe("another folder looked at", () => {
  it("drops what the earlier folder answered, late, and lists what the new one has", async () => {
    const b = backend();
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => { release = resolve; });
    let calls = 0;
    let lateDone = false;
    const late = { state: "ok", more: false, reviews: [{ key: "branches:main...feature/x", source: BRANCHES, viewed: 1, last: { path: "a", at: null } }] };
    shell = new FakeShell({
      ...b.handlers(),
      "review.started": async () => {
        calls += 1;
        if (calls > 1) return { state: "ok", more: false, reviews: [] };
        await gate;
        lateDone = true;
        return late;
      },
    });
    shell.install();
    vi.resetModules();
    await import("../views/review.ts");
    shell.holdCalls();
    shell.initReview();
    await shell.settle();
    initView(shell, "shell.pane", { pane: "review", tab: "git", route: { tab: "git", path: [], query: { view: "review" } } }, "fix-runner", "compact");
    await vi.waitFor(() => expect(calls).toBe(2));
    release();
    await vi.waitFor(() => expect(lateDone).toBe(true));
    await vi.waitFor(async () => {
      await shell.settle();
      expect(lists()).toContain("Anything else");
    });
    expect(lists()).not.toContain("Started");
    expect(opens(b)).toEqual([]);
  });
});
