// The branch selector: its answers' checks, the chip's face and the dropdown's rows (branchModel),
// and the view against a stand-in shell: the chip's states, a switch, a refusal with its files, a
// create, a fetch and its refusals, and an operation in progress; the favourites and recent rows
// (branchPicks), kept in the view's store, and the filter's flat list across every group.

import { afterEach, describe, expect, it, vi } from "vitest";
import { asBranches, asFetched, asSwitched, type LocalBranch } from "../shared/branches.ts";
import { chipFace, fetchNote, localOption, localValue, matches, operationTitle, parseValue, refusalBox, refusalWords, startedWords, type Action } from "../views/branchModel.ts";
import { CHANGES_ROUTE } from "../views/branchPanels.ts";
import { SLOW_MS } from "../views/branchTell.ts";
import { HISTORY_MAX, RECENT_SHOWN, recentValues, starred, used, valueList } from "../views/branchPicks.ts";
import { preload, type FakeShell, type Handler, type Node } from "./fakeShell.ts";
import { NOW, actOn, branchChip, branchPopover, folderChip, list, local, startSwitcher, tipOf, w } from "./branchFixtures.ts";

await preload(() => import("../views/branch.ts"));

describe("the answers' checks", () => {
  it("reads a list, and refuses a broken one", () => {
    expect(asBranches(list())).toEqual(list());
    expect(asBranches({ state: "not-repository", message: "no" })).toEqual({ state: "not-repository", message: "no" });
    expect(asBranches({ ...list(), local: [{ name: 3 }] })).toBeNull();
    expect(asBranches({ ...list(), operation: { kind: 1 } })).toBeNull();
  });

  it("reads a write's answer or its refusal", () => {
    expect(asSwitched({ ok: true, branch: "x", list: list() })).toMatchObject({ ok: true, branch: "x" });
    expect(asSwitched({ ok: false, reason: "overwrite", message: "m", files: [{ path: "a", untracked: true }], filesTotal: 3 })).toEqual({
      ok: false, reason: "overwrite", message: "m", files: [{ path: "a", untracked: true }], filesTotal: 3,
    });
    expect(asFetched({ ok: true, remote: "origin", new: ["a"], updated: [], gone: [], behind: [{ branch: "main", behind: 1, was: 0 }] })).toMatchObject({ remote: "origin", new: ["a"] });
    expect(asSwitched({ ok: "yes" })).toBeNull();
  });
});

describe("the chip and the rows", () => {
  it("shows the counts, the whole name, and says detached and an operation", () => {
    expect(chipFace(w, list(), false)).toMatchObject({ name: "main", counts: "↑3 ↓1", op: null, icon: "git-branch", mono: true, dashed: false });
    expect(chipFace(w, list(), false).tooltip).toBe("main · tracks origin/main · 3 ahead, 1 behind · uncommitted changes");
    expect(chipFace(w, list({ ahead: 0, behind: 0, dirty: false }), false)).toMatchObject({ counts: null, tooltip: "main · level with origin/main" });
    const long = "spike/wasm-component-model-async-exports";
    expect(chipFace(w, list({ branch: long }), false).name).toBe(long);
    expect(chipFace(w, list({ detached: true, branch: null }), false)).toMatchObject({ name: "4e1c2a9", counts: "detached", tone: "neutral", dashed: true });
    expect(chipFace(w, list({ operation: { kind: "rebase", step: 2, total: 5, branch: null, onto: null } }), false)).toMatchObject({ op: "rebasing 2/5", counts: null, icon: "triangle-alert", tone: "warning", dashed: false });
    expect(chipFace(w, list({ operation: { kind: "merge", step: null, total: null, branch: null, onto: null } }), false).op).toBe("merging");
    expect(chipFace(w, { state: "not-repository", message: "m" }, false)).toMatchObject({ name: "No repository", mono: false });
  });

  it("starts every tooltip with the name the chip may cut", () => {
    expect(chipFace(w, null, false).tooltip).toBe("Branch…");
    expect(chipFace(w, null, "plugin timed out").tooltip).toBe("Branch not read · plugin timed out");
    expect(chipFace(w, { state: "linked-worktree", message: "m" }, false).tooltip).toBe("Linked worktree · This folder is a linked worktree: m");
    const long = "spike/wasm-component-model-async-exports";
    expect(chipFace(w, list({ branch: long }), false).tooltip.startsWith(long)).toBe(true);
  });

  it("shows the branch being rebased, not the detached hash, in the chip and the panel's title", () => {
    const rebasing = (onto: string | null) => list({ detached: true, branch: null, operation: { kind: "rebase", step: 2, total: 5, branch: "fix/ci-cache", onto } });
    expect(chipFace(w, rebasing("main"), false)).toMatchObject({ name: "fix/ci-cache", op: "rebasing 2/5", counts: null, tone: "warning" });
    expect(chipFace(w, rebasing("main"), false).tooltip).toBe("fix/ci-cache · rebasing 2/5 · uncommitted changes");
    expect(operationTitle(w, rebasing("main"))).toBe("Rebasing fix/ci-cache onto main");
    expect(operationTitle(w, rebasing(null))).toBe("Rebasing fix/ci-cache");
    const unknown = list({ detached: true, branch: null, operation: { kind: "rebase", step: null, total: null, branch: null, onto: null } });
    expect(chipFace(w, unknown, false).name).toBe("4e1c2a9");
    expect(operationTitle(w, unknown)).toBe("A rebase is in progress on 4e1c2a9");
    expect(asBranches({ ...list(), operation: { kind: "rebase", step: 1, total: 2 } })).toMatchObject({ operation: { branch: null, onto: null } });
  });

  it("checks the current branch, locks one in a conversation's worktree, and filters by words", () => {
    const [main, , spike, locked] = list().local as [LocalBranch, LocalBranch, LocalBranch, LocalBranch];
    expect(localOption(w, main, false)).toEqual({ value: "local:main", label: "main", group: "local", detail: "origin/main", trailing: "↑3 ↓1" });
    expect(parseValue("remote:origin/x")).toEqual({ kind: "remote", name: "origin/x" });
    expect(parseValue("local:origin/x")).toEqual({ kind: "local", name: "origin/x" });
    expect(parseValue("origin/x")).toBeNull();
    expect(localOption(w, spike, false).detail).toBe("not published");
    expect(localOption(w, locked, false)).toMatchObject({ icon: "lock", disabled: true, detail: "in the worktree of the conversation “fix runner restart race”" });
    expect(localOption(w, spike, true).disabled).toBe(true);
    expect(matches("wasm ASYNC", spike.name)).toBe(true);
    expect(matches("wasm sync2", spike.name)).toBe(false);
    expect(fetchNote(w, list(), NOW)).toBe("origin · fetched 12 min. ago");
    // Seen from a worktree, the branch the workspace folder itself has checked out.
    expect(localOption(w, { ...main, current: false, worktree: { path: "", inWorkspace: true, papote: false, slug: null } }, false).detail).toBe("checked out in the main checkout");
    expect(fetchNote(w, list({ remotes: [] }), NOW)).toBe("no remote");
  });

  it("says a refusal plainly, with the files of an overwrite", () => {
    const files = Array.from({ length: 10 }, (_, i) => ({ path: `f${i}`, untracked: i === 0 }));
    const box = refusalBox(w, { kind: "switch", target: "release/0.4" }, { ok: false, reason: "overwrite", message: "m", files, filesTotal: 12 });
    expect(box).toMatchObject({ title: "Can't switch to release/0.4", changes: true, more: 4 });
    expect(box.files[0]).toBe("f0 (untracked)");
    const creds = refusalBox(w, { kind: "fetch", target: "origin" }, { ok: false, reason: "credentials", message: "git said", remote: "origin" });
    expect(creds.text).toContain("Signing in to a remote comes in a later version");
    expect(creds.detail).toBeNull();
    expect(refusalBox(w, { kind: "fetch", target: "origin" }, { ok: false, reason: "unreachable", message: "git said" }).detail).toBe("git said");
  });
});

// The view, run against the stand-in shell.
let shell: FakeShell;

async function start(handlers: Record<string, Handler>, size = "regular", kept: ReadonlyMap<string, unknown> = new Map()): Promise<void> {
  shell = await startSwitcher(handlers, size, kept);
}

const act = (n: Node, name: string, payload: unknown = null): Promise<void> => actOn(shell, n, name, payload);

afterEach(() => { vi.useRealTimers(); });

/** Under the test's fake timers: moves them by `ms`, then lets the view and the shell answer each other. */
const turn = async (ms = 0): Promise<void> => { for (let i = 0; i < 5; i += 1) await vi.advanceTimersByTimeAsync(i === 0 ? ms : 0); };
/**
 * Under the test's fake timers: lets the view and the shell answer each other until `done`, then
 * what follows from it, moving the clock 1 ms a step (a timer set within a timer waits 1 ms) and
 * never near SLOW_MS: far less than the time a switch runs before its start is told.
 */
async function until(done: () => boolean): Promise<void> {
  for (let i = 0; i < 100 && !done(); i += 1) await vi.advanceTimersByTimeAsync(1);
  expect(done()).toBe(true);
  await vi.advanceTimersByTimeAsync(SLOW_MS / 10);
}

const chip = (): Node => branchChip(shell);
const popover = (): Node => branchPopover(shell);
const openIt = (): Promise<void> => act(chip(), "press");
type Option = { value: string; group?: string; disabled?: boolean; detail?: string; toggle?: { label: string; pressed: boolean } };
const options = (n: Node): Option[] => n.props.options as Option[];
const values = (n: Node): string[] => options(n).map((o) => o.value);
const picks = (): Node => shell.one("ui-listbox", { label: w.t("br.picksLabel") });
const section = (label: "br.localLabel" | "br.remoteLabel" | "br.lockedLabel"): Node => shell.one("ui-listbox", { label: w.t(label) });
const allOptions = (): Option[] => shell.all("ui-listbox").flatMap(options);

describe("the branch switcher", () => {
  it("draws the chip with its tooltip, the counts on the quick buttons, and opens the dropdown reading the list again", async () => {
    await start({ branches: () => list() });
    expect(chip().props).toMatchObject({ label: "main", mono: true, dashed: false, minWidth: 12, maxWidth: 12, icon: "git-branch" });
    // ↑3 ↓1 are on the Pull and Push buttons after the chip, not in it twice.
    expect(shell.textOf(chip())).toBe("");
    expect(shell.one("ui-text-field", { labelHidden: true }).props.placeholder).toBe("Filter branches");
    expect(tipOf(shell, chip())).toContain("tracks origin/main");
    // The folder is another control, after the branch's: a conversation has a worktree here.
    expect(folderChip(shell).props).toMatchObject({ label: "Main checkout", icon: "folder", tone: "neutral" });
    expect(popover().props).toMatchObject({ open: false, label: "Switch branch" });
    await openIt();
    expect(popover().props.open).toBe(true);
    expect(shell.calls.filter((c) => c.handler === "branches")).toHaveLength(2);
    // The top list: no favourite yet, the current branch first, then the last committed to.
    const top = picks();
    expect(top.props).toMatchObject({ value: "local:main", mono: true, check: "start" });
    expect(top.props.groups).toEqual([
      { key: "favorites", label: "Favorites", trailing: "0" },
      { key: "recent", label: "Recent", trailing: "last used" },
    ]);
    expect(values(top)).toEqual(["local:main", "local:release/0.4", "local:spike/wasm-component-model-async-exports"]);
    expect(options(top)[0]).toMatchObject({ group: "recent", toggle: { label: "Add main to favorites", pressed: false } });
    // The rest in sections, folded, each with its count; the branch held by a worktree apart, locked.
    expect(shell.all("ui-disclosure").map((d) => [d.props.label, d.props.detail, d.props.open])).toEqual([
      ["Local branches", "3", false],
      ["In worktrees", "1", false],
      ["Remote branches", "1", false],
    ]);
    expect(options(section("br.lockedLabel"))).toEqual([expect.objectContaining({ value: "local:fix/runner-restart", icon: "lock", disabled: true })]);
    // On the main checkout the lists can be chosen from: only the held branch is off.
    expect(shell.all("ui-listbox").some((n) => n.props.disabled === true)).toBe(false);
    const remote = options(section("br.remoteLabel"))[0];
    expect(remote).toMatchObject({ detail: "new local fix/ci-cache, tracking it", icon: "globe" });
    expect(popover().props).toMatchObject({ width: 23, compactWidth: "fill" });
    expect(shell.one("ui-text-field", { labelHidden: true }).props).toMatchObject({ search: true, keyHint: "Esc" });
    expect(shell.text()).toContain("main at 4e1c2a9");
    expect(shell.text()).toContain("origin · fetched 12 min. ago");
  });

  it("switches, and says a refusal in a toast with its files and the way to Changes", async () => {
    let refuse = true;
    await start({
      branches: () => list(),
      "branch.switch": (args) => (refuse
        ? { ok: false, reason: "overwrite", message: "m", files: [{ path: "runner.toml", untracked: false }], filesTotal: 1 }
        : { ok: true, branch: args.branch, list: list({ branch: "release/0.4", ahead: 0, behind: 2 }) }),
    });
    await openIt();
    // Time moves only when the test says: a switch answered at once never ran SLOW_MS, however busy the machine.
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"], now: NOW });
    shell.event(picks(), "change", { value: "local:release/0.4" });
    await until(() => shell.toasts().length > 0);
    expect(shell.calls.filter((c) => c.handler === "branch.switch")).toEqual([{ handler: "branch.switch", args: { branch: "release/0.4" } }]);
    // Why git refused is a toast, with the files in the way and the way to Changes: the dropdown draws none of it.
    const why = "Can't switch to release/0.4. It would overwrite uncommitted changes: runner.toml. Commit or discard them first. Papote does not stash them for you.";
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "git-branch-switch", tone: "danger", text: why, action: { label: "Open Git › Changes" } })]);
    expect(shell.all("ui-callout")).toEqual([]);
    expect(shell.text()).not.toContain("runner.toml");
    expect(popover().props.open).toBe(true);
    expect(picks().props.value).toBe("local:main");
    shell.pressToast("git-branch-switch");
    await until(() => shell.sent("navigate").length > 0);
    expect(shell.sent("navigate").at(-1)).toMatchObject({ route: CHANGES_ROUTE });
    // A refused switch is no use.
    expect(shell.state.has("branch.recent")).toBe(false);
    refuse = false;
    shell.event(section("br.localLabel"), "change", { value: "local:release/0.4" });
    await until(() => chip().props.label === "release/0.4");
    // A switch that ends at once says nothing: the chip shows it.
    expect(shell.toasts()).toHaveLength(1);
    expect(popover().props.open).toBe(false);
    expect(chip().props.label).toBe("release/0.4");
    expect(shell.textOf(chip())).toBe("");
    expect(shell.one("ui-button", { icon: "arrow-down" }).props.label).toBe("Pull 2 commits from origin/main (fast-forward only)");
    expect(shell.state.get("branch.recent")).toEqual(["local:release/0.4"]);
  });

  it("creates a branch from here through its name field", async () => {
    await start({ branches: () => list(), "branch.create": (args) => ({ ok: true, branch: args.name, list: list({ branch: String(args.name), upstream: null, ahead: null, behind: null }) }) });
    await openIt();
    await act(shell.byText("ui-button", "Create branch from here…"), "press");
    expect(shell.text()).toContain("New branch, from main at 4e1c2a9");
    expect(shell.one("ui-panel", { tone: "primary" })).toBeDefined();
    // Cancel puts the button back; pressed again, the panel has a new, empty field.
    await act(shell.byText("ui-button", "Cancel"), "press");
    expect(shell.all("ui-text-field", { label: "New branch name" })).toHaveLength(0);
    await act(shell.byText("ui-button", "Create branch from here…"), "press");
    const field = shell.one("ui-text-field", { label: "New branch name" });
    // The list read again while the person types keeps the field: the shell owns what it holds.
    shell.viewEvent("branch", null);
    await shell.settle();
    expect(shell.one("ui-text-field", { label: "New branch name" }).id).toBe(field.id);
    // An empty name creates nothing.
    await act(field, "submit", { value: "  " });
    expect(shell.calls.some((c) => c.handler === "branch.create")).toBe(false);
    await act(field, "submit", { value: "fix/blame" });
    expect(shell.calls.at(-1)).toEqual({ handler: "branch.create", args: { name: "fix/blame" } });
    expect(chip().props.label).toBe("fix/blame");
    expect(shell.textOf(chip())).toBe("");
  });

  it("fetches, says what it got, and maps a refusal to plain words", async () => {
    let refuse = false;
    await start({
      branches: () => list(),
      fetch: () => (refuse
        ? { ok: false, reason: "host-not-granted", message: "403", remote: "origin" }
        : { ok: true, remote: "origin", new: ["fix/ci-cache"], updated: [], gone: [], behind: [{ branch: "main", behind: 1, was: 0 }], list: list() }),
    });
    await openIt();
    await act(shell.byText("ui-button", "Fetch"), "press");
    // Its start, then what it got in the same toast.
    expect(shell.toasts().map((t) => [t.id, t.tone, t.text])).toEqual([
      ["git-branch-fetch", "neutral", "Fetch of origin started"],
      ["git-branch-fetch", undefined, "✓ Fetched origin just now: main ↓1, 1 new branch"],
    ]);
    expect(popover().props.open).toBe(true);
    refuse = true;
    await act(shell.byText("ui-button", "Fetch"), "press");
    expect(shell.toasts().at(-1)).toMatchObject({
      id: "git-branch-fetch",
      tone: "danger",
      text: "Can't fetch origin. This remote's host is not in Git's network permission: only github.com, local folders and the hosts you grant are reached.",
    });
    expect(shell.toasts().at(-1)?.action).toBeUndefined();
    expect(shell.all("ui-callout")).toEqual([]);
    expect(shell.text()).not.toContain("not in Git's network permission");
  });

  it("says a switch started only once it has run for a while, then that it switched in the same toast", async () => {
    let answer: (v: unknown) => void = () => {};
    await start({ branches: () => list(), "branch.switch": () => new Promise((resolve) => { answer = resolve; }) });
    await openIt();
    // The timers are the test's from here: the switch is held, and time moves when the test says.
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"], now: NOW });
    shell.event(picks(), "change", { value: "local:release/0.4" });
    await turn();
    expect(shell.calls.at(-1)?.handler).toBe("branch.switch");
    await turn(SLOW_MS - 1);
    expect(shell.toasts()).toEqual([]);
    await turn(1);
    expect(shell.toasts().map((t) => [t.id, t.tone, t.text])).toEqual([["git-branch-switch", "neutral", "Switch to release/0.4 started"]]);
    answer({ ok: true, branch: "release/0.4", list: list({ branch: "release/0.4" }) });
    await turn();
    expect(shell.toasts().map((t) => [t.id, t.text])).toEqual([["git-branch-switch", "Switch to release/0.4 started"], ["git-branch-switch", "Switched to release/0.4"]]);
    expect(chip().props.label).toBe("release/0.4");
  });

  it("names the first files of an overwrite in the toast and counts the rest, and says a write as it starts", () => {
    const files = Array.from({ length: 10 }, (_, i) => ({ path: `f${i}`, untracked: i === 0 }));
    const words = refusalWords(w, { kind: "switch", target: "release/0.4" }, { ok: false, reason: "overwrite", message: "m", files, filesTotal: 12 });
    expect(words).toBe("Can't switch to release/0.4. It would overwrite uncommitted changes: f0 (untracked), f1, f2 and 9 more. Commit or discard them first. Papote does not stash them for you.");
    expect(refusalWords(w, { kind: "fetch", target: "origin" }, { ok: false, reason: "unreachable", message: "git said" })).toBe(
      "Can't fetch origin. The remote could not be reached: check the network and the remote's address. git said",
    );
    expect(["switch", "create", "track", "pull", "push", "fetch"].map((kind) => startedWords(w, { kind, target: "x" } as Action))).toEqual([
      "Switch to x started", "Switch to x started", "Switch to x started", "Pull into x started", "Push of x started", "Fetch of x started",
    ]);
  });

  it("turns switching and create off during a rebase, Fetch still on", async () => {
    await start({ branches: () => list({ operation: { kind: "rebase", step: 2, total: 5, branch: null, onto: null } }) });
    expect(chip().props).toMatchObject({ label: "main", tone: "warning" });
    expect(shell.textOf(chip())).toBe("rebasing 2/5");
    await openIt();

    expect(shell.one("ui-callout", { tone: "warning" }).props.title).toBe("A rebase is in progress on main");
    // The step is the commit git is on: not yet applied when it stopped on its conflicts.
    expect(shell.text()).toContain("Stopped at commit 2 of 5.");
    expect(shell.text()).not.toContain("commits applied");
    expect(allOptions().filter((o) => o.value !== "local:main").every((o) => o.disabled)).toBe(true);
    expect(shell.byText("ui-button", "Create branch from here…").props.disabled).toBe(true);
    expect(shell.byText("ui-button", "Fetch").props.disabled).toBe(false);
    // A rebase is no reason to lock the lists as a worktree does: their stars still work.
    expect(shell.all("ui-listbox").some((n) => n.props.disabled === true)).toBe(false);
  });

  it("hides the counts and narrows the chip at phone width", async () => {
    await start({ branches: () => list() }, "compact");
    expect([chip().props.minWidth, chip().props.maxWidth]).toEqual([6, 9.5]);
    expect(shell.textOf(chip())).toBe("");
    shell.post({ t: "init", api: 1, slot: "shell.status", context: { id: "branch" }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular" });
    await shell.settle();
    expect([chip().props.minWidth, chip().props.maxWidth]).toEqual([12, 12]);
    // The buttons carry the counts from regular width.
    expect(shell.textOf(chip())).toBe("");
    expect(shell.all("ui-button").map((b) => shell.textOf(b))).toEqual(["1", "3"]);
  });

  it("shows only the branch and the warning icon of a rebase at phone width, the step in the tooltip", async () => {
    const rebasing = () => list({ detached: true, branch: null, operation: { kind: "rebase", step: 2, total: 5, branch: "fix/ci-cache", onto: "main" } });
    await start({ branches: rebasing }, "compact");
    expect(chip().props).toMatchObject({ label: "fix/ci-cache", icon: "triangle-alert", tone: "warning" });
    expect(shell.textOf(chip())).toBe("");
    expect(tipOf(shell, chip())).toContain("rebasing 2/5");
  });

  it("checks out a remote branch and resets the filter on an empty input", async () => {
    await start({ branches: () => list(), "branch.track": (args) => ({ ok: true, branch: "fix/ci-cache", list: list({ branch: String(args.ref).slice(7) }) }) });
    await openIt();
    const filter = shell.one("ui-text-field", { labelHidden: true });
    await act(filter, "input", { value: "nothing-like-it" });
    expect(shell.text()).toContain("No branch matches");
    await act(filter, "input", { value: "" });
    expect(values(picks())).toHaveLength(3);
    expect(shell.all("ui-disclosure")).toHaveLength(3);
    // A remote branch starred is a favourite like a local one, with its globe.
    await act(section("br.remoteLabel"), "toggle", { value: "remote:origin/fix/ci-cache", pressed: true });
    expect(options(picks())[0]).toMatchObject({ value: "remote:origin/fix/ci-cache", group: "favorites", toggle: { pressed: true } });
    await act(section("br.remoteLabel"), "change", { value: "remote:origin/fix/ci-cache" });
    expect(shell.calls.at(-1)).toEqual({ handler: "branch.track", args: { ref: "origin/fix/ci-cache" } });
    expect(popover().props.open).toBe(false);
    // The new local branch it made is the latest use.
    expect(shell.state.get("branch.recent")).toEqual(["local:fix/ci-cache"]);
  });

  it("takes the one branch the filter leaves on Enter, and nothing among several", async () => {
    await start({ branches: () => list(), "branch.switch": () => ({ ok: true, branch: "release/0.4", list: list({ branch: "release/0.4" }) }) });
    await openIt();
    const filter = shell.one("ui-text-field", { labelHidden: true });
    // release/0.4 and the spike: two to choose from.
    await act(filter, "input", { value: "s" });
    await act(filter, "submit", { value: "s" });
    expect(shell.calls.some((c) => c.handler.startsWith("branch."))).toBe(false);
    await act(filter, "input", { value: "release" });
    await act(filter, "submit", { value: "release" });
    expect(shell.calls.at(-1)).toEqual({ handler: "branch.switch", args: { branch: "release/0.4" } });
  });

  it("has no filter nor divider in a folder with no repository, and a Refresh that brings them back", async () => {
    let answer: unknown = { state: "not-repository", message: "C:/notes is not a Git repository" };
    await start({ branches: () => answer });
    await openIt();
    expect(shell.all("ui-text-field", { labelHidden: true })).toEqual([]);
    expect(shell.all("ui-divider")).toEqual([]);
    expect(shell.text()).toContain("No repository here. Run git init in a terminal, then Refresh.");
    answer = list();
    await act(shell.byText("ui-button", "Refresh") as Node, "press");
    expect(shell.all("ui-text-field", { labelHidden: true })).toHaveLength(1);
    expect(shell.all("ui-divider")).toHaveLength(1);
    expect(shell.text()).not.toContain("No repository here");
  });

  it("reads again on the notices branch and changes", async () => {
    await start({ branches: () => list() });
    shell.viewEvent("branch", { method: "branch.switch" });
    shell.viewEvent("changes", { fingerprint: "x" });
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "branches")).toHaveLength(3);
  });
});

const SPIKE = "local:spike/wasm-component-model-async-exports";

describe("favourites and recent branches", () => {
  it("keeps the five last used, latest first, never a favourite, a branch gone or one twice", () => {
    const many = Array.from({ length: 8 }, (_, i) => local(`b${i}`, { date: `2026-11-2${i}T09:00:00Z` }));
    const b = list({ local: [local("main", { current: true }), ...many], localTotal: 9 });
    let history: string[] = [];
    for (const name of ["b1", "b2", "b3", "b4", "b5", "b6"]) history = used(history, localValue(name));
    expect(history.slice(0, 2)).toEqual(["local:b6", "local:b5"]);
    expect(recentValues(history, [], b)).toEqual(["local:main", "local:b6", "local:b5", "local:b4", "local:b3"]);
    expect(recentValues(used(history, "local:b2"), [], b)).toEqual(["local:main", "local:b2", "local:b6", "local:b5", "local:b4"]);
    expect(recentValues(history, ["local:b5", "local:main"], b)).toEqual(["local:b6", "local:b4", "local:b3", "local:b2", "local:b1"]);
    // Never a branch gone, nor a worktree an older version kept among the uses: the folder selector lists those.
    expect(recentValues(["local:gone", "wt:b1", ...history], [], b)).toEqual(["local:main", "local:b6", "local:b5", "local:b4", "local:b3"]);
    // No use yet: the current branch, then the ones last committed to.
    expect(recentValues([], [], b)).toEqual(["local:main", "local:b7", "local:b6", "local:b5", "local:b4"]);
    expect(recentValues([], [], b)).toHaveLength(RECENT_SHOWN);
    expect(used(Array.from({ length: 30 }, (_, i) => `local:x${i}`), "local:y")).toHaveLength(HISTORY_MAX);
  });

  it("reads back only the values it can draw, and stars in order", () => {
    expect(valueList(["local:a", "local:a", 3, "nothing", "wt:x", "remote:origin/b", "main"], 10)).toEqual(["local:a", "wt:x", "remote:origin/b"]);
    expect(valueList("local:a", 10)).toEqual([]);
    expect(starred(["local:a"], "local:b", true)).toEqual(["local:a", "local:b"]);
    expect(starred(["local:a", "local:b"], "local:a", false)).toEqual(["local:b"]);
  });

  it("stars a branch, keeps it across a restart, and leaves it out of Recent", async () => {
    await start({ branches: () => list() });
    await openIt();
    await act(section("br.localLabel"), "toggle", { value: "local:release/0.4", pressed: true });
    expect(shell.state.get("branch.favorites")).toEqual(["local:release/0.4"]);
    expect(options(picks()).map((o) => [o.value, o.group, o.toggle?.pressed])).toEqual([
      ["local:release/0.4", "favorites", true],
      ["local:main", "recent", false],
      [SPIKE, "recent", false],
    ]);
    expect(options(section("br.localLabel")).find((o) => o.value === "local:release/0.4")?.toggle).toEqual({ label: "Remove release/0.4 from favorites", pressed: true });
    // Papote starts again: the view reads its favourites back.
    await start({ branches: () => list() }, "regular", new Map(shell.state));
    await openIt();
    expect(values(picks())).toEqual(["local:release/0.4", "local:main", SPIKE]);
    // Unstarred from the top list: back among the recent ones.
    await act(picks(), "toggle", { value: "local:release/0.4", pressed: false });
    expect(shell.state.get("branch.favorites")).toEqual([]);
    expect(options(picks()).every((o) => o.group === "recent")).toBe(true);
  });

  it("searches every branch in one flat list while a filter is typed, and lists no worktree: those are the folder selector's", async () => {
    // A worktree starred in the folder selector is kept in the same list: the branch rows leave it out.
    const kept = new Map([["branch.favorites", ["local:fix/runner-restart", "wt:fix-runner-restart-race"]]]);
    await start({ branches: () => list(), worktrees: () => { throw new Error("the branch dropdown reads no worktree"); } }, "regular", kept);
    await openIt();
    expect(values(picks())[0]).toBe("local:fix/runner-restart");
    expect(picks().props.groups).toContainEqual({ key: "favorites", label: "Favorites", trailing: "1" });
    await act(shell.one("ui-text-field", { labelHidden: true }), "input", { value: "fix" });
    expect(shell.all("ui-disclosure")).toHaveLength(0);
    const flat = shell.one("ui-listbox", { label: w.t("br.listLabel") });
    expect(values(flat)).toEqual(["local:fix/runner-restart", "remote:origin/fix/ci-cache"]);
    expect(flat.props.groups).toEqual([
      { key: "local", label: "Local branches", trailing: "1" },
      { key: "remote", label: "Remote branches", trailing: "without a local one" },
    ]);
    expect(options(flat)[0]?.toggle?.pressed).toBe(true);
    // A value that is no branch (an older view's worktree row) switches nothing and changes no folder.
    await act(flat, "change", { value: "wt:fix-runner-restart-race" });
    expect(shell.sent("navigate")).toEqual([]);
    expect(shell.calls.some((c) => c.handler === "worktrees" || c.handler.startsWith("branch."))).toBe(false);
  });
});
