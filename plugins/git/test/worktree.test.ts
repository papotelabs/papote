// The worktree selector and the folder looked at (wiki: Git plugin › Worktrees › The worktree
// selector; mockups git-worktrees pages 1 to 3): the `worktrees` answer's check, the Worktrees
// rows and the chip's face, `folder` on every call, and the chip, the Git tab and the Changes pane
// against a stand-in shell: picking a worktree, Back to the main checkout, the branch writes off,
// the banner, a gone worktree falling back to the main checkout, and another folder's notices.

import { afterEach, describe, expect, it, vi } from "vitest";
import type { BranchesOk } from "../shared/branches.ts";
import { asWorktrees, type WorktreeRow, type WorktreesOk } from "../shared/worktrees.ts";
import { chipFace } from "../views/branchModel.ts";
import { parseWorktreeValue, worktreeFace, worktreeOptions, worktreeTrailing } from "../views/worktreeModel.ts";
import { words } from "../views/strings.ts";
import { ok } from "./fakeBackend.ts";
import { FakeShell, preload, type Handler, type Node } from "./fakeShell.ts";

await preload(() => Promise.all([import("../views/branch.ts"), import("../views/tab.ts"), import("../views/pane.ts")]));

const w = words("en");

function row(more: Partial<WorktreeRow> = {}): WorktreeRow {
  return { slug: "fix-runner", path: ".papote/work/fix-runner", conversation: "c_1", title: "Fix runner restart", branch: "papote/fix-runner", ahead: 3, changed: 5, gone: false, ...more };
}

function trees(more: Partial<WorktreesOk> = {}): WorktreesOk {
  const worktrees = [
    row(),
    row({ slug: "blame", path: ".papote/work/blame", conversation: "c_2", title: "Blame gutter colours", branch: "papote/blame", ahead: 4, changed: 0 }),
    row({ slug: "old", path: ".papote/work/old", conversation: null, title: null, branch: null, ahead: null, changed: null, gone: true }),
    row({ slug: null, path: "hand", conversation: null, title: null, branch: "side", ahead: null, changed: 1 }),
  ];
  return { state: "ok", main: { branch: "develop", detached: false, head: "4e1c2a9", ahead: 2, behind: 1 }, worktrees, total: worktrees.length, ...more };
}

function branches(more: Partial<BranchesOk> = {}): BranchesOk {
  return {
    state: "ok", branch: "develop", detached: false, unborn: false, head: "4e1c2a9", upstream: "origin/develop", ahead: 2, behind: 1, dirty: false, operation: null,
    local: [
      { name: "develop", current: true, head: "4e1c2a9", date: "2026-11-27T10:00:00Z", upstream: "origin/develop", upstreamGone: false, ahead: 2, behind: 1, worktree: null },
      { name: "main", current: false, head: "1a2b3c4", date: "2026-11-26T10:00:00Z", upstream: "origin/main", upstreamGone: false, ahead: 0, behind: 0, worktree: null },
    ],
    localTotal: 2, remote: [], remoteTotal: 0, remotes: [{ name: "origin", url: "https://github.com/x/y", lastFetch: null }],
    ...more,
  };
}

describe("the worktrees answer and rows", () => {
  it("reads the list, and refuses a broken one", () => {
    expect(asWorktrees(trees())).toEqual(trees());
    expect(asWorktrees({ state: "worktree-gone", message: "m" })).toEqual({ state: "worktree-gone", message: "m" });
    expect(asWorktrees({ ...trees(), worktrees: [{ path: 3 }] })).toBeNull();
    expect(asWorktrees({ ...trees(), main: null })).toBeNull();
    expect(asWorktrees({ ...trees(), total: undefined })).toMatchObject({ total: 4 });
  });

  it("lists the main checkout first, then each worktree by its conversation", () => {
    const options = worktreeOptions(w, trees(), "");
    expect(options[0]).toEqual({ value: "main", label: "Main checkout", group: "worktrees", icon: "git-branch", detail: "develop · the workspace folder", trailing: "↑2 ↓1" });
    expect(options[1]).toEqual({ value: "wt:fix-runner", label: "Fix runner restart", group: "worktrees", icon: "folder-git-2", detail: "papote/fix-runner ↑3", badge: "5 changed", badgeTone: "warning" });
    expect(options[2]).toMatchObject({ label: "Blame gutter colours", trailing: "clean" });
    expect(options[3]).toMatchObject({ label: "old", trailing: "gone", disabled: true });
    expect(options[4]).toMatchObject({ label: "hand", disabled: true, detail: "not one of Papote's: open it in a terminal" });
    expect(worktreeOptions(w, trees(), "blame").map((o) => o.value)).toEqual(["main", "wt:blame"]);
    expect(worktreeTrailing(w, trees())).toBe("the folder the chip, Git and Files show");
    expect(worktreeTrailing(w, trees({ total: 60 }))).toBe("4 of 60");
    expect([parseWorktreeValue("main"), parseWorktreeValue("wt:fix"), parseWorktreeValue("local:main"), parseWorktreeValue("wt:")]).toEqual([null, "fix", undefined, undefined]);
  });

  it("turns the chip accent with the branch, the conversation and the commits ahead", () => {
    const plain = chipFace(w, branches({ branch: "papote/fix-runner", upstream: null, ahead: null, behind: null }), false);
    const face = worktreeFace(w, plain, "fix-runner", row());
    expect(face).toMatchObject({ icon: "folder-git-2", tone: "primary", name: "papote/fix-runner", counts: "↑3", mono: true });
    expect(face.tooltip).toBe("Worktree .papote/work/fix-runner of “Fix runner restart” · papote/fix-runner");
    // Before the list says: the folder's branch, the slug in the tooltip.
    expect(worktreeFace(w, plain, "fix-runner", null)).toMatchObject({ name: "papote/fix-runner", counts: null });
    expect(worktreeFace(w, plain, "fix-runner", null).tooltip).toContain("“fix-runner”");
    // An operation keeps its amber.
    const busy = chipFace(w, branches({ operation: { kind: "merge", step: null, total: null, branch: null, onto: null } }), false);
    expect(worktreeFace(w, busy, "fix-runner", row())).toMatchObject({ tone: "warning", op: "merging", counts: null });
  });
});

// The views, run against the stand-in shell.
let shell: FakeShell;

afterEach(() => { vi.useRealTimers(); });

function init(slot: string, context: Record<string, unknown>, worktree: string | null, size = "regular"): void {
  shell.post({ t: "init", api: 1, slot, context, theme: { mode: "light", tokens: {} }, locale: "en", size, worktree });
}

async function load(view: string, handlers: Record<string, Handler>, slot: string, context: Record<string, unknown>, worktree: string | null): Promise<void> {
  shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import(view);
  init(slot, context, worktree);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const startChip = (handlers: Record<string, Handler>, worktree: string | null = null): Promise<void> =>
  load("../views/branch.ts", handlers, "shell.status", { id: "branch" }, worktree);
const startTab = (handlers: Record<string, Handler>, worktree: string | null = null): Promise<void> =>
  load("../views/tab.ts", handlers, "shell.tab", { tab: "git", path: [], query: {} }, worktree);

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The worktree the shell now looks at, as `init` repeats it after a `navigate`. */
async function lookAt(slot: string, context: Record<string, unknown>, worktree: string | null): Promise<void> {
  init(slot, context, worktree);
  await shell.settle();
}

const chip = (): Node => shell.one("ui-chip");
const calls = (handler: string): Record<string, unknown>[] => shell.calls.filter((c) => c.handler === handler).map((c) => c.args);
const navigations = (): unknown[] => shell.sent("navigate").map(({ t: _t, ...rest }) => rest);
const worktreesBox = (): Node => shell.one("ui-listbox", { label: w.t("wt.listLabel") });

describe("the branch chip's worktrees", () => {
  it("lists the worktrees above the branches and looks at the one picked", async () => {
    await startChip({ branches: () => branches(), worktrees: () => trees() });
    // On the main checkout the chip is as before, and the list is read only once the dropdown opens.
    expect(chip().props).toMatchObject({ label: "develop", icon: "git-branch", tone: "neutral" });
    expect(calls("worktrees")).toHaveLength(0);
    await act(chip(), "press");
    expect(calls("branches").at(-1)).toEqual({});
    const box = worktreesBox();
    expect(box.props).toMatchObject({ value: "main", check: "start" });
    // A folded section of its own, with the count of worktrees, under the favourites and recent rows.
    expect(shell.all("ui-disclosure").map((d) => [d.props.label, d.props.detail])).toEqual([["Local branches", "2"], ["Worktrees", "4"]]);
    expect((box.props.options as { value: string }[]).map((o) => o.value)).toEqual(["main", "wt:fix-runner", "wt:blame", "wt:old", "path:hand"]);
    await act(box, "change", { value: "wt:fix-runner" });
    expect(navigations()).toEqual([{ worktree: "fix-runner" }]);
    expect(shell.one("ui-popover").props.open).toBe(false);
    // The shell tells the chip: it reads that folder's branches, its face turns accent with the
    // worktree's branch and conversation.
    await lookAt("shell.status", { id: "branch" }, "fix-runner");
    expect(calls("branches").at(-1)).toEqual({ folder: "fix-runner" });
    expect(chip().props).toMatchObject({ label: "papote/fix-runner", icon: "folder-git-2", tone: "primary" });
    expect(shell.textOf(chip())).toBe("↑3");
  });

  it("starts the dropdown with Back to the main checkout and turns the branch writes off", async () => {
    await startChip({ branches: () => branches({ branch: "papote/fix-runner" }), worktrees: () => trees() }, "fix-runner");
    expect(chip().props.label).toBe("papote/fix-runner");
    await act(chip(), "press");
    expect(worktreesBox().props.value).toBe("wt:fix-runner");
    expect(shell.text()).toContain("Switch, Create and Track are off in a conversation's worktree");
    const local = shell.all("ui-listbox").find((n) => n.props.label !== w.t("wt.listLabel"))!;
    expect((local.props.options as { value: string; disabled?: boolean }[]).find((o) => o.value === "local:main")?.disabled).toBe(true);
    expect(shell.byText("ui-button", "Create branch from here…").props.disabled).toBe(true);
    expect(shell.byText("ui-button", "Fetch").props.disabled).toBe(false);
    await act(shell.byText("ui-button", "Back to the main checkout"), "press");
    expect(navigations()).toEqual([{ worktree: null }]);
  });

  it("names the folder on the writes it still makes", async () => {
    await startChip({ branches: () => branches(), worktrees: () => trees(), fetch: () => ({ ok: true, remote: "origin", new: [], updated: [], gone: [], behind: [], list: null }) }, "fix-runner");
    await act(chip(), "press");
    await act(shell.byText("ui-button", "Fetch"), "press");
    expect(shell.calls.at(-1)).toEqual({ handler: "fetch", args: { folder: "fix-runner" } });
  });

  it("goes back to the main checkout once when the worktree is gone, and says so", async () => {
    let gone = true;
    await startChip({ branches: () => (gone ? { state: "worktree-gone", message: "no worktree" } : branches()), worktrees: () => trees() }, "old");
    expect(navigations()).toEqual([{ worktree: null, replace: true }]);
    gone = false;
    await lookAt("shell.status", { id: "branch" }, null);
    expect(chip().props).toMatchObject({ label: "develop", tone: "neutral" });
    await act(chip(), "press");
    expect(shell.text()).toContain("The worktree old is gone: Git shows the main checkout.");
    expect(navigations()).toHaveLength(1);
  });

  it("leaves the section out when the repository has no worktree, or the backend cannot list them", async () => {
    const sections = (): unknown[] => shell.all("ui-disclosure").map((d) => d.props.label);
    await startChip({ branches: () => branches(), worktrees: () => trees({ worktrees: [], total: 0 }) });
    await act(chip(), "press");
    expect(sections()).toEqual(["Local branches"]);
    await startChip({ branches: () => branches() });
    await act(chip(), "press");
    expect(sections()).toEqual(["Local branches"]);
  });

  it("reads again for its own folder's changes only", async () => {
    await startChip({ branches: () => branches(), worktrees: () => trees() }, "fix-runner");
    const before = calls("branches").length;
    shell.viewEvent("changes", { fingerprint: "x", folder: null });
    await shell.settle();
    expect(calls("branches")).toHaveLength(before);
    shell.viewEvent("changes", { fingerprint: "y", folder: "fix-runner" });
    await shell.settle();
    expect(calls("branches")).toHaveLength(before + 1);
  });
});

describe("the Git tab on a worktree", () => {
  const tabContext = { tab: "git", path: [], query: {} };
  const handlers = (changes: () => unknown): Record<string, Handler> => ({
    changes,
    worktrees: () => trees(),
    history: () => ({ commits: [], more: false, skip: 0 }),
  });

  it("reads the worktree and shows the banner with its conversation and Back", async () => {
    await startTab(handlers(() => ok({}, { branch: "papote/fix-runner" })), "fix-runner");
    expect(calls("changes").at(-1)).toEqual({ folder: "fix-runner" });
    // The changes first, then the row of this worktree alone: the backend answers one call at a time.
    expect(calls("worktrees")).toEqual([{ only: "fix-runner" }]);
    expect(shell.calls.findIndex((c) => c.handler === "changes")).toBeLessThan(shell.calls.findIndex((c) => c.handler === "worktrees"));
    expect(calls("history").at(-1)).toMatchObject({ folder: "fix-runner" });
    const banner = shell.one("ui-panel", { tone: "primary" });
    expect(banner.props.label).toBe("Viewing a worktree");
    // The pieces, as the shell's text joins them: the link and the code are nodes of their own.
    expect(shell.textOf(banner).replace(/\s+/g, " ")).toContain("You are viewing the worktree of Fix runner restart : .papote/work/fix-runner on papote/fix-runner . Git and Files show this folder");
    expect(shell.byText("ui-link", "Fix runner restart").props.href).toBe("papote:?c=c_1");
    await act(shell.byText("ui-button", "Back to the main checkout"), "press");
    expect(navigations()).toEqual([{ worktree: null }]);
    await lookAt("shell.tab", tabContext, null);
    expect(calls("changes").at(-1)).toEqual({});
    expect(shell.all("ui-panel", { tone: "primary" })).toHaveLength(0);
  });

  it("falls back to the main checkout when the worktree is gone", async () => {
    let gone = true;
    await startTab(handlers(() => (gone ? { state: "worktree-gone", message: "there is no worktree" } : ok())), "old");
    expect(navigations()).toEqual([{ worktree: null, replace: true }]);
    expect(shell.text()).toContain("This worktree is gone");
    gone = false;
    await lookAt("shell.tab", tabContext, null);
    expect(shell.text()).toContain("The worktree old is gone: Git shows the main checkout.");
  });

  it("does not read again for another folder's changes", async () => {
    await startTab(handlers(() => ok()));
    const before = calls("changes").length;
    shell.viewEvent("changes", { fingerprint: "other", folder: "fix-runner" });
    await shell.settle();
    expect(calls("changes")).toHaveLength(before);
    shell.viewEvent("changes", { fingerprint: "other", folder: null });
    await shell.settle();
    expect(calls("changes")).toHaveLength(before + 1);
  });
});

describe("the Changes pane on a worktree", () => {
  it("stages and commits in the folder looked at", async () => {
    const changes = ok({ staged: [{ path: "a.rs", letter: "M", added: 1, removed: 0 }] });
    await load("../views/pane.ts", { changes: () => changes, commit: () => ({ ok: true, commit: "1", branch: "papote/fix-runner", summary: "s", amended: false, list: null }) },
      "shell.pane", { pane: "changes", tab: "git", route: { tab: "git", path: [], query: {} } }, "fix-runner");
    expect(calls("changes").at(-1)).toEqual({ folder: "fix-runner" });
    await act(shell.one("ui-text-area"), "input", { value: "Fix it" });
    await act(shell.byText("ui-button", "Commit"), "press");
    expect(calls("commit").at(-1)).toEqual({ message: "Fix it", folder: "fix-runner" });
  });
  it("does not carry a pending box clearing over to the next folder", async () => {
    const staged = ok({ staged: [{ path: "a.rs", letter: "M", added: 1, removed: 0 }] });
    let answer: unknown = staged;
    const context = { pane: "changes", tab: "git", route: { tab: "git", path: [], query: {} } };
    await load("../views/pane.ts", { changes: () => answer, commit: () => { answer = { state: "failed", message: "git failed" }; return { ok: true, commit: "1", branch: "main", summary: "s", amended: false, list: null }; } },
      "shell.pane", context, null);
    await act(shell.one("ui-text-area"), "input", { value: "Fix it" });
    await act(shell.byText("ui-button", "Commit"), "press");
    // The read after the commit failed: the box was not drawn, so its clearing is still pending.
    expect(shell.all("ui-text-area")).toHaveLength(0);
    answer = staged;
    await lookAt("shell.pane", context, "fix-runner");
    const area = shell.one("ui-text-area");
    area.props.value = "Another draft";
    await act(area, "input", { value: "Another draft" });
    await act(shell.one("ui-icon-button", { label: w.t("refreshLabel") }), "press");
    expect(shell.one("ui-text-area").props.value).toBe("Another draft");
  });
});

describe("the chip menu's Review of a worktree", () => {
  const review = async (base: WorktreeRow["base"]): Promise<Record<string, string>> => {
    const one = row(base === undefined ? {} : { base });
    await startChip({ branches: () => branches({ branch: "papote/fix-runner" }), worktrees: () => trees({ worktrees: [one], total: 1 }) }, "fix-runner");
    await act(shell.all("ui-row")[0] as Node, "contextmenu", { x: 10, y: 20, via: "mouse" });
    await act(shell.one("ui-menu-item", { label: "Review papote/fix-runner…" }), "select");
    await vi.waitFor(() => expect(shell.sent("navigate")).toHaveLength(1));
    const route = String(shell.sent("navigate")[0]?.route);
    return Object.fromEntries(new URLSearchParams(route.slice(route.indexOf("?"))));
  };

  it("compares the worktree's branch and folder against the base it started from", async () => {
    expect(await review({ branch: "develop", commit: "c".repeat(40) })).toEqual({ view: "review", kind: "branches", base: "develop", head: "papote/fix-runner", uncommitted: "1", folder: "fix-runner", pane: "git:review" });
  });

  it("falls back to the default branch when no base is recorded", async () => {
    expect(await review(undefined)).toMatchObject({ base: "main", head: "papote/fix-runner", folder: "fix-runner", pane: "git:review" });
  });
});
