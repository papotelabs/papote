// Pull and Push in the branch selector's dropdown, beside Fetch (branchQuick.ts `syncButtons`,
// drawn by branchSync.ts): which can run and why one cannot, by the quick buttons' rules, and the
// view against a stand-in shell: the same writes and toasts as the quick buttons and the menu, on
// the main checkout and in a conversation's worktree, where they still work.

import { afterEach, describe, expect, it, vi } from "vitest";
import type { BranchesOk } from "../shared/branches.ts";
import { syncButtons } from "../views/branchQuick.ts";
import { preload, type FakeShell, type Handler, type Node } from "./fakeShell.ts";
import { actOn, branchChip, branchPopover, list, local, startSwitcher, w } from "./branchFixtures.ts";
import { startSelectors, trees, worktreeBranches } from "./worktreeFixtures.ts";

await preload(() => import("../views/branch.ts"));

/** `Pull ↓1 (on)`, `Push (off)`: each button's words and whether it can run. */
const faces = (b: BranchesOk, idle = true): string[] => syncButtons(w, b, idle).map((s) => `${s.text} (${s.why === null ? "on" : "off"})`);
const whys = (b: BranchesOk, idle = true): (string | null)[] => syncButtons(w, b, idle).map((s) => s.why);
const noUpstream = { upstream: null, ahead: null, behind: null };

describe("which of Pull and Push can run", () => {
  it("pulls while behind and pushes while ahead, each named as its quick button", () => {
    const [pull, push] = syncButtons(w, list(), true);
    expect(pull).toEqual({ kind: "pull", icon: "arrow-down", text: "Pull ↓1", label: "Pull 1 commit from origin/main (fast-forward only)", why: null });
    expect(push).toEqual({ kind: "push", icon: "arrow-up", text: "Push ↑3", label: "Push 3 commits to origin/main", why: null });
    expect(faces(list({ ahead: 0, behind: 7 }))).toEqual(["Pull ↓7 (on)", "Push (off)"]);
    expect(faces(list({ ahead: 2, behind: 0 }))).toEqual(["Pull (off)", "Push ↑2 (on)"]);
  });

  it("says there is nothing to do when the branch is level with its upstream", () => {
    expect(faces(list({ ahead: 0, behind: 0 }))).toEqual(["Pull (off)", "Push (off)"]);
    expect(whys(list({ ahead: 0, behind: 0 }))).toEqual(["Nothing to pull from origin/main as of the last fetch.", "Nothing to push to origin/main."]);
  });

  it("offers Publish for a branch with no upstream, and says why Pull is off", () => {
    const [pull, publish] = syncButtons(w, list(noUpstream), true);
    expect(pull).toMatchObject({ text: "Pull", label: null, why: "Pull is off: main has no upstream branch yet. Publish it first." });
    expect(publish).toEqual({ kind: "publish", icon: "arrow-up", text: "Publish branch", label: "Publish main to origin, tracking it from now on", why: null });
    // No remote to publish to: neither can run, for one reason.
    expect(faces(list({ ...noUpstream, remotes: [] }))).toEqual(["Pull (off)", "Push (off)"]);
    expect(new Set(whys(list({ ...noUpstream, remotes: [] })))).toEqual(new Set(["Pull and Push are off: this repository has no remote."]));
  });

  it("pushes again a branch whose upstream is gone, and pulls nothing from it", () => {
    const gone = list({ ahead: null, behind: null, local: [local("main", { current: true, upstreamGone: true })] });
    const [pull, push] = syncButtons(w, gone, true);
    expect(pull.why).toBe("Pull is off: the upstream origin/main is gone from the remote. Push makes it again.");
    expect(push).toMatchObject({ kind: "push", text: "Push", label: "Push main to origin/main again", why: null });
  });

  it("turns both off, for one reason, during a write, an operation, on a detached HEAD or a branch with no commit", () => {
    const off = (b: BranchesOk, idle = true): string => {
      expect(faces(b, idle)).toEqual(["Pull (off)", "Push (off)"]);
      const [pull, push] = whys(b, idle);
      expect(pull).toBe(push);
      return String(pull);
    };
    expect(off(list(), false)).toBe("A Git action is under way: Pull and Push are back once it ends.");
    expect(off(list({ operation: { kind: "rebase", step: 1, total: 2, branch: "main", onto: null } }))).toBe("Pull and Push are off until the rebase in progress is continued or aborted.");
    expect(off(list({ detached: true, branch: null }))).toBe("Pull and Push are off: HEAD is detached, on no branch.");
    expect(off(list({ unborn: true }))).toBe("Pull and Push are off: this branch has no commit yet.");
  });
});

// The view, run against the stand-in shell.
let shell: FakeShell;

afterEach(() => { vi.useRealTimers(); });

const act = (n: Node, name: string, payload: unknown = null): Promise<void> => actOn(shell, n, name, payload);
const openIt = (): Promise<void> => act(branchChip(shell), "press");
/** The dropdown's row of Fetch, Pull and Push: the one that holds Fetch. */
const syncRow = (): Node => shell.find("ui-row", (n) => n.children.includes(shell.byText("ui-button", "Fetch").id));
const buttons = (): Node[] => syncRow().children.map((id) => shell.nodes.get(id) as Node).filter((n) => n.tag === "ui-button");
const button = (text: string): Node => buttons().find((n) => shell.textOf(n) === text) as Node;
const shown = (): string[] => buttons().map((n) => `${shell.textOf(n)}${n.props.disabled === true ? " (off)" : ""}`);
/** What the writes came to: the toasts but the starts (neutral), whose place they take. */
const toasts = (): string[] => shell.toasts().filter((t) => t.tone !== "neutral").map((t) => t.text);
const pushed = { ok: true, remote: "origin", branch: "main", ref: "refs/heads/main", upToDate: false, newBranch: false, upstream: "origin/main", upstreamSet: false };
const pulled = { ok: true, branch: "main", upstream: "origin/main", pulled: 1, made: "fast-forward" };

describe("Pull and Push in the dropdown", () => {
  it("stand beside Fetch, each with its tooltip, and when the remote was last fetched under them", async () => {
    shell = await startSwitcher({ branches: () => list() });
    await openIt();
    expect(shown()).toEqual(["Fetch", "Pull ↓1", "Push ↑3"]);
    expect(button("Pull ↓1").props).toMatchObject({ emphasis: "low", icon: "arrow-down", label: "Pull 1 commit from origin/main (fast-forward only)" });
    expect(shell.one("ui-tooltip", { for: button("Pull ↓1").id }).props.text).toBe("Pull 1 commit from origin/main (fast-forward only)");
    expect(shell.one("ui-tooltip", { for: button("Push ↑3").id }).props.text).toBe("Push 3 commits to origin/main");
    expect(shell.text()).toContain("origin · fetched 12 min. ago");
    expect(shell.text()).not.toContain("Nothing to pull");
  });

  it("pulls fast-forward only and pushes, with the toasts of the quick buttons, the dropdown left open", async () => {
    let level: Partial<BranchesOk> = {};
    shell = await startSwitcher({
      branches: () => list(level),
      pull: () => { level = { ...level, behind: 0 }; return { ...pulled, list: list(level) }; },
      push: () => { level = { ...level, ahead: 0 }; return { ...pushed, list: list(level) }; },
    });
    await openIt();
    await act(button("Pull ↓1"), "press");
    expect(shell.calls.at(-1)).toEqual({ handler: "pull", args: { mode: "ff-only" } });
    expect(shell.toasts().map((t) => [t.id, t.text])).toEqual([["git-branch-pull", "Pull into main started"], ["git-branch-pull", "Pulled 1 commit from origin/main (fast-forward)"]]);
    expect(branchPopover(shell).props.open).toBe(true);
    // Level with the upstream now: Pull is off and says why; Push is still to do.
    expect(shown()).toEqual(["Fetch", "Pull (off)", "Push ↑3"]);
    expect(shell.text()).toContain("Nothing to pull from origin/main as of the last fetch.");
    expect(shell.all("ui-tooltip", { text: "Pull 1 commit from origin/main (fast-forward only)" })).toEqual([]);
    await act(button("Push ↑3"), "press");
    expect(shell.calls.at(-1)).toEqual({ handler: "push", args: {} });
    expect(toasts().at(-1)).toBe("Pushed main to origin");
    expect(shown()).toEqual(["Fetch", "Pull (off)", "Push (off)"]);
    expect(shell.text()).toContain("Nothing to push to origin/main.");
    // The quick buttons beside the chip went with the counts.
    expect(shell.all("ui-button", { size: "small", icon: "arrow-up" })).toEqual([]);
  });

  it("publishes a branch with no upstream", async () => {
    shell = await startSwitcher({ branches: () => list(noUpstream), push: () => ({ ...pushed, upstreamSet: true, list: list() }) });
    await openIt();
    expect(shown()).toEqual(["Fetch", "Pull (off)", "Publish branch"]);
    expect(shell.text()).toContain("Pull is off: main has no upstream branch yet. Publish it first.");
    await act(button("Publish branch"), "press");
    expect(shell.calls.at(-1)).toEqual({ handler: "push", args: { setUpstream: true } });
    expect(toasts()).toEqual(["Published main to origin"]);
    expect(shown()).toEqual(["Fetch", "Pull ↓1", "Push ↑3"]);
  });

  it("says a refused pull in a toast, as the quick button does", async () => {
    shell = await startSwitcher({ branches: () => list(), pull: () => ({ ok: false, reason: "diverged", message: "main and origin/main both have commits of their own" }) });
    await openIt();
    await act(button("Pull ↓1"), "press");
    expect(shell.told("danger")).toEqual(["Can't pull into main. main and origin/main both have commits of their own"]);
    expect(shown()).toEqual(["Fetch", "Pull ↓1", "Push ↑3"]);
  });

  it("turns the three off while a write is under way, and says why once", async () => {
    let answer: (v: unknown) => void = () => {};
    shell = await startSwitcher({ branches: () => list(), push: () => new Promise((resolve) => { answer = resolve; }) });
    await openIt();
    const made = buttons().map((n) => n.id);
    shell.holdCalls();
    shell.event(button("Push ↑3"), "press");
    await shell.settle();
    expect(shown()).toEqual(["Fetch (off)", "Pull (off)", "Push (off)"]);
    // The buttons are the same nodes, turned off: the one pressed keeps the focus, and Escape still closes.
    expect(buttons().map((n) => n.id)).toEqual(made);
    const why = "A Git action is under way: Pull and Push are back once it ends.";
    expect(shell.all("ui-text").filter((n) => shell.textOf(n) === why)).toHaveLength(1);
    answer({ ...pushed, list: list() });
    await shell.settle();
    expect(shown()).toEqual(["Fetch", "Pull ↓1", "Push ↑3"]);
    expect(shell.text()).not.toContain(why);
    expect(buttons().map((n) => n.id)).toEqual(made);
    // Closed, they go with the dropdown; opened again, they are made anew.
    await openIt();
    expect(shell.all("ui-button", { icon: "refresh-cw" })).toEqual([]);
    await openIt();
    expect(shown()).toEqual(["Fetch", "Pull ↓1", "Push ↑3"]);
    expect(buttons().map((n) => n.id)).not.toEqual(made);
  });

  it("keeps Fetch on and turns Pull and Push off during a rebase and with no remote", async () => {
    shell = await startSwitcher({ branches: () => list({ operation: { kind: "rebase", step: 2, total: 5, branch: null, onto: null } }) });
    await openIt();
    expect(shown()).toEqual(["Fetch", "Pull (off)", "Push (off)"]);
    expect(shell.text()).toContain("Pull and Push are off until the rebase in progress is continued or aborted.");
    // Its tooltip says why too, for a button that kept the focus; a press that came all the same does nothing.
    expect(shell.one("ui-tooltip", { for: button("Pull").id }).props.text).toBe("Pull and Push are off until the rebase in progress is continued or aborted.");
    await act(button("Pull"), "press");
    await act(button("Push"), "press");
    expect(shell.calls.some((c) => c.handler === "pull" || c.handler === "push")).toBe(false);
    shell = await startSwitcher({ branches: () => list({ ...noUpstream, remotes: [] }) });
    await openIt();
    expect(shown()).toEqual(["Fetch (off)", "Pull (off)", "Push (off)"]);
    expect(shell.text()).toContain("no remote");
    expect(shell.text()).toContain("Pull and Push are off: this repository has no remote.");
  });
});

describe("Pull and Push in a conversation's worktree", () => {
  const start = async (handlers: Record<string, Handler>): Promise<void> => {
    shell = await startSelectors({ worktrees: () => trees(), ...handlers }, "fix-runner");
    await openIt();
  };

  it("pull and push the worktree's own branch, in its folder: they switch nothing", async () => {
    const tracked = { upstream: "origin/papote/fix-runner", ahead: 2, behind: 1 };
    await start({
      branches: () => worktreeBranches(tracked),
      pull: () => ({ ...pulled, branch: "papote/fix-runner", upstream: "origin/papote/fix-runner", list: null }),
      push: () => ({ ...pushed, branch: "papote/fix-runner", list: null }),
    });
    // The branch is locked, its rows off; the three under them are not.
    expect(shell.one("ui-callout").props.title).toBe("Branch locked in this worktree");
    expect(shown()).toEqual(["Fetch", "Pull ↓1", "Push ↑2"]);
    await act(button("Pull ↓1"), "press");
    expect(shell.calls.at(-1)).toEqual({ handler: "pull", args: { mode: "ff-only", folder: "fix-runner" } });
    await act(button("Push ↑2"), "press");
    expect(shell.calls.at(-1)).toEqual({ handler: "push", args: { folder: "fix-runner" } });
    expect(toasts()).toEqual(["Pulled 1 commit from origin/papote/fix-runner (fast-forward)", "Pushed papote/fix-runner to origin"]);
    expect(shell.calls.some((c) => c.handler.startsWith("branch."))).toBe(false);
  });

  it("offers Publish there in the dropdown, though no quick button stands beside the chip", async () => {
    await start({ branches: () => worktreeBranches(), push: () => ({ ...pushed, branch: "papote/fix-runner", upstreamSet: true, list: null }) });
    expect(shown()).toEqual(["Fetch", "Pull (off)", "Publish branch"]);
    // The quick buttons are small: none beside the chip of a worktree with no upstream.
    expect(shell.all("ui-button", { size: "small", icon: "arrow-up" })).toEqual([]);
    await act(button("Publish branch"), "press");
    expect(shell.calls.at(-1)).toEqual({ handler: "push", args: { setUpstream: true, folder: "fix-runner" } });
    expect(toasts()).toEqual(["Published papote/fix-runner to origin"]);
  });
});
