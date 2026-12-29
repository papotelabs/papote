// What the tests of a conversation's worktree share (worktree.test.ts, folder.test.ts): the
// `worktrees` and `branches` answers of a repository with worktrees, and a view started against the
// stand-in shell on the main checkout or on a worktree.

import { expect, vi } from "vitest";
import type { BranchesOk, LocalBranch } from "../shared/branches.ts";
import type { WorktreeRow, WorktreesOk } from "../shared/worktrees.ts";
import { FakeShell, type Handler } from "./fakeShell.ts";

export function row(more: Partial<WorktreeRow> = {}): WorktreeRow {
  return { slug: "fix-runner", path: ".papote/work/fix-runner", conversation: "c_1", title: "Fix runner restart", branch: "papote/fix-runner", ahead: 3, changed: 5, gone: false, ...more };
}

export function trees(more: Partial<WorktreesOk> = {}): WorktreesOk {
  const worktrees = [
    row(),
    row({ slug: "blame", path: ".papote/work/blame", conversation: "c_2", title: "Blame gutter colours", branch: "papote/blame", ahead: 4, changed: 0 }),
    row({ slug: "old", path: ".papote/work/old", conversation: null, title: null, branch: null, ahead: null, changed: null, gone: true }),
    row({ slug: null, path: "hand", conversation: null, title: null, branch: "side", ahead: null, changed: 1 }),
  ];
  return { state: "ok", main: { branch: "develop", detached: false, head: "4e1c2a9", ahead: 2, behind: 1 }, worktrees, total: worktrees.length, ...more };
}

function local(name: string, more: Partial<LocalBranch> = {}): LocalBranch {
  return { name, current: false, head: "1a2b3c4", date: "2026-11-26T10:00:00Z", upstream: `origin/${name}`, upstreamGone: false, ahead: 0, behind: 0, worktree: null, ...more };
}

/** The branches no worktree holds: with these alone the repository has no conversation's worktree. */
export const FREE: LocalBranch[] = [local("develop", { current: true, head: "4e1c2a9", date: "2026-11-27T10:00:00Z", ahead: 2, behind: 1 }), local("main")];
/** The branch the worktree `fix-runner` has checked out, as the main checkout's list has it. */
export const HELD: LocalBranch = local("papote/fix-runner", { upstream: null, ahead: null, behind: null, worktree: { path: ".papote/work/fix-runner", inWorkspace: true, papote: true, slug: "fix-runner" } });

/** The main checkout's branch list, a conversation's worktree holding one branch. */
export function branches(more: Partial<BranchesOk> = {}): BranchesOk {
  return {
    state: "ok", branch: "develop", detached: false, unborn: false, head: "4e1c2a9", upstream: "origin/develop", ahead: 2, behind: 1, dirty: false, operation: null,
    local: [...FREE, HELD],
    localTotal: 3, remote: [], remoteTotal: 0, remotes: [{ name: "origin", url: "https://github.com/x/y", lastFetch: null }],
    ...more,
  };
}

/** The branch list as the worktree `fix-runner` has it: its own branch current, the main checkout's held there. */
export function worktreeBranches(more: Partial<BranchesOk> = {}): BranchesOk {
  const main = { path: "", inWorkspace: true, papote: false, slug: null };
  return branches({
    branch: "papote/fix-runner", upstream: null, ahead: null, behind: null,
    local: [{ ...HELD, current: true, worktree: null }, local("develop", { worktree: main }), local("main")],
    ...more,
  });
}

/** `init` as the shell sends it, with the worktree looked at; sent again, it is the environment's change. */
export function initView(shell: FakeShell, slot: string, context: Record<string, unknown>, worktree: string | null, size = "regular"): void {
  shell.post({ t: "init", api: 1, slot, context, theme: { mode: "light", tokens: {} }, locale: "en", size, worktree });
}

/** The view module at `view` (a path from this folder) started on a new stand-in shell that looks at `worktree`. */
export async function startView(view: string, handlers: Record<string, Handler>, slot: string, context: Record<string, unknown>, worktree: string | null, size = "regular"): Promise<FakeShell> {
  const shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import(view);
  initView(shell, slot, context, worktree, size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
  return shell;
}

/** The branch and folder selectors' slot. */
export const CHIP_SLOT = "shell.status";
export const CHIP_CONTEXT = { id: "branch" };

/** The selectors (views/branch.ts) started on `worktree`, or on the main checkout. */
export const startSelectors = (handlers: Record<string, Handler>, worktree: string | null = null, size = "regular"): Promise<FakeShell> =>
  startView("../views/branch.ts", handlers, CHIP_SLOT, CHIP_CONTEXT, worktree, size);
