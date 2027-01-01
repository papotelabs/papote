// The quick Pull and Push buttons after the branch chip (branchQuick.ts, drawn by branchView.ts):
// when they show, what they call, their words, and the chip's widest beside them, on the main
// checkout and in a conversation's worktree.

import { afterEach, describe, expect, it, vi } from "vitest";
import type { BranchesOk } from "../shared/branches.ts";
import type { WorktreesOk } from "../shared/worktrees.ts";
import { quickButtons } from "../views/branchQuick.ts";
import { FakeShell, preload, type Handler, type Node } from "./fakeShell.ts";
import { actOn, branchChip, branchPopover, chipsRow, folderChip, folderChips, holderRow, list, startSwitcher, tipOf, w } from "./branchFixtures.ts";

await preload(() => import("../views/branch.ts"));

const kinds = (b: BranchesOk | null, more: { compact?: boolean; worktree?: boolean } = {}): string[] =>
  quickButtons(w, { b, compact: more.compact ?? false, worktree: more.worktree ?? false }).map((q) => `${q.kind} ${q.text}`);

describe("which quick buttons show", () => {
  it("shows Pull when behind and Push when ahead of the upstream, Pull first", () => {
    expect(kinds(list())).toEqual(["pull 1", "push 3"]);
    expect(kinds(list({ ahead: 0, behind: 7 }))).toEqual(["pull 7"]);
    expect(kinds(list({ ahead: 3, behind: 0 }))).toEqual(["push 3"]);
    expect(kinds(list({ ahead: 0, behind: 0 }))).toEqual([]);
  });

  it("offers Publish for a branch with no upstream and a remote, not in a worktree", () => {
    const noUpstream = list({ upstream: null, ahead: null, behind: null });
    // Its icon alone, as narrow as a count: the bar keeps the chip's name beside it.
    expect(kinds(noUpstream)).toEqual(["publish "]);
    expect(quickButtons(w, { b: noUpstream, compact: false, worktree: false })[0]?.icon).toBe("cloud-upload");
    expect(kinds({ ...noUpstream, remotes: [] })).toEqual([]);
    expect(kinds(noUpstream, { worktree: true })).toEqual([]);
    // A worktree's branch with an upstream pulls and pushes as any other.
    expect(kinds(list(), { worktree: true })).toEqual(["pull 1", "push 3"]);
  });

  it("shows none during an operation, on a detached HEAD, an unborn branch, at phone width or with no list", () => {
    expect(kinds(list({ operation: { kind: "merge", step: null, total: null, branch: null, onto: null } }))).toEqual([]);
    expect(kinds(list({ detached: true, branch: null }))).toEqual([]);
    expect(kinds(list({ unborn: true }))).toEqual([]);
    expect(kinds(list(), { compact: true })).toEqual([]);
    expect(kinds(null)).toEqual([]);
  });

  it("names each button in a sentence, counted", () => {
    const [pull, push] = quickButtons(w, { b: list({ ahead: 1, behind: 7 }), compact: false, worktree: false });
    expect(pull).toMatchObject({ icon: "arrow-down", label: "Pull 7 commits from origin/main (fast-forward only)" });
    expect(push).toMatchObject({ icon: "arrow-up", label: "Push 1 commit to origin/main" });
    const [publish] = quickButtons(w, { b: list({ upstream: null, ahead: null, behind: null }), compact: false, worktree: false });
    expect(publish?.label).toBe("Publish main to origin, tracking it from now on");
  });
});

// The view, run against the stand-in shell.
let shell: FakeShell;

afterEach(() => { vi.useRealTimers(); });

const act = (n: Node, name: string, payload: unknown = null): Promise<void> => actOn(shell, n, name, payload);
const chip = (): Node => branchChip(shell);
const pullButton = (): Node => shell.one("ui-button", { icon: "arrow-down" });
const pushButton = (): Node => shell.one("ui-button", { icon: "arrow-up" });
/** What the writes came to: the toasts but the starts (neutral), whose place they take. */
const toasts = (): string[] => shell.toasts().filter((t) => t.tone !== "neutral").map((t) => t.text);
const pushed = { ok: true, remote: "origin", branch: "main", ref: "refs/heads/main", upToDate: false, newBranch: false, upstream: "origin/main", upstreamSet: false };

describe("the quick buttons in the chip's row", () => {
  it("draw after the joined block of the branch and folder chips, each with its tooltip", async () => {
    shell = await startSwitcher({ branches: () => list() });
    const holder = holderRow(shell);
    expect(chipsRow(shell).children[0]).toBe(chip().id);
    // The two chips are one joined block; the buttons stand after it.
    expect(chipsRow(shell).children.slice(1)).toEqual([folderChip(shell).id, shell.one("ui-tooltip", { for: folderChip(shell).id }).id]);
    expect(shell.find("ui-row", (n) => n.id === holder.children[1]).children).toContain(pullButton().id);
    expect(shell.textOf(pullButton())).toBe("1");
    expect(pullButton().props).toMatchObject({ size: "small", emphasis: "low", disabled: false, label: "Pull 1 commit from origin/main (fast-forward only)" });
    expect(shell.one("ui-tooltip", { for: pullButton().id }).props.text).toBe("Pull 1 commit from origin/main (fast-forward only)");
    expect(shell.one("ui-tooltip", { for: pushButton().id }).props.text).toBe("Push 3 commits to origin/main");
  });

  it("pulls fast-forward only, with the toast of the menu's Pull", async () => {
    shell = await startSwitcher({ branches: () => list(), pull: () => ({ ok: true, branch: "main", upstream: "origin/main", pulled: 1, made: "fast-forward", list: list({ behind: 0 }) }) });
    await act(pullButton(), "press");
    expect(shell.calls.at(-1)).toEqual({ handler: "pull", args: { mode: "ff-only" } });
    expect(shell.toasts().map((t) => [t.id, t.text])).toEqual([["git-branch-pull", "Pull into main started"], ["git-branch-pull", "Pulled 1 commit from origin/main (fast-forward)"]]);
    // Level with the upstream now: Pull goes, Push stays.
    expect(shell.all("ui-button", { icon: "arrow-down" })).toHaveLength(0);
    expect(shell.textOf(pushButton())).toBe("3");
  });

  it("says a refused pull in a toast, as the menu does, the dropdown left closed", async () => {
    shell = await startSwitcher({ branches: () => list(), pull: () => ({ ok: false, reason: "diverged", message: "main and origin/main both have commits of their own" }) });
    await act(pullButton(), "press");
    expect(branchPopover(shell).props.open).toBe(false);
    expect(shell.all("ui-callout")).toEqual([]);
    expect(shell.told("danger")).toEqual(["Can't pull into main. main and origin/main both have commits of their own"]);
  });

  it("pushes, and publishes a branch with no upstream", async () => {
    shell = await startSwitcher({ branches: () => list(), push: () => ({ ...pushed, list: list({ ahead: 0 }) }) });
    await act(pushButton(), "press");
    expect(shell.calls.at(-1)).toEqual({ handler: "push", args: {} });
    expect(toasts()).toEqual(["Pushed main to origin"]);
    expect(shell.all("ui-button", { icon: "arrow-up" })).toHaveLength(0);

    shell = await startSwitcher({ branches: () => list({ upstream: null, ahead: null, behind: null }), push: () => ({ ...pushed, upstreamSet: true }) });
    const publish = shell.one("ui-button", { icon: "cloud-upload" });
    // An icon with its name and tooltip, no word: beside it the chip keeps room for the branch.
    expect(shell.textOf(publish)).toBe("");
    expect(publish.props.label).toBe("Publish main to origin, tracking it from now on");
    expect(shell.one("ui-tooltip", { for: publish.id }).props.text).toBe("Publish main to origin, tracking it from now on");
    await act(publish, "press");
    expect(shell.calls.at(-1)).toEqual({ handler: "push", args: { setUpstream: true } });
    expect(toasts()).toEqual(["Published main to origin"]);
  });

  it("greys both while a write is under way", async () => {
    let answer: (v: unknown) => void = () => {};
    shell = await startSwitcher({ branches: () => list(), push: () => new Promise((resolve) => { answer = resolve; }) });
    shell.holdCalls();
    shell.event(pushButton(), "press");
    await shell.settle();
    expect([pullButton().props.disabled, pushButton().props.disabled]).toEqual([true, true]);
    answer({ ...pushed, list: list() });
    await shell.settle();
    expect([pullButton().props.disabled, pushButton().props.disabled]).toEqual([false, false]);
  });

  it("hides them during an operation, on a detached HEAD and at phone width", async () => {
    const none = async (handlers: Record<string, Handler>, size = "regular"): Promise<void> => {
      shell = await startSwitcher(handlers, size);
      expect(shell.all("ui-button")).toHaveLength(0);
    };
    await none({ branches: () => list({ operation: { kind: "rebase", step: 1, total: 2, branch: "main", onto: "origin/main" } }) });
    await none({ branches: () => list({ detached: true, branch: null }) });
    await none({ branches: () => list() }, "compact");
    // At phone width the chip stays narrow, its counts hidden too.
    expect(chip().props.maxWidth).toBe(9.5);
    expect(shell.textOf(chip())).toBe("");
  });

  it("keeps the counts in the chip when no button carries them", async () => {
    shell = await startSwitcher({ branches: () => list({ detached: true, branch: null }) });
    expect(shell.textOf(chip())).toBe("detached");
  });
});

describe("the chip's widest in a conversation's worktree", () => {
  const branch = "papote/increase-width-f-branch-selector-also-ad";
  const trees = (): WorktreesOk => ({
    state: "ok",
    main: { branch: "main", detached: false, head: "1a2b3c4", ahead: 0, behind: 0 },
    worktrees: [{ slug: "increase-width-f-branch-selector-also-ad", path: ".papote/work/increase-width-f-branch-selector-also-ad", conversation: "c_1", title: "Increase width of branch selector", branch, ahead: 2, changed: 1, gone: false }],
    total: 1,
  });

  async function startIn(size: string): Promise<void> {
    vi.useFakeTimers({ toFake: ["Date"], now: Date.parse("2026-11-27T12:00:00Z") });
    shell = new FakeShell({ branches: () => list({ branch, upstream: null, ahead: null, behind: null }), worktrees: () => trees() });
    shell.install();
    vi.resetModules();
    await import("../views/branch.ts");
    shell.post({ t: "init", api: 1, slot: "shell.status", context: { id: "branch" }, theme: { mode: "light", tokens: {} }, locale: "en", size, worktree: "increase-width-f-branch-selector-also-ad" });
    await shell.settle();
    expect(shell.refused).toEqual([]);
  }

  it("is as wide as on the main checkout, and narrow at phone width", async () => {
    await startIn("regular");
    // The branch alone is the label, the part the chip cuts, with the lock of a worktree's branch.
    expect(chip().props).toMatchObject({ label: branch, minWidth: 12, maxWidth: 12, icon: "lock", tone: "neutral" });
    // Cut at that width, the name is whole in its tooltip.
    expect(tipOf(shell, chip()).startsWith(branch)).toBe(true);
    // Which folder it is, the folder chip says: its slug, cut sooner, the conversation's title in its tooltip.
    expect(folderChip(shell).props).toMatchObject({ label: "increase-width-f-branch-selector-also-ad", maxWidth: 12, tone: "primary" });
    expect(tipOf(shell, folderChip(shell))).toContain("“Increase width of branch selector”");
    // Its commits ahead of its base stay in the chip; no Publish beside it.
    expect(shell.textOf(chip())).toBe("↑2");
    expect(shell.all("ui-button")).toHaveLength(0);
    // At phone width the bar has room for one chip: the branch's, narrow, in the accent of a worktree.
    await startIn("compact");
    expect(chip().props).toMatchObject({ label: branch, maxWidth: 9.5, icon: "lock", tone: "primary" });
    expect(folderChips(shell)).toEqual([]);
  });
});
