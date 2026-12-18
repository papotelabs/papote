// What the branch switcher's tests share: a branch list to answer with, and the view started
// against the stand-in shell (branch.test.ts, branchMenu.test.ts).

import { expect, vi } from "vitest";
import type { BranchesOk, LocalBranch } from "../shared/branches.ts";
import { words } from "../views/strings.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";

export const w = words("en");
export const NOW = Date.parse("2026-11-27T12:00:00Z");

export function local(name: string, more: Partial<LocalBranch> = {}): LocalBranch {
  return { name, current: false, head: "4e1c2a9", date: "2026-11-27T10:00:00Z", upstream: `origin/${name}`, upstreamGone: false, ahead: 0, behind: 0, worktree: null, ...more };
}

export function list(more: Partial<BranchesOk> = {}): BranchesOk {
  return {
    state: "ok",
    branch: "main",
    detached: false,
    unborn: false,
    head: "4e1c2a9",
    upstream: "origin/main",
    ahead: 3,
    behind: 1,
    dirty: true,
    operation: null,
    local: [
      local("main", { current: true, ahead: 3, behind: 1 }),
      local("release/0.4", { behind: 2 }),
      local("spike/wasm-component-model-async-exports", { upstream: null, ahead: null, behind: null }),
      local("fix/runner-restart", { ahead: 3, upstream: null, worktree: { path: ".papote/work/fix-runner-restart-race", inWorkspace: true, papote: true, slug: "fix-runner-restart-race" } }),
    ],
    localTotal: 4,
    remote: [{ ref: "origin/fix/ci-cache", remote: "origin", name: "fix/ci-cache", date: "2026-11-27T07:00:00Z" }],
    remoteTotal: 1,
    remotes: [{ name: "origin", url: "https://github.com/x/y", lastFetch: "2026-11-27T11:48:00Z" }],
    ...more,
  };
}

/** The branch view started on a new stand-in shell answering with `handlers`; `kept`: the view's store before it starts. */
export async function startSwitcher(handlers: Record<string, Handler>, size = "regular", kept: ReadonlyMap<string, unknown> = new Map()): Promise<FakeShell> {
  vi.useFakeTimers({ toFake: ["Date"], now: NOW });
  const shell = new FakeShell(handlers);
  for (const [k, v] of kept) shell.state.set(k, v);
  shell.install();
  vi.resetModules();
  await import("../views/branch.ts");
  shell.post({ t: "init", api: 1, slot: "shell.status", context: { id: "branch" }, theme: { mode: "light", tokens: {} }, locale: "en", size });
  await shell.settle();
  expect(shell.refused).toEqual([]);
  return shell;
}

/** Sends `name` from `n`, waits for the view to settle, and checks the shell refused nothing. */
export async function actOn(shell: FakeShell, n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}
