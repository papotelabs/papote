// The branch chip while a conversation's worktree is looked at, against the backend as Papote runs
// it: the runner answers one message at a time (crates/papote-plugin-runner/src/serve.rs) and a
// view call's 15 s deadline starts when the call is sent (crates/papote-plugin-host/src/client.rs),
// so a call waits out every call sent before it. `queued` stands in for that line, with the costs
// measured on this repository's 26 worktrees: a full `worktrees` 11.7 s, `branches` 1.8 s. Then
// what the chip says when the branch list is not read: why, Refresh, and Back. The whole list of
// worktrees is the folder selector's, read for its open dropdown alone.

import { afterEach, describe, expect, it, vi } from "vitest";
import type { BranchesOk } from "../shared/branches.ts";
import type { WorktreesOk } from "../shared/worktrees.ts";
import { branchChip, folderChip, tipOf } from "./branchFixtures.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";

const DEADLINE_MS = 15_000;
/** What each call costs the backend, in ms: `worktrees` with `only` reads one folder's status. */
const COST: Record<string, (args: Record<string, unknown>) => number> = {
  worktrees: (args) => (typeof args.only === "string" ? 500 : 11_700),
  branches: () => 1_800,
  changes: () => 1_500,
};

const BRANCHES: BranchesOk = {
  state: "ok", branch: "papote/fix-runner", detached: false, unborn: false, head: "4e1c2a9", upstream: null, ahead: null, behind: null, dirty: false, operation: null,
  local: [{ name: "papote/fix-runner", current: true, head: "4e1c2a9", date: "2026-11-27T10:00:00Z", upstream: null, upstreamGone: false, ahead: null, behind: null, worktree: null }],
  localTotal: 1, remote: [], remoteTotal: 0, remotes: [],
};

const TREES: WorktreesOk = {
  state: "ok",
  main: { branch: "main", detached: false, head: "1a2b3c4", ahead: 0, behind: 0 },
  worktrees: [{ slug: "fix-runner", path: ".papote/work/fix-runner", conversation: "c_1", title: "Fix runner restart", branch: "papote/fix-runner", ahead: 3, changed: 5, gone: false }],
  total: 1,
};

/** What the line answers; `changes` stands for the Git tab's read, whose answer the chip never sees. */
const ANSWERS: Record<string, () => unknown> = { branches: () => BRANCHES, worktrees: () => TREES, changes: () => null };

const timeout = (handler: string): Error => Object.assign(new Error(`${handler} got no answer within 15 s`), { code: "timeout" });

/**
 * The backend's line: every call is sent at `line.now`, starts when the calls before it are done,
 * and fails with `timeout` once its answer comes later than the deadline after it was sent. The
 * runner still serves a call the core gave up on, so it keeps the line busy all the same.
 */
function queued(line: { free: number; now: number }): Record<string, Handler> {
  const handlers: Record<string, Handler> = {};
  for (const [name, answer] of Object.entries(ANSWERS)) {
    handlers[name] = (args) => {
      line.free = Math.max(line.free, line.now) + COST[name]!(args);
      if (line.free - line.now > DEADLINE_MS) throw timeout(name);
      return answer();
    };
  }
  return handlers;
}

let shell: FakeShell;

afterEach(() => { vi.restoreAllMocks(); });

async function startChip(handlers: Record<string, Handler>, worktree: string | null): Promise<void> {
  shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import("../views/branch.ts");
  shell.post({ t: "init", api: 1, slot: "shell.status", context: { id: "branch" }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular", worktree });
  await shell.settle();
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
}

const chip = (): Node => branchChip(shell);
const calls = (handler: string): Record<string, unknown>[] => shell.calls.filter((c) => c.handler === handler).map((c) => c.args);

describe("the chip on a worktree, behind other calls", () => {
  it("timed out when the chip and the Git tab sent the whole worktree list first", () => {
    // What the views sent when a worktree was shown: the Git tab its list then its changes, the
    // chip its list then its branches. The chip's branches came 26.7 s after it asked.
    const backend = queued({ free: 0, now: 0 });
    const fate = (handler: string, args: Record<string, unknown> = {}): string => {
      try {
        backend[handler]!(args);
        return "answered";
      } catch (e) {
        return (e as Error).message;
      }
    };
    expect([fate("worktrees"), fate("changes"), fate("worktrees"), fate("branches")]).toEqual([
      "answered",
      "answered",
      "worktrees got no answer within 15 s",
      "branches got no answer within 15 s",
    ]);
    // Even alone in the line, the chip's branches came 13.5 s after it asked: little else in line pushed them out.
    const alone = { free: 0, now: 0 };
    queued(alone).worktrees!({});
    queued(alone).branches!({});
    expect(alone.free).toBe(13_500);
    // As the views send now, every answer comes within 4.3 s.
    const now = { free: 0, now: 0 };
    const line = queued(now);
    for (const [handler, args] of [["changes", {}], ["worktrees", { only: "fix-runner" }], ["branches", {}], ["worktrees", { only: "fix-runner" }]] as const) line[handler]!(args);
    expect(now.free).toBe(4_300);
  });

  it("sends its branches first and reads the row of its worktree alone", async () => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    await startChip(queued({ free: 11_700, now: 0 }), "fix-runner");
    // `papote:watch` is the host's, not the backend's.
    expect(shell.calls.map((c) => c.handler).filter((h) => h in COST)).toEqual(["branches", "worktrees"]);
    expect(calls("branches")).toEqual([{ folder: "fix-runner" }]);
    expect(calls("worktrees")).toEqual([{ only: "fix-runner" }]);
    expect(chip().props).toMatchObject({ label: "papote/fix-runner", icon: "lock" });
    expect(folderChip(shell).props).toMatchObject({ label: "fix-runner", tone: "primary" });
  });

  it("reads every worktree only for the folder dropdown, once per opening", async () => {
    await startChip({ branches: () => BRANCHES, worktrees: () => TREES }, "fix-runner");
    /** The reads of the whole list: those that name no worktree. */
    const whole = (): number => calls("worktrees").filter((args) => !("only" in args)).length;
    // The branch dropdown lists branches: it reads them again, and its own worktree's row.
    await act(chip(), "press");
    expect([calls("branches").length, whole()]).toEqual([2, 0]);
    // The folder dropdown reads the list, and no branch: the line stays free for the rest.
    await act(folderChip(shell), "press");
    expect([calls("branches").length, whole()]).toEqual([2, 1]);
    // A notice while it is open reads the branches and the row again, and keeps the list it read.
    shell.viewEvent("branch", null);
    await shell.settle();
    expect([calls("branches").length, whole()]).toEqual([3, 1]);
    expect(calls("worktrees").at(-1)).toEqual({ only: "fix-runner" });
    // Closed and opened again, the whole list once more.
    await act(folderChip(shell), "press");
    await act(folderChip(shell), "press");
    expect(whole()).toBe(2);
    expect(calls("worktrees").at(-1)).toEqual({});
  });
});

describe("the branch list not read", () => {
  it("says the call's code and message in a toast, with Retry and Back to the main checkout in the dropdown", async () => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    let fail = true;
    await startChip({ branches: () => { if (fail) throw timeout("branches"); return BRANCHES; }, worktrees: () => TREES }, "fix-runner");
    const why = "Git's backend did not give the branch list (timeout): branches got no answer within 15 s";
    expect(chip().props.label).toBe("Branch not read");
    // The name first, which the chip may cut, then why.
    expect(tipOf(shell, chip())).toBe(`Branch not read · ${why}`);
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "git-branches", tone: "danger", text: why, action: { label: "Retry" } })]);
    await act(chip(), "press");
    // The dropdown says what is missing, never why: no callout but the worktree's lock, no red line.
    expect(shell.all("ui-callout").map((c) => c.props.title)).toEqual(["Branch locked in this worktree"]);
    expect(shell.all("ui-text", { tone: "danger" })).toEqual([]);
    expect(shell.text()).toContain("The branch list was not read");
    expect(shell.text()).not.toContain("no answer within 15 s");
    expect(shell.byText("ui-button", "Back to the main checkout")).toBeDefined();
    // Told again (the dropdown read it again), the failure took its own toast's place.
    expect(new Set(shell.toasts().map((t) => t.id))).toEqual(new Set(["git-branches"]));
    fail = false;
    await act(shell.byText("ui-button", "Retry"), "press");
    expect(shell.text()).not.toContain("The branch list was not read");
    expect(chip().props.label).toBe("papote/fix-runner");
  });

  it("says the list could not be read when the answer does not parse, and reads it again from the toast", async () => {
    let answer: unknown = { state: "ok", branch: 3 };
    await startChip({ branches: () => answer, worktrees: () => TREES }, null);
    expect(chip().props.label).toBe("Branch not read");
    expect(shell.told("danger")).toEqual(["The branch list could not be read: Git's backend answered something this view does not understand."]);
    await act(chip(), "press");
    expect(shell.text()).toContain("The branch list was not read");
    expect(shell.byText("ui-button", "Retry")).toBeDefined();
    // On the main checkout there is no worktree to go back from.
    expect(shell.text()).not.toContain("Back to the main checkout");
    answer = BRANCHES;
    shell.pressToast("git-branches");
    await shell.settle();
    expect(chip().props.label).toBe("papote/fix-runner");
  });

  it("takes git timing out as a list not read, not as a folder that is no repository", async () => {
    let answer: unknown = { state: "timeout", message: "git branch ran over 10 s" };
    await startChip({ branches: () => answer, worktrees: () => TREES }, null);
    expect(chip().props.label).toBe("Branch not read");
    expect(shell.told("danger")).toEqual(["git took too long: git branch ran over 10 s"]);
    // What the folder is stays in the dropdown, as a state, in no danger tone.
    answer = { state: "not-repository", message: "C:/notes is not a Git repository" };
    await act(chip(), "press");
    expect(chip().props.label).toBe("No repository");
    expect(shell.text()).toContain("This folder is not a Git repository: C:/notes is not a Git repository");
    expect(shell.all("ui-text", { tone: "danger" })).toEqual([]);
    expect(shell.toasts()).toHaveLength(1);
  });
});
