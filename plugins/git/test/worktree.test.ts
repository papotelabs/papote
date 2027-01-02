// A conversation's worktree and the folder looked at (wiki: Git plugin › Worktrees › The worktree
// selector; mockups git-worktrees pages 1 to 3): the `worktrees` answer's check, the folder
// selector's rows and the two chips' faces (worktreeModel, folderModel), `folder` on every call,
// and the Git tab and the Changes pane against a stand-in shell: the banner, a gone worktree
// falling back to the main checkout, and another folder's notices. The two selectors in the top
// bar are folder.test.ts's.

import { afterEach, describe, expect, it, vi } from "vitest";
import { asWorktrees, type WorktreeRow } from "../shared/worktrees.ts";
import { chipFace } from "../views/branchModel.ts";
import { FILTER_FROM, folderFace, folderList, hasWorktrees, type FolderState } from "../views/folderModel.ts";
import { lockedFace, parseWorktreeValue } from "../views/worktreeModel.ts";
import { words } from "../views/strings.ts";
import { ok } from "./fakeBackend.ts";
import { preload, type FakeShell, type Handler, type Node } from "./fakeShell.ts";
import { CHIP_CONTEXT, CHIP_SLOT, FREE, branches, initView, row, startSelectors, startView, trees, worktreeBranches } from "./worktreeFixtures.ts";

await preload(() => Promise.all([import("../views/branch.ts"), import("../views/tab.ts"), import("../views/pane.ts")]));

const w = words("en");

describe("the worktrees answer and rows", () => {
  const state = (more: Partial<FolderState> = {}): FolderState => ({ list: trees(), viewed: null, row: null, favorites: [], filter: "", ...more });

  it("reads the list, and refuses a broken one", () => {
    expect(asWorktrees(trees())).toEqual(trees());
    expect(asWorktrees({ state: "worktree-gone", message: "m" })).toEqual({ state: "worktree-gone", message: "m" });
    expect(asWorktrees({ ...trees(), worktrees: [{ path: 3 }] })).toBeNull();
    expect(asWorktrees({ ...trees(), main: null })).toBeNull();
    expect(asWorktrees({ ...trees(), total: undefined })).toMatchObject({ total: 4 });
  });

  it("lists the main checkout first, then each worktree by its conversation", () => {
    const { value, options, groups, empty } = folderList(w, state());
    expect([value, empty]).toEqual(["main", null]);
    // The main checkout under no heading: it is no worktree, and the way back from any.
    expect(options[0]).toEqual({ value: "main", label: "Main checkout", icon: "folder", detail: "develop · the workspace folder", trailing: "↑2 ↓1" });
    const star = { label: "Add Fix runner restart to favorites", pressed: false };
    expect(options[1]).toEqual({ value: "wt:fix-runner", label: "Fix runner restart", group: "worktrees", icon: "folder-git-2", detail: "papote/fix-runner ↑3", badge: "5 changed", badgeTone: "warning", toggle: star });
    expect(options[2]).toMatchObject({ label: "Blame gutter colours", trailing: "clean" });
    // A worktree gone and one that is not Papote's cannot be looked at, nor starred.
    expect(options[3]).toMatchObject({ label: "old", trailing: "gone", disabled: true });
    expect(options[4]).toMatchObject({ label: "hand", disabled: true, detail: "not one of Papote's: open it in a terminal" });
    expect([options[3]?.toggle, options[4]?.toggle]).toEqual([undefined, undefined]);
    expect(groups).toEqual([{ key: "favorites", label: "Favorites", trailing: "0" }, { key: "worktrees", label: "Worktrees", trailing: "4" }]);
    expect(folderList(w, state({ list: trees({ total: 60 }) })).groups[1]?.trailing).toBe("4 of 60");
    expect([parseWorktreeValue("main"), parseWorktreeValue("wt:fix"), parseWorktreeValue("local:main"), parseWorktreeValue("wt:")]).toEqual([null, "fix", undefined, undefined]);
  });

  it("filters the worktrees, never the main checkout, and lists the starred ones first", () => {
    expect(folderList(w, state({ filter: "blame" })).options.map((o) => o.value)).toEqual(["main", "wt:blame"]);
    const none = folderList(w, state({ filter: "zzz" }));
    expect([none.options.map((o) => o.value), none.empty]).toEqual([["main"], "No worktree matches “zzz”."]);
    const starred = folderList(w, state({ viewed: "blame", favorites: ["local:main", "wt:blame"] }));
    expect(starred.value).toBe("wt:blame");
    expect(starred.options.map((o) => [o.value, o.group, o.toggle?.pressed])).toEqual([
      ["main", undefined, undefined],
      ["wt:blame", "favorites", true],
      ["wt:fix-runner", "worktrees", false],
      ["wt:old", "worktrees", undefined],
      ["path:hand", "worktrees", undefined],
    ]);
    expect(starred.groups[0]?.trailing).toBe("1");
    expect(FILTER_FROM).toBeGreaterThan(trees().worktrees.length);
  });

  it("lists the main checkout and the worktree looked at before the list is read", () => {
    const bare = folderList(w, state({ list: null, viewed: "fix-runner" }));
    expect(bare.options.map((o) => [o.value, o.label, o.detail])).toEqual([["main", "Main checkout", "the workspace folder"], ["wt:fix-runner", "fix-runner", ".papote/work/fix-runner"]]);
    expect(folderList(w, state({ list: null, viewed: "fix-runner", row: row() })).options[1]).toMatchObject({ label: "Fix runner restart", detail: "papote/fix-runner ↑3" });
    expect(folderList(w, state({ list: null })).options.map((o) => o.value)).toEqual(["main"]);
  });

  it("locks the branch chip in a worktree: a lock, the worktree's branch, the commits ahead, and why", () => {
    const plain = chipFace(w, branches({ branch: "papote/fix-runner", upstream: null, ahead: null, behind: null }), false);
    const face = lockedFace(w, plain, row());
    expect(face).toMatchObject({ icon: "lock", tone: "neutral", name: "papote/fix-runner", counts: "↑3", mono: true, dashed: false });
    expect(face.tooltip).toBe("papote/fix-runner · Locked: this folder is a conversation's worktree, and its branch belongs to that conversation");
    // Before the list says: the folder's branch, no count.
    expect(lockedFace(w, plain, null)).toMatchObject({ name: "papote/fix-runner", counts: null, icon: "lock" });
    // An operation keeps its amber and its icon, and is said after the lock.
    const busy = chipFace(w, branches({ operation: { kind: "merge", step: null, total: null, branch: null, onto: null } }), false);
    expect(lockedFace(w, busy, row())).toMatchObject({ tone: "warning", icon: "triangle-alert", op: "merging", counts: null });
    expect(lockedFace(w, busy, row()).tooltip).toMatch(/Locked: .* · merging$/);
  });

  it("names the folder on its chip: the main checkout plain, a worktree in the accent by its slug", () => {
    expect(folderFace(w, null, null, "develop")).toMatchObject({ icon: "folder", tone: "neutral", name: "Main checkout" });
    expect(folderFace(w, null, null, "develop").tooltip).toContain("Choose a conversation's worktree to look at that folder instead.");
    const face = folderFace(w, "fix-runner", row(), null);
    expect(face).toMatchObject({ icon: "folder-git-2", tone: "primary", name: "fix-runner" });
    expect(face.tooltip).toBe("Worktree .papote/work/fix-runner of “Fix runner restart” · papote/fix-runner. Git and Files show this folder. Choose Main checkout to go back.");
    // Before its row is read: the slug for its title, the branch the folder has checked out, or none.
    expect(folderFace(w, "fix-runner", null, "papote/x").tooltip).toContain("Worktree .papote/work/fix-runner of “fix-runner” · papote/x.");
    expect(folderFace(w, "fix-runner", null, null).tooltip).toContain("Worktree .papote/work/fix-runner of “fix-runner”. Git and Files");
  });

  it("knows from the branch list whether a conversation has a worktree", () => {
    expect(hasWorktrees(branches())).toBe(true);
    expect(hasWorktrees(branches({ local: FREE }))).toBe(false);
    // The main checkout, seen from a worktree, is no conversation's.
    expect(hasWorktrees(worktreeBranches())).toBe(false);
    expect(hasWorktrees(null)).toBe(false);
  });
});

// The views, run against the stand-in shell.
let shell: FakeShell;

afterEach(() => { vi.useRealTimers(); });

async function load(view: string, handlers: Record<string, Handler>, slot: string, context: Record<string, unknown>, worktree: string | null): Promise<void> {
  shell = await startView(view, handlers, slot, context, worktree);
}

const startChip = async (handlers: Record<string, Handler>, worktree: string | null = null): Promise<void> => {
  shell = await startSelectors(handlers, worktree);
};
const startTab = (handlers: Record<string, Handler>, worktree: string | null = null): Promise<void> =>
  load("../views/tab.ts", handlers, "shell.tab", { tab: "git", path: [], query: {} }, worktree);

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The worktree the shell now looks at, as `init` repeats it after a `navigate`. */
async function lookAt(slot: string, context: Record<string, unknown>, worktree: string | null): Promise<void> {
  initView(shell, slot, context, worktree);
  await shell.settle();
}

const calls = (handler: string): Record<string, unknown>[] => shell.calls.filter((c) => c.handler === handler).map((c) => c.args);
const navigations = (): unknown[] => shell.sent("navigate").map(({ t: _t, ...rest }) => rest);

describe("the selectors' calls in a worktree", () => {
  it("name the folder on the reads and the writes", async () => {
    await startChip({ branches: () => worktreeBranches(), worktrees: () => trees(), fetch: () => ({ ok: true, remote: "origin", new: [], updated: [], gone: [], behind: [], list: null }) }, "fix-runner");
    expect(calls("branches")).toEqual([{ folder: "fix-runner" }]);
    await act(shell.find("ui-chip"), "press");
    await act(shell.byText("ui-button", "Fetch"), "press");
    expect(shell.calls.at(-1)).toEqual({ handler: "fetch", args: { folder: "fix-runner" } });
  });

  it("read again for their own folder's changes only", async () => {
    await startChip({ branches: () => worktreeBranches(), worktrees: () => trees() }, "fix-runner");
    const before = calls("branches").length;
    shell.viewEvent("changes", { fingerprint: "x", folder: null });
    await shell.settle();
    expect(calls("branches")).toHaveLength(before);
    shell.viewEvent("changes", { fingerprint: "y", folder: "fix-runner" });
    await shell.settle();
    expect(calls("branches")).toHaveLength(before + 1);
  });

  it("go back to the main checkout once when the worktree is gone, and say so", async () => {
    let gone = true;
    await startChip({ branches: () => (gone ? { state: "worktree-gone", message: "no worktree" } : branches()), worktrees: () => trees() }, "old");
    expect(navigations()).toEqual([{ worktree: null, replace: true }]);
    gone = false;
    await lookAt(CHIP_SLOT, CHIP_CONTEXT, null);
    const chip = shell.find("ui-chip");
    expect(chip.props).toMatchObject({ label: "develop", tone: "neutral" });
    await act(chip, "press");
    expect(shell.text()).toContain("The worktree old is gone: Git shows the main checkout.");
    expect(navigations()).toHaveLength(1);
  });

  it("say in the dropdown a worktree ended while it was looked at", async () => {
    let ended = false;
    await startChip({ branches: () => (ended ? branches() : worktreeBranches()), worktrees: () => (ended ? trees({ worktrees: [row({ gone: true })], total: 1 }) : trees()) }, "fix-runner");
    ended = true;
    await lookAt(CHIP_SLOT, CHIP_CONTEXT, null);
    await act(shell.find("ui-chip"), "press");
    expect(shell.text()).toContain("The worktree fix-runner is gone: Git shows the main checkout.");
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

  it("says a worktree ended while it was looked at, once the shell moved back to the main checkout", async () => {
    let ended = false;
    await startTab({ ...handlers(() => ok()), worktrees: () => (ended ? trees({ worktrees: [], total: 0 }) : trees()) }, "fix-runner");
    ended = true;
    await lookAt("shell.tab", tabContext, null);
    expect(calls("worktrees").at(-1)).toEqual({ only: "fix-runner" });
    expect(shell.text()).toContain("The worktree fix-runner is gone: Git shows the main checkout.");
  });

  it("still says the worktree ended when a notice comes while it is checked", async () => {
    let ended = false;
    let release: () => void = () => undefined;
    let gate: Promise<void> = Promise.resolve();
    await startTab({ ...handlers(() => ok()), worktrees: async () => { await gate; return ended ? trees({ worktrees: [], total: 0 }) : trees(); } }, "fix-runner");
    ended = true;
    gate = new Promise<void>((resolve) => { release = resolve; });
    shell.holdCalls();
    await lookAt("shell.tab", tabContext, null);
    // A branch moved in another view while the list is read: the check counts as a read, so the notice starts none that would take the change of folder.
    shell.viewEvent("branch", {});
    shell.viewEvent("changes", { fingerprint: "elsewhere" });
    release();
    await vi.waitFor(() => expect(shell.text()).toContain("The worktree fix-runner is gone: Git shows the main checkout."));
  });

  it("says nothing is gone when the person only went back from a worktree still there", async () => {
    await startTab(handlers(() => ok()), "fix-runner");
    await lookAt("shell.tab", tabContext, null);
    expect(shell.text()).not.toContain("is gone");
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
