// The Dashboard panels Branch, Pull requests and Worktrees (views/panels/*.ts) against a stand-in
// shell: what each draws from its answers, its links, its empty states, a read that failed (a
// toast, and what is missing in the panel), and when it reads again (shown again, the plugin's
// own events, Retry), never for its own notice.

import { describe, expect, it, vi } from "vitest";
import type { PullsSummary } from "../shared/pulls.ts";
import type { WorktreesOk } from "../shared/worktrees.ts";
import { changes, commit, pull, rows, wtRow } from "./panelFixtures.ts";
import { FakeShell, preload, type Handler, type Node } from "./fakeShell.ts";

await preload(() => Promise.all([import("../views/panels/branch.ts"), import("../views/panels/pulls.ts"), import("../views/panels/worktrees.ts")]));

let shell: FakeShell;

async function start(view: string, handlers: Record<string, Handler>, columns = 2, size = "regular"): Promise<void> {
  shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import(view);
  const context = { instance: "p1", dashboard: "main", columns, rows: 3, config: {} };
  shell.post({ t: "init", api: 1, slot: "dashboard.panel", context, theme: { mode: "light", tokens: {} }, locale: "en", size });
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function post(message: unknown): Promise<void> {
  shell.post(message);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function viewEvent(name: string, data: unknown): Promise<void> {
  shell.viewEvent(name, data);
  await shell.settle();
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const count = (handler: string): number => shell.calls.filter((c) => c.handler === handler).length;
const hrefs = (): unknown[] => shell.all("ui-link").map((n) => n.props.href);

describe("the Branch panel", () => {
  const handlers = (answer: unknown = changes({ ahead: 1, staged: rows(2), untracked: rows(1, "?") })): Record<string, Handler> => ({
    changes: () => answer,
    history: (args) => {
      expect(args).toEqual({ skip: 0, limit: 5 });
      return { commits: [commit(1), commit(2, "never")], more: false, skip: 0 };
    },
  });

  it("shows the branch, its upstream, its changes and the last commits, opening the Git tab", async () => {
    await start("../views/panels/branch.ts", handlers());
    const text = shell.text();
    expect(text).toContain("main");
    expect(text).toContain("↑1 origin/main");
    expect(text).toContain("2 staged · 1 untracked");
    expect(shell.all("ui-list-item").map((n) => n.props.label)).toEqual(["S1", "S2"]);
    // A commit's time reads small and low, never larger than its subject.
    const time = shell.one("ui-time");
    expect(shell.all("ui-text").find((t) => t.children.includes(time.id))?.props).toEqual({ size: "small", emphasis: "low" });
    expect(hrefs()).toEqual(["papote:git", "papote:git"]);
  });

  it("reads again on another fingerprint or a branch write, never for its own notice or another folder's", async () => {
    await start("../views/panels/branch.ts", handlers());
    expect(count("changes")).toBe(1);
    await viewEvent("changes", { fingerprint: "f1", folder: null });
    await viewEvent("changes", { fingerprint: "f9", folder: "fix" });
    expect(count("changes")).toBe(1);
    await viewEvent("changes", { fingerprint: "f2", folder: null });
    expect(count("changes")).toBe(2);
    await viewEvent("branch", { method: "commit" });
    await viewEvent("badge.changed", {});
    expect(count("changes")).toBe(3);
  });

  it("reads again when shown after being hidden", async () => {
    await start("../views/panels/branch.ts", handlers());
    await post({ t: "hidden" });
    await post({ t: "visible" });
    expect(count("changes")).toBe(2);
  });

  it("says a repository it cannot read, and a failed read in a toast with Branch not loaded and Retry", async () => {
    await start("../views/panels/branch.ts", handlers({ state: "not-repository", message: "the repository's git directory is outside this workspace's folder" }));
    // The backend's sentence is the muted text under a short title, with Open Git.
    expect(shell.one("ui-empty").props).toEqual({ title: "Branch not read", text: "The repository's git directory is outside this workspace's folder.", icon: "git-branch" });
    expect(hrefs()).toEqual(["papote:git"]);
    expect(shell.toasts()).toEqual([]);
    let fail = true;
    await start("../views/panels/branch.ts", {
      changes: () => {
        if (fail) throw new Error("git timed out");
        return changes({ branch: null, detached: true });
      },
      history: () => { throw new Error("no history"); },
    });
    // Why is a toast; the panel says what is missing, never the error.
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "git-panel-branch", tone: "danger", text: "Branch not loaded: git timed out", action: { label: "Retry" } })]);
    expect(shell.sent("notify")).toEqual([]);
    expect(shell.all("ui-error-state")).toEqual([]);
    expect(shell.one("ui-empty").props).toEqual({ title: "Branch not loaded" });
    expect(shell.text()).not.toContain("git timed out");
    fail = false;
    await act(shell.byText("ui-button", "Retry"), "press");
    expect(shell.text()).toContain("Detached at 4e1c2a9");
    expect(shell.all("ui-item-list")).toHaveLength(0);
  });

  it("takes git timing out as a read that failed", async () => {
    await start("../views/panels/branch.ts", handlers({ state: "timeout", message: "git status ran over 10 s" }));
    expect(shell.told("danger")).toEqual(["Branch not loaded: git status ran over 10 s"]);
    expect(shell.one("ui-empty").props).toEqual({ title: "Branch not loaded" });
  });
});

describe("a panel whose read keeps failing", () => {
  it("tells it once more with a bell entry, then says nothing until the reason changes or Retry is pressed", async () => {
    let reason = "git timed out";
    await start("../views/panels/worktrees.ts", { worktrees: () => { throw new Error(reason); } });
    expect(shell.told("danger")).toEqual(["Worktrees not loaded: git timed out"]);
    expect(shell.sent("notify")).toEqual([]);
    // The next read (a notice) fails too: told once more, and in the bell.
    await viewEvent("branch", { method: "worktree.create" });
    expect(shell.toasts()).toHaveLength(2);
    expect(shell.sent("notify").map((m) => m.title)).toEqual(["Worktrees not loaded: git timed out"]);
    // Failing the same way again says nothing more.
    await viewEvent("branch", { method: "worktree.create" });
    expect(shell.toasts()).toHaveLength(2);
    // Another reason is told, and so is the read the person asked for.
    reason = "git is gone";
    await viewEvent("branch", { method: "worktree.create" });
    expect(shell.told("danger").at(-1)).toBe("Worktrees not loaded: git is gone");
    await act(shell.byText("ui-button", "Retry"), "press");
    expect(shell.toasts()).toHaveLength(4);
    // One toast on screen (each took the place of the one before), one bell entry.
    expect(new Set(shell.toasts().map((t) => t.id))).toEqual(new Set(["git-panel-worktrees"]));
    expect(shell.sent("notify")).toHaveLength(1);
    // The toast's own Retry reads again.
    const reads = count("worktrees");
    shell.pressToast("git-panel-worktrees");
    await shell.settle();
    expect(count("worktrees")).toBe(reads + 1);
  });
});

describe("the Pull requests panel", () => {
  const ok = (pulls = [pull(), pull({ number: 8, checks: "failing", unresolved: 2, draft: true })], total = pulls.length): PullsSummary =>
    ({ state: "ok", repository: "ada/x", pulls, total });

  it("lists each pull request with its checks and threads, opening its page on github.com", async () => {
    await start("../views/panels/pulls.ts", { "pulls.summary": () => ok([pull(), pull({ number: 8, checks: "failing", unresolved: 2, draft: true })], 30) });
    expect(shell.all("ui-status").map((n) => n.props.state)).toEqual(["succeeded", "failed"]);
    expect(shell.all("ui-list-item").map((n) => n.props.detail)).toEqual(["#7 · bob", "#8 · bob"]);
    const text = shell.text();
    expect(text).toContain("2 unresolved threads");
    expect(text).toContain("draft");
    expect(text).toContain("2 of 30 open");
    expect(hrefs()).toEqual(["https://github.com/ada/x/pull/7", "https://github.com/ada/x/pull/8", "papote:git"]);
    // The count at the start, Open Git at the end.
    expect(shell.one("ui-row").props.justify).toBe("between");
  });

  it("puts the author under the title in one column, and Open Git at the end when it is alone", async () => {
    await start("../views/panels/pulls.ts", { "pulls.summary": () => ok() }, 1);
    expect(shell.all("ui-list-item").map((n) => n.props.detail)).toEqual([undefined, undefined]);
    expect(shell.text()).toContain("#8 · bob");
    expect(shell.text()).not.toContain("of 2 open");
    expect(shell.one("ui-row").props.justify).toBe("end");
  });

  it("says when there is none, and links the token's setting when it is missing", async () => {
    await start("../views/panels/pulls.ts", { "pulls.summary": () => ok([]) });
    expect(shell.one("ui-empty").props.title).toBe("No open pull requests");
    await start("../views/panels/pulls.ts", { "pulls.summary": () => ({ state: "no-token", message: "the Git token is not set" }) });
    expect(shell.one("ui-empty").props).toMatchObject({ title: "No Git token", text: "The Git token is not set." });
    expect(hrefs()).toEqual(["papote:settings/plugins/plugin/git#setting-token"]);
    expect(shell.all("ui-button")).toHaveLength(0);
    // The backend's sentence, which other views put inside their own, gets its period here.
    await start("../views/panels/pulls.ts", { "pulls.summary": () => ({ state: "no-github", message: "this repository has no remote to list pull requests of" }) });
    expect(shell.one("ui-empty").props).toMatchObject({ title: "No GitHub remote", text: "This repository has no remote to list pull requests of." });
  });

  it("says GitHub could not be reached in a toast, with Pull requests not loaded and Retry in the panel", async () => {
    let answer: unknown = { state: "unreachable", message: "GitHub's API could not be reached" };
    await start("../views/panels/pulls.ts", { "pulls.summary": () => answer });
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "git-panel-pulls", tone: "danger", text: "Pull requests not loaded: GitHub's API could not be reached" })]);
    expect(shell.one("ui-empty").props).toEqual({ title: "Pull requests not loaded" });
    answer = ok();
    await act(shell.one("ui-button"), "press");
    expect(shell.all("ui-status")).toHaveLength(2);
  });

  it("asks GitHub again only after a write that reached the remote", async () => {
    await start("../views/panels/pulls.ts", { "pulls.summary": () => ok() });
    await viewEvent("branch", { method: "branch.switch" });
    await viewEvent("changes", { fingerprint: "x" });
    expect(count("pulls.summary")).toBe(1);
    await viewEvent("branch", { method: "push" });
    await viewEvent("branch", null);
    expect(count("pulls.summary")).toBe(3);
  });
});

describe("the Worktrees panel", () => {
  const trees = (worktrees = [wtRow(), wtRow({ slug: "old", gone: true, changed: null, conversation: null })], total = worktrees.length): WorktreesOk =>
    ({ state: "ok", main: { branch: "main", detached: false, head: "4e1c2a9", ahead: 0, behind: 0 }, worktrees, total });

  it("lists each conversation's worktree, opening the Git tab on it and its conversation", async () => {
    await start("../views/panels/worktrees.ts", { worktrees: () => trees(undefined, 60) });
    expect(shell.all("ui-list-item").map((n) => [n.props.key, n.props.detail, n.props.dim])).toEqual([["fix", "papote/fix", false], ["old", "papote/fix", true]]);
    const text = shell.text();
    expect(text).toContain("2 uncommitted");
    expect(text).toContain("gone");
    expect(text).toContain("2 of 60");
    expect(hrefs()).toEqual(["papote:git?wt=fix", "papote:?c=c_1", "papote:git"]);
    expect(shell.one("ui-row").props.justify).toBe("between");
    expect(shell.calls[0]?.args).toEqual({});
  });

  it("opens the Git tab on a worktree when its row is activated, and nothing for a gone one", async () => {
    await start("../views/panels/worktrees.ts", { worktrees: () => trees() });
    const list = shell.one("ui-item-list");
    // Enter on a focused row, or a double-click: what the row's name opens.
    await act(list, "activate", { key: "fix" });
    expect(shell.sent("navigate")).toEqual([{ t: "navigate", route: "papote:git?wt=fix" }]);
    await act(list, "activate", { key: "old" });
    await act(list, "activate", { key: "no-such-row" });
    expect(shell.sent("navigate")).toHaveLength(1);
  });

  it("keeps the conversation's link in one column, with Open Git at the end", async () => {
    await start("../views/panels/worktrees.ts", { worktrees: () => trees([wtRow()]) }, 1);
    expect(hrefs()).toEqual(["papote:git?wt=fix", "papote:?c=c_1", "papote:git"]);
    expect(shell.one("ui-row").props.justify).toBe("end");
  });

  it("says when there is no worktree, and why they were not read under a short title", async () => {
    await start("../views/panels/worktrees.ts", { worktrees: () => trees([wtRow({ slug: null, path: "hand" })]) });
    expect(shell.one("ui-empty").props.title).toBe("No worktrees");
    await start("../views/panels/worktrees.ts", { worktrees: () => ({ state: "git-missing", message: "git is not installed" }) });
    expect(shell.one("ui-empty").props).toEqual({ title: "Worktrees not read", text: "Git is not installed.", icon: "folder-git-2" });
  });

  it("reads again for a worktree's change or a branch notice, not for the main checkout's", async () => {
    await start("../views/panels/worktrees.ts", { worktrees: () => trees() });
    await viewEvent("changes", { fingerprint: "a", folder: null });
    await viewEvent("changes", null);
    expect(count("worktrees")).toBe(1);
    await viewEvent("changes", { fingerprint: "b", folder: "fix" });
    await viewEvent("branch", { method: "worktree.create" });
    expect(count("worktrees")).toBe(3);
  });

  it("draws again when the locale or the columns change", async () => {
    await start("../views/panels/worktrees.ts", { worktrees: () => trees([wtRow()]) });
    expect(hrefs()).toHaveLength(3);
    const draws = (): number => shell.sent("mutations").length;
    const first = draws();
    await post({ t: "context", context: { columns: 1 } });
    // Drawn again, with every link still there.
    expect(draws()).toBe(first + 1);
    expect(hrefs()).toHaveLength(3);
    await post({ t: "init", api: 1, slot: "dashboard.panel", context: { columns: 1 }, theme: { mode: "light", tokens: {} }, locale: "fr", size: "compact" });
    expect(draws()).toBe(first + 2);
    expect(hrefs()).toHaveLength(3);
    expect(count("worktrees")).toBe(1);
  });
});
