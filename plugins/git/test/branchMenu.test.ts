// The branch chip's right-click menu (Fetch, Pull and its three ways, Push or Publish, New branch…,
// Refresh) against a stand-in shell, and what a pull and a push answer: their checks and words.

import { afterEach, describe, expect, it, vi } from "vitest";
import { asPulled } from "../shared/branches.ts";
import type { Pushed } from "../shared/types.ts";
import { refusalBox } from "../views/branchModel.ts";
import { pulledWords, pushedWords } from "../views/branchPanels.ts";
import type { FakeShell, Handler, Node } from "./fakeShell.ts";
import { actOn, branchChip, branchPopover, folderChip, folderPopover, list, startSwitcher, w } from "./branchFixtures.ts";

let shell: FakeShell;

async function start(handlers: Record<string, Handler>): Promise<void> {
  shell = await startSwitcher(handlers);
}

const act = (n: Node, name: string, payload: unknown = null): Promise<void> => actOn(shell, n, name, payload);

afterEach(() => { vi.useRealTimers(); });

const chip = (): Node => branchChip(shell);
const popover = (): Node => branchPopover(shell);
const openIt = (): Promise<void> => act(chip(), "press");
/** The Review entry on main when it has nothing to compare: why, in its label. */
const SAME = "Review: main is the base branch and has no commits to push";

describe("the chip's right-click menu", () => {
  const entries = (): string[] => shell.all("ui-menu-item").map((n) => `${String(n.props.label)}${n.props.disabled === true ? " (off)" : ""}`);
  const item = (label: string): Node => shell.one("ui-menu-item", { label });
  // The chip's holder is the first row of the tree; the dropdown draws rows of its own.
  const rightClick = (): Promise<void> => act(shell.all("ui-row")[0] as Node, "contextmenu", { x: 10, y: 20, via: "mouse" });

  it("offers Fetch, Pull with its three ways, Push, New branch and Refresh", async () => {
    await start({ branches: () => list() });
    await rightClick();
    expect(shell.one("ui-menu").props).toMatchObject({ open: true, at: { x: 10, y: 20 } });
    expect(entries()).toEqual(["Fetch", "Pull ↓1", "Fast-forward only", "Merge", "Rebase", "Push ↑3", "Review main…", "New branch…", "Refresh"]);
  });

  it("reviews the base branch against its upstream while it has commits to push, and says why not once it has none", async () => {
    let ahead = 2;
    await start({ branches: () => list({ ahead }) });
    await rightClick();
    await act(item("Review main…"), "select");
    await vi.waitFor(() => expect(shell.sent("navigate")).toHaveLength(1));
    const route = String(shell.sent("navigate")[0]?.route);
    expect(Object.fromEntries(new URLSearchParams(route.slice(route.indexOf("?"))))).toMatchObject({ view: "review", kind: "branches", base: "origin/main", head: "main" });
    ahead = 0;
    const reads = (): number => shell.calls.filter((c) => c.handler === "branches").length;
    const before = reads();
    await rightClick();
    await act(item("Refresh"), "select");
    await vi.waitFor(() => expect(reads()).toBe(before + 1));
    await rightClick();
    expect(item(SAME).props.disabled).toBe(true);
  });

  it("opens the Review of another branch against the default branch, the pair filled in", async () => {
    await start({ branches: () => list({ branch: "release/0.4", upstream: null, ahead: null, behind: null }) });
    await rightClick();
    expect(entries()).toContain("Review release/0.4…");
    await act(item("Review release/0.4…"), "select");
    expect(shell.all("ui-menu")).toHaveLength(0);
    await vi.waitFor(() => expect(shell.sent("navigate")).toHaveLength(1));
    const route = String(shell.sent("navigate")[0]?.route);
    expect(Object.fromEntries(new URLSearchParams(route.slice(route.indexOf("?"))))).toEqual({ view: "review", kind: "branches", base: "main", head: "release/0.4", pane: "git:review" });
  });

  it("offers no Review on a detached HEAD, and says why in its label", async () => {
    await start({ branches: () => list({ branch: null, detached: true }) });
    await rightClick();
    expect(item("Review: HEAD is detached, no branch to review").props.disabled).toBe(true);
  });

  it("pulls the way chosen, closes, and says a refusal in a toast, the dropdown left closed", async () => {
    let refuse = false;
    await start({
      branches: () => list(),
      pull: () => (refuse ? { ok: false, reason: "diverged", message: "main and origin/main both have commits of their own" } : { ok: true, branch: "main", upstream: "origin/main", pulled: 1, made: "merge", list: list({ behind: 0 }) }),
    });
    await rightClick();
    await act(item("Merge"), "select");
    expect(shell.calls.at(-1)).toEqual({ handler: "pull", args: { mode: "merge" } });
    expect(shell.all("ui-menu")).toHaveLength(0);
    expect(popover().props.open).toBe(false);
    refuse = true;
    await rightClick();
    await act(item("Rebase"), "select");
    expect(shell.calls.at(-1)).toEqual({ handler: "pull", args: { mode: "rebase" } });
    expect(popover().props.open).toBe(false);
    expect(shell.all("ui-callout")).toEqual([]);
    // The refusal took the place of the pull's start.
    expect(shell.toasts().slice(-2).map((t) => [t.id, t.tone, t.text])).toEqual([
      ["git-branch-pull", "neutral", "Pull into main started"],
      ["git-branch-pull", "danger", "Can't pull into main. main and origin/main both have commits of their own"],
    ]);
  });

  it("publishes a branch with no upstream, and greys Pull", async () => {
    await start({ branches: () => list({ upstream: null, ahead: null, behind: null }), push: () => ({ ok: true, remote: "origin", branch: "main", ref: "refs/heads/main", upToDate: false, newBranch: true, upstream: "origin/main", upstreamSet: true }) });
    await rightClick();
    expect(entries()).toEqual(["Fetch", "Pull (off)", "Publish branch", `${SAME} (off)`, "New branch…", "Refresh"]);
    await act(item("Publish branch"), "select");
    expect(shell.calls.at(-1)).toEqual({ handler: "push", args: { setUpstream: true } });
    expect(toasts()).toEqual(["Published main to origin"]);
  });

  /** What the writes came to: the toasts but the starts (neutral), whose place they take. */
  const toasts = (): string[] => shell.toasts().filter((t) => t.tone !== "neutral").map((t) => t.text);
  const pushed = (more: Record<string, unknown> = {}) => ({ ok: true, remote: "origin", branch: "main", ref: "refs/heads/main", upToDate: false, newBranch: false, upstream: "origin/main", upstreamSet: false, list: list({ ahead: 0 }), ...more });

  it("says in a toast what a pull and a push came to", async () => {
    let pulled = 2;
    let upToDate = false;
    await start({
      branches: () => list(),
      pull: () => ({ ok: true, branch: "main", upstream: "origin/main", pulled, made: pulled === 0 ? null : "rebase", list: list({ behind: 0 }) }),
      push: () => pushed({ upToDate }),
    });
    await rightClick();
    await act(item("Rebase"), "select");
    expect(toasts()).toEqual(["Pulled 2 commits from origin/main (rebased)"]);
    pulled = 0;
    await rightClick();
    await act(item("Merge"), "select");
    pulled = 1;
    await rightClick();
    await act(item("Fast-forward only"), "select");
    expect(toasts().slice(1)).toEqual(["main is up to date with origin/main", "Pulled 1 commit from origin/main (rebased)"]);
    await rightClick();
    await act(item("Push ↑3"), "select");
    expect(shell.calls.at(-1)).toEqual({ handler: "push", args: {} });
    upToDate = true;
    await rightClick();
    await act(item("Push"), "select");
    expect(toasts().slice(3)).toEqual(["Pushed main to origin", "main is already on origin"]);
  });

  it("fetches from the menu with a toast, and says a refusal in one", async () => {
    let refuse = false;
    await start({
      branches: () => list(),
      fetch: () => (refuse
        ? { ok: false, reason: "host-not-granted", message: "403", remote: "origin" }
        : { ok: true, remote: "origin", new: [], updated: [], gone: [], behind: [], list: list() }),
    });
    await rightClick();
    await act(item("Fetch"), "select");
    expect(shell.told()).toEqual(["Fetch of origin started", "✓ Fetched origin just now: nothing new"]);
    expect(popover().props.open).toBe(false);
    refuse = true;
    await rightClick();
    await act(item("Fetch"), "select");
    expect(popover().props.open).toBe(false);
    expect(shell.told("danger")).toEqual(["Can't fetch origin. This remote's host is not in Git's network permission: only github.com, local folders and the hosts you grant are reached."]);
    expect(new Set(shell.toasts().map((t) => t.id))).toEqual(new Set(["git-branch-fetch"]));
  });

  it("says a push refused in a toast, with the backend's sentence", async () => {
    await start({ branches: () => list(), push: () => ({ ok: false, reason: "no-remote", message: "no remote to push to" }) });
    await rightClick();
    await act(item("Push ↑3"), "select");
    expect(popover().props.open).toBe(false);
    expect(shell.all("ui-callout")).toEqual([]);
    expect(shell.toasts().map((t) => [t.id, t.tone, t.text])).toEqual([
      ["git-branch-push", "neutral", "Push of main started"],
      ["git-branch-push", "danger", "Can't push main. no remote to push to"],
    ]);
    expect(shell.toasts().at(-1)).toMatchObject({ cause: "no remote to push to" });
  });

  it("says a pull stopped by conflicts in a toast, with the way to Changes to resolve them", async () => {
    await start({ branches: () => list(), pull: () => ({ ok: false, reason: "conflicts", message: "CONFLICT" }) });
    await rightClick();
    await act(item("Merge"), "select");
    expect(shell.toasts().at(-1)).toMatchObject({
      tone: "danger",
      text: "Can't pull into main. The pull stopped on conflicts: resolve them in Changes, or abort it in a terminal. CONFLICT",
      action: { label: "Open Git › Changes" },
    });
  });

  it("says a pull or push whose answer is not one in a toast", async () => {
    await start({ branches: () => list(), pull: () => ({ ok: "maybe" }), push: () => "nope" });
    await rightClick();
    await act(item("Merge"), "select");
    expect(popover().props.open).toBe(false);
    // Said once: no "git refused:" before a sentence that says it already.
    expect(toasts()).toEqual(["Can't pull into main. Git's backend answered something this view cannot read"]);
  });

  it("says a refused push to a remote that is not https in a short toast, the whole why its cause", async () => {
    const why = "Git pushes only to https remotes, and origin has the push URL ./remote.git: a push to a local folder would run that repository's hooks as you, outside Papote's sandbox. Push it in a terminal";
    await start({ branches: () => list({ upstream: null, ahead: null, behind: null }), push: () => ({ ok: false, reason: "not-https", remote: "origin", message: why }) });
    await rightClick();
    await act(item("Publish branch"), "select");
    expect(shell.toasts().at(-1)).toMatchObject({ tone: "danger", text: "Can't push main. Git pushes only to https remotes, and origin is not one: push it in a terminal.", cause: why });
  });

  it("says a fetch from an address that is no repository once, in the backend's words", async () => {
    const said = "origin points to ./gone.git, which is not a Git repository: correct its address in a terminal (git remote set-url origin <address>), then try again";
    await start({ branches: () => list(), fetch: () => ({ ok: false, reason: "bad-remote", remote: "origin", message: said }) });
    await rightClick();
    await act(item("Fetch"), "select");
    expect(toasts()).toEqual([`Can't fetch origin. ${said}`]);
  });

  it("opens New branch… in the dropdown on its name field, and Refresh reads the list again", async () => {
    await start({ branches: () => list() });
    await rightClick();
    await act(item("New branch…"), "select");
    expect(shell.all("ui-menu")).toHaveLength(0);
    expect(popover().props.open).toBe(true);
    expect(shell.text()).toContain("New branch, from main at 4e1c2a9");
    const reads = (): number => shell.calls.filter((c) => c.handler === "branches").length;
    const before = reads();
    await rightClick();
    await act(item("Refresh"), "select");
    expect(reads()).toBe(before + 1);
  });

  it("takes the menu away when it closes, and shows one at a time, closing the dropdowns", async () => {
    await start({ branches: () => list(), worktrees: () => null });
    await rightClick();
    await act(shell.one("ui-menu"), "close");
    expect(shell.all("ui-menu")).toHaveLength(0);
    await openIt();
    expect(popover().props.open).toBe(true);
    await rightClick();
    expect(popover().props.open).toBe(false);
    await rightClick();
    expect(shell.all("ui-menu")).toHaveLength(1);
    // The folder's dropdown takes the menu's place, and the menu the folder dropdown's.
    await act(folderChip(shell), "press");
    expect([shell.all("ui-menu").length, folderPopover(shell).props.open]).toEqual([0, true]);
    await rightClick();
    expect([shell.all("ui-menu").length, folderPopover(shell).props.open]).toEqual([1, false]);
  });

  it("greys what cannot run: during a rebase and with no remote, New branch too", async () => {
    await start({ branches: () => list({ operation: { kind: "rebase", step: 2, total: 5, branch: null, onto: null } }) });
    await rightClick();
    // Review only reads: it stays on.
    expect(entries()).toEqual(["Fetch", "Pull (off)", "Push ↑3 (off)", "Review main…", "New branch… (off)", "Refresh"]);
    await act(item("Pull"), "select");
    expect(shell.calls.some((c) => c.handler === "pull")).toBe(false);
  });

  it("greys Fetch with no remote, and Push on a branch with no upstream and no remote to publish to", async () => {
    await start({ branches: () => list({ upstream: null, ahead: null, behind: null, remotes: [] }) });
    await rightClick();
    expect(entries()).toEqual(["Fetch (off)", "Pull (off)", "Publish branch (off)", `${SAME} (off)`, "New branch…", "Refresh"]);
  });

  it("names Pull and Push plainly when the branch is level with its upstream", async () => {
    await start({ branches: () => list({ ahead: 0, behind: 0 }) });
    await rightClick();
    expect(entries().filter((e) => /^(Pull|Push)/.test(e))).toEqual(["Pull", "Push"]);
  });
});

describe("what a pull and a push answer", () => {
  it("reads a pull's answer, its refusal, and a how it does not know as none", () => {
    expect(asPulled({ ok: true, branch: "main", upstream: "origin/main", pulled: 2, made: "merge", list: list() })).toMatchObject({ made: "merge", pulled: 2 });
    expect(asPulled({ ok: true, branch: "main", upstream: "origin/main", pulled: 0, made: "squash", list: null })).toEqual({ ok: true, branch: "main", upstream: "origin/main", pulled: 0, made: null, list: null });
    expect(asPulled({ ok: false, reason: "diverged", message: "m" })).toMatchObject({ ok: false, reason: "diverged" });
    expect(asPulled({ ok: true, branch: "main", upstream: "origin/main" })).toBeNull();
    expect(asPulled({ ok: "yes" })).toBeNull();
    expect(asPulled(null)).toBeNull();
  });

  it("words a pull and a push that worked", () => {
    const pulled = (n: number, made: "fast-forward" | "merge" | "rebase" | null) => pulledWords(w, { ok: true, branch: "main", upstream: "origin/main", pulled: n, made, list: null });
    expect(pulled(0, null)).toBe("main is up to date with origin/main");
    expect(pulled(1, "fast-forward")).toBe("Pulled 1 commit from origin/main (fast-forward)");
    expect(pulled(3, "merge")).toBe("Pulled 3 commits from origin/main (merged)");
    expect(pulled(2, null)).toBe("Pulled 2 commits from origin/main (fast-forward)");
    const push = (more: Partial<Pushed>) => pushedWords(w, { ok: true, remote: "origin", branch: "main", ref: "refs/heads/main", upToDate: false, newBranch: false, upstream: "origin/main", upstreamSet: false, ...more });
    expect(push({})).toBe("Pushed main to origin");
    expect(push({ upstreamSet: true })).toBe("Published main to origin");
    expect(push({ upToDate: true })).toBe("main is already on origin");
  });

  it("explains a pull's conflicts, and leaves a pull's or a push's no-remote to the backend's sentence", () => {
    const conflicts = refusalBox(w, { kind: "pull", target: "main" }, { ok: false, reason: "conflicts", message: "CONFLICT" });
    expect(conflicts.text).toContain("The pull stopped on conflicts");
    const noRemote = { ok: false, reason: "no-remote", message: "nothing to push to" } as const;
    expect(refusalBox(w, { kind: "push", target: "main" }, noRemote).text).toBe("nothing to push to");
    expect(refusalBox(w, { kind: "pull", target: "main" }, noRemote).text).toBe("nothing to push to");
    expect(refusalBox(w, { kind: "fetch", target: "origin" }, noRemote).text).not.toBe("nothing to push to");
  });
});
